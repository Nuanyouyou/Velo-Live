//! 虎牙直播纯 Rust 解析器：
//! - 房间元数据与开播状态解析；
//! - 原生 100% 复刻虎牙 FLV 反盗链签名算法（蓝光30M / 官方多线路 / 清晰度全覆盖，零 Streamlink/Python 依赖）；
//! - 按需拉取虎牙全站/分区直播列表与官方分区目录（内置 TTL 缓存，观看期间零后台轮询）；
//! - 异步 WebSocket + Tars 实时弹幕接收循环。

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use md5::{Digest, Md5};
use rand::Rng;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use super::models::{
    CategoryGroup, CategoryItem, DiscoverPage, DiscoverRoom, QualityOption, RoomInfo,
    SearchRoomResult, StreamLineGroup,
};
use super::tars;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub fn normalize_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

fn apply_proxy_policy(
    builder: reqwest::ClientBuilder,
    proxy_mode: &str,
    proxy_url: &str,
) -> reqwest::ClientBuilder {
    match proxy_mode {
        "system" => builder,
        "custom" => {
            let normalized = normalize_proxy_url(proxy_url);
            if !normalized.is_empty() {
                if let Ok(proxy) = reqwest::Proxy::all(&normalized) {
                    return builder.no_proxy().proxy(proxy);
                }
            }
            builder.no_proxy()
        }
        _ => builder.no_proxy(),
    }
}

pub fn build_http_client_with_proxy(proxy_mode: &str, proxy_url: &str) -> Client {
    let builder = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(14))
        .connect_timeout(Duration::from_secs(8))
        .pool_idle_timeout(Duration::from_secs(45));
    apply_proxy_policy(builder, proxy_mode, proxy_url)
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn build_stream_client_with_proxy(proxy_mode: &str, proxy_url: &str) -> Client {
    let builder = Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10));
    apply_proxy_policy(builder, proxy_mode, proxy_url)
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn build_relaxed_stream_client_with_proxy(proxy_mode: &str, proxy_url: &str) -> Client {
    let builder = Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .danger_accept_invalid_hostnames(true);
    apply_proxy_policy(builder, proxy_mode, proxy_url)
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn build_http_client() -> Client {
    build_http_client_with_proxy("direct", "")
}

pub fn build_stream_client() -> Client {
    build_stream_client_with_proxy("direct", "")
}

pub fn build_relaxed_stream_client() -> Client {
    build_relaxed_stream_client_with_proxy("direct", "")
}

pub fn normalize_room(raw_input: &str) -> (String, String) {
    let mut text = raw_input.trim().to_string();
    if text.is_empty() {
        text = "123321".to_string();
    }
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    let re = RE_URL.get_or_init(|| Regex::new(r"(?i)huya\.com/([^/?#\s]+)").unwrap());
    let room = if let Some(cap) = re.captures(&text) {
        cap[1].to_string()
    } else {
        text.trim_matches(|c| c == '/' || c == ' ').to_string()
    };
    let url = format!("https://www.huya.com/{room}");
    (room, url)
}

fn fix_url(url: &str) -> String {
    let u = url.trim();
    if u.is_empty() {
        return String::new();
    }
    if u.starts_with("//") {
        return format!("https:{u}");
    }
    if let Some(rest) = u.strip_prefix("http://") {
        return format!("https://{rest}");
    }
    u.to_string()
}

fn html_unescape(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
}

fn value_as_i64(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

fn value_as_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn extract_player_stream_json(html: &str) -> Option<Value> {
    static RE_CFG: OnceLock<Regex> = OnceLock::new();
    static RE_STREAM_B64: OnceLock<Regex> = OnceLock::new();
    static RE_STREAM_JS: OnceLock<Regex> = OnceLock::new();

    let re_cfg = RE_CFG.get_or_init(|| Regex::new(r"(?s)var hyPlayerConfig = \{.*?\};").unwrap());
    let cfg_block = re_cfg.find(html)?.as_str();

    let re_b64 = RE_STREAM_B64
        .get_or_init(|| Regex::new(r#"(?s)"?stream"?\s*:\s*"([A-Za-z0-9+/=_\r\n-]+)""#).unwrap());
    if let Some(cap) = re_b64.captures(cfg_block) {
        let cleaned: String = cap[1].chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(decoded) = BASE64.decode(cleaned.as_bytes()) {
            if let Ok(val) = serde_json::from_slice::<Value>(&decoded) {
                return Some(val);
            }
        }
    }

    let re_js =
        RE_STREAM_JS.get_or_init(|| Regex::new(r#"(?s)"?stream"?\s*:\s*(\{.+?\})\s*\}\s*;"#).unwrap());
    if let Some(cap) = re_js.captures(cfg_block) {
        if let Ok(val) = serde_json::from_str::<Value>(&cap[1]) {
            return Some(val);
        }
    }
    None
}

fn parse_html_metadata(room: &str, url: &str, html: &str) -> (RoomInfo, Option<Value>) {
    let mut info = RoomInfo {
        platform: "huya".to_string(),
        room_id: room.to_string(),
        url: url.to_string(),
        title: String::new(),
        streamer: String::new(),
        avatar: String::new(),
        cover: String::new(),
        category: String::new(),
        is_live: false,
        viewer_count: 0,
        presenter_uid: None,
        qualities: Vec::new(),
        stream_lines: Vec::new(),
    };

    let stream_data = extract_player_stream_json(html);
    if let Some(ref data) = stream_data {
        let status_ok = value_as_i64(data.get("status")) == 200;
        let items = data.get("data").and_then(|v| v.as_array());
        if let Some(arr) = items {
            if !arr.is_empty() {
                info.is_live = status_ok;
                let first = &arr[0];
                if let Some(gl) = first.get("gameLiveInfo") {
                    let intro = value_as_str(gl.get("introduction"));
                    let rname = value_as_str(gl.get("roomName"));
                    info.title = if !intro.is_empty() { intro } else { rname };
                    info.streamer = value_as_str(gl.get("nick"));
                    info.avatar = fix_url(&value_as_str(gl.get("avatar180")));
                    info.cover = fix_url(&value_as_str(gl.get("screenshot")));
                    info.category = value_as_str(gl.get("gameFullName"));
                    info.viewer_count = value_as_i64(gl.get("totalCount"));
                    let uid = value_as_i64(gl.get("uid"));
                    if uid > 0 {
                        info.presenter_uid = Some(uid);
                    }
                }
                if let Some(streams) = first.get("gameStreamInfoList").and_then(|v| v.as_array()) {
                    if !streams.is_empty() {
                        info.is_live = true;
                        let puid = value_as_i64(streams[0].get("lPresenterUid"));
                        if puid > 0 {
                            info.presenter_uid = Some(puid);
                        }
                    }
                }
            }
        }
    }

    // 未开播时兜底解析 TT_ROOM_DATA / TT_PROFILE_INFO
    static RE_NICK: OnceLock<Regex> = OnceLock::new();
    static RE_INTRO: OnceLock<Regex> = OnceLock::new();
    static RE_AVATAR: OnceLock<Regex> = OnceLock::new();
    static RE_COVER: OnceLock<Regex> = OnceLock::new();
    static RE_UID1: OnceLock<Regex> = OnceLock::new();
    static RE_UID2: OnceLock<Regex> = OnceLock::new();
    static RE_UID3: OnceLock<Regex> = OnceLock::new();

    if info.streamer.is_empty() {
        let re = RE_NICK.get_or_init(|| Regex::new(r#""nick"\s*:\s*"([^"]+)""#).unwrap());
        if let Some(c) = re.captures(html) {
            info.streamer = c[1].to_string();
        }
    }
    if info.title.is_empty() {
        let re = RE_INTRO.get_or_init(|| Regex::new(r#""introduction"\s*:\s*"([^"]+)""#).unwrap());
        if let Some(c) = re.captures(html) {
            info.title = c[1].to_string();
        }
    }
    if info.avatar.is_empty() {
        let re = RE_AVATAR.get_or_init(|| Regex::new(r#""avatar"\s*:\s*"([^"]+)""#).unwrap());
        if let Some(c) = re.captures(html) {
            info.avatar = fix_url(&c[1].replace("\\/", "/"));
        }
    }
    if info.cover.is_empty() {
        let re = RE_COVER.get_or_init(|| Regex::new(r#""screenshot"\s*:\s*"([^"]+)""#).unwrap());
        if let Some(c) = re.captures(html) {
            info.cover = fix_url(&c[1].replace("\\/", "/"));
        }
    }
    if info.presenter_uid.is_none() {
        let patterns = [
            RE_UID1.get_or_init(|| Regex::new(r#""lPresenterUid"\s*:\s*(\d+)"#).unwrap()),
            RE_UID2.get_or_init(|| Regex::new(r#""lp"\s*:\s*(\d+)"#).unwrap()),
            RE_UID3.get_or_init(|| Regex::new(r#""uid"\s*:\s*(\d+)"#).unwrap()),
        ];
        for re in patterns {
            if let Some(c) = re.captures(html) {
                if let Ok(uid) = c[1].parse::<i64>() {
                    if uid > 0 {
                        info.presenter_uid = Some(uid);
                        break;
                    }
                }
            }
        }
    }

    if info.title.is_empty() {
        info.title = format!("虎牙直播间 {room}");
    }
    if info.streamer.is_empty() {
        info.streamer = format!("房间 {room}");
    }

    (info, stream_data)
}

fn parse_query_params(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = urlencoding::decode(k)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| k.to_string());
        let val = urlencoding::decode(v)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| v.to_string());
        map.insert(key, val);
    }
    map
}

fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn build_signed_flv_url(
    flv_url: &str,
    stream_name: &str,
    suffix: &str,
    anticode: &str,
    i_bit_rate: i64,
) -> Option<String> {
    let unescaped = html_unescape(anticode);
    let qs = parse_query_params(&unescaped);
    let fm = qs.get("fm").cloned().unwrap_or_default();
    let fs = qs.get("fs").cloned().unwrap_or_default();
    let ctype = qs
        .get("ctype")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "huya_live".to_string());
    let ws_time = qs.get("wsTime").cloned().unwrap_or_default();

    let fm_decoded_url = urlencoding::decode(&fm)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| fm.clone());
    let fm_raw = BASE64.decode(fm_decoded_url.as_bytes()).ok()?;
    let fm_str = String::from_utf8_lossy(&fm_raw);
    let ws_secret_prefix = fm_str.split('_').next().unwrap_or("");
    if ws_secret_prefix.is_empty() {
        return None;
    }

    let uid: u64 = rand::thread_rng().gen_range(12_340_000..=12_349_999);
    let convert_uid: u64 = ((uid << 8) | (uid >> 24)) & 0xFFFF_FFFF;
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let seqid = uid + timestamp_ms;

    let t_const = 100u64;
    let ws_secret_hash = md5_hex(&format!("{seqid}|{ctype}|{t_const}"));
    let ws_secret = md5_hex(&format!(
        "{ws_secret_prefix}_{convert_uid}_{stream_name}_{ws_secret_hash}_{ws_time}"
    ));

    let base_url = fix_url(&format!("{flv_url}/{stream_name}.{suffix}"));
    let query = format!(
        "wsSecret={}&wsTime={}&ctype={}&fs={}&seqid={}&u={}&sdk_sid={}&ratio={}&t=100&ver=1&sv=2401090219&codec=264",
        urlencoding::encode(&ws_secret),
        urlencoding::encode(&ws_time),
        urlencoding::encode(&ctype),
        urlencoding::encode(&fs),
        seqid,
        convert_uid,
        timestamp_ms,
        i_bit_rate
    );
    Some(format!("{base_url}?{query}"))
}

fn fallback_tier_info(suffix: &str) -> (i64, String, String) {
    let low = suffix.to_lowercase();
    if low == "source" {
        return (100_000, "source".to_string(), "蓝光原画".to_string());
    }
    if let Some(num_str) = low.strip_suffix('k') {
        if let Ok(kbps) = num_str.parse::<i64>() {
            let label = if kbps >= 3500 {
                format!("蓝光{}M", ((kbps as f64) / 1000.0).round() as i64)
            } else if kbps >= 1500 {
                "超清".to_string()
            } else {
                "流畅".to_string()
            };
            return (kbps, format!("{kbps}k"), label);
        }
    }
    (0, low, suffix.to_string())
}

pub struct ResolvedStreams {
    pub info: RoomInfo,
    pub chosen_quality: String,
    pub chosen_url: String,
    pub qualities: Vec<String>,
    pub stream_lines: Vec<StreamLineGroup>,
}

/// 将虎牙部分房间高优先级线路下发的 `/huyalive` 防盗链路径规范化为标准源站路径 `/src`，
/// 避免直接拉流触发 CDN 403 Forbidden / 404 Not Found / 读超时。
fn normalize_huya_flv_base(flv_url: &str) -> String {
    let trimmed = flv_url.trim().trim_end_matches('/');
    if trimmed.to_ascii_lowercase().ends_with("/huyalive") {
        let prefix_len = trimmed.len() - "/huyalive".len();
        format!("{}/src", &trimmed[..prefix_len])
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone)]
struct HuyaStreamRecipe {
    base_url: String,
    stream_name: String,
    suffix: String,
    anticode: String,
    bit_rate: i64,
}

impl HuyaStreamRecipe {
    /// 每次调用均生成全新 `(uid, timestamp_ms, seqid, wsSecret)` 签名 URL。
    /// 严禁把探活用过的 URL 复用给正式播放器（虎牙 AL 等 CDN 会对复用 seqid 在 0.08s 返 403 或 0.8s 断流黑屏）。
    fn sign_fresh(&self) -> Option<String> {
        build_signed_flv_url(
            &self.base_url,
            &self.stream_name,
            &self.suffix,
            &self.anticode,
            self.bit_rate,
        )
    }
}

struct ExtractedHuyaStreams {
    recipes: HashMap<String, HuyaStreamRecipe>,
    line_groups: Vec<StreamLineGroup>,
    curated_codes: Vec<String>,
    best_order: Vec<String>,
    backup_recipes: Vec<HuyaStreamRecipe>,
    hls_recipes: Vec<HuyaStreamRecipe>,
}

fn extract_streams_and_lines(data: &Value) -> ExtractedHuyaStreams {
    let mut recipes: HashMap<String, HuyaStreamRecipe> = HashMap::new();
    let mut official_qualities: Vec<(i64, String)> = Vec::new();
    let mut official_cdns: Vec<(String, i64, i64)> = Vec::new();
    let mut hls_recipes: Vec<HuyaStreamRecipe> = Vec::new();

    if let Some(multi) = data.get("vMultiStreamInfo").and_then(|v| v.as_array()) {
        for item in multi {
            let name = value_as_str(item.get("sDisplayName"));
            let br = value_as_i64(item.get("iBitRate"));
            if !name.is_empty() {
                official_qualities.push((br, name));
            }
        }
    }
    if official_qualities.is_empty() {
        official_qualities.push((0, "蓝光原画".to_string()));
    }

    let Some(items) = data.get("data").and_then(|v| v.as_array()) else {
        return ExtractedHuyaStreams {
            recipes,
            line_groups: Vec::new(),
            curated_codes: Vec::new(),
            best_order: Vec::new(),
            backup_recipes: Vec::new(),
            hls_recipes,
        };
    };
    let Some(first) = items.first() else {
        return ExtractedHuyaStreams {
            recipes,
            line_groups: Vec::new(),
            curated_codes: Vec::new(),
            best_order: Vec::new(),
            backup_recipes: Vec::new(),
            hls_recipes,
        };
    };
    let Some(stream_list) = first.get("gameStreamInfoList").and_then(|v| v.as_array()) else {
        return ExtractedHuyaStreams {
            recipes,
            line_groups: Vec::new(),
            curated_codes: Vec::new(),
            best_order: Vec::new(),
            backup_recipes: Vec::new(),
            hls_recipes,
        };
    };

    let mut grouped: HashMap<String, Vec<(String, String)>> = HashMap::new();

    for st in stream_list {
        let cdn_raw = value_as_str(st.get("sCdnType"));
        if cdn_raw.is_empty() {
            continue;
        }
        let cdn = cdn_raw.to_lowercase();
        let line_idx = value_as_i64(st.get("iLineIndex"));
        let web_prio = value_as_i64(st.get("iWebPriorityRate"));
        official_cdns.push((cdn.clone(), line_idx, web_prio));

        let stream_name = value_as_str(st.get("sStreamName"));
        let flv_url_raw = value_as_str(st.get("sFlvUrl"));
        let suffix = value_as_str(st.get("sFlvUrlSuffix"));
        let anticode = value_as_str(st.get("sFlvAntiCode"));
        if !stream_name.is_empty() && !flv_url_raw.is_empty() && !suffix.is_empty() && !anticode.is_empty() {
            let flv_url = normalize_huya_flv_base(&flv_url_raw);
            for (br, _disp) in &official_qualities {
                let recipe = HuyaStreamRecipe {
                    base_url: flv_url.clone(),
                    stream_name: stream_name.clone(),
                    suffix: suffix.clone(),
                    anticode: anticode.clone(),
                    bit_rate: *br,
                };
                if recipe.sign_fresh().is_some() {
                    let suffix_key = if *br == 0 {
                        "source".to_string()
                    } else {
                        format!("{br}k")
                    };
                    let full_code = format!("{cdn}_{suffix_key}");
                    if !recipes.contains_key(&full_code) {
                        recipes.insert(full_code.clone(), recipe);
                        grouped
                            .entry(cdn.clone())
                            .or_default()
                            .push((suffix_key, full_code));
                    }
                }
            }
        }

        // 同时收集 HLS 签名配方作为极端场景兜底
        let hls_url = value_as_str(st.get("sHlsUrl"));
        let hls_suffix = value_as_str(st.get("sHlsUrlSuffix"));
        let hls_anti = value_as_str(st.get("sHlsAntiCode"));
        if !stream_name.is_empty() && !hls_url.is_empty() && !hls_suffix.is_empty() && !hls_anti.is_empty() {
            let hls_r = HuyaStreamRecipe {
                base_url: hls_url,
                stream_name: stream_name.clone(),
                suffix: hls_suffix,
                anticode: hls_anti,
                bit_rate: 0,
            };
            if hls_r.sign_fresh().is_some() {
                hls_recipes.push(hls_r);
            }
        }
    }

    if recipes.is_empty() {
        return ExtractedHuyaStreams {
            recipes,
            line_groups: Vec::new(),
            curated_codes: Vec::new(),
            best_order: Vec::new(),
            backup_recipes: Vec::new(),
            hls_recipes,
        };
    }

    // 与虎牙官方启用线路 (iWebPriorityRate >= 0) 及编号 iLineIndex 严格一一对应
    let mut active_cdns: Vec<(String, i64, i64)> = official_cdns
        .iter()
        .filter(|(cdn, _, prio)| *prio >= 0 && grouped.contains_key(cdn))
        .cloned()
        .collect();
    if active_cdns.is_empty() {
        active_cdns = official_cdns
            .iter()
            .filter(|(cdn, _, _)| grouped.contains_key(cdn))
            .cloned()
            .collect();
    }
    active_cdns.sort_by_key(|(_, lidx, prio)| (if *lidx > 0 { *lidx } else { 999 }, -*prio));

    let mut selected_cdns: Vec<(String, i64, i64)> = Vec::new();
    let mut seen_cdn: HashSet<String> = HashSet::new();
    for item in active_cdns {
        if seen_cdn.insert(item.0.clone()) {
            selected_cdns.push(item);
        }
    }
    if selected_cdns.is_empty() {
        let mut keys: Vec<String> = grouped.keys().cloned().collect();
        keys.sort();
        for (i, cdn) in keys.into_iter().enumerate() {
            selected_cdns.push((cdn, (i + 1) as i64, 0));
        }
    }

    // 额外保留 prio < 0 的备用 CDN 配方，以便所有前台线路异常时无缝切入兜底
    let mut backup_recipes: Vec<HuyaStreamRecipe> = Vec::new();
    let mut seen_backup: HashSet<String> = HashSet::new();
    for (cdn, _, prio) in &official_cdns {
        if *prio < 0 && !seen_cdn.contains(cdn) && seen_backup.insert(cdn.clone()) {
            if let Some(r) = recipes.get(&format!("{cdn}_source")) {
                backup_recipes.push(r.clone());
            }
        }
    }

    // 建立 suffix -> (order_idx, official_label) 映射
    let mut suffix_to_official: HashMap<String, (usize, String)> = HashMap::new();
    let mut top_official_name = String::new();
    for (ord, (br, disp)) in official_qualities.iter().enumerate() {
        if top_official_name.is_empty() {
            top_official_name = disp.clone();
        }
        let skey = if *br == 0 {
            "source".to_string()
        } else {
            format!("{br}k")
        };
        suffix_to_official.entry(skey).or_insert((ord, disp.clone()));
    }

    // 按优先级排序各线路的原画/首档 code（供自动探活容灾使用）
    let mut best_target_recipe: Option<HuyaStreamRecipe> = None;
    let mut best_order: Vec<String> = Vec::new();
    let mut prio_sorted = selected_cdns.clone();
    prio_sorted.sort_by_key(|(_, lidx, prio)| (-*prio, if *lidx > 0 { *lidx } else { 999 }));
    for (cdn, _, _) in &prio_sorted {
        let src_code = format!("{cdn}_source");
        if let Some(r) = recipes.get(&src_code) {
            if best_target_recipe.is_none() {
                best_target_recipe = Some(r.clone());
            }
            best_order.push(src_code);
            continue;
        }
        if let Some(entries) = grouped.get(cdn) {
            if let Some((_, code)) = entries.first() {
                if let Some(r) = recipes.get(code) {
                    if best_target_recipe.is_none() {
                        best_target_recipe = Some(r.clone());
                    }
                    best_order.push(code.clone());
                }
            }
        }
    }
    if let Some(best_r) = best_target_recipe {
        recipes.insert("best".to_string(), best_r);
    }

    let has_best = recipes.contains_key("best");
    let auto_best_label = if !top_official_name.is_empty() {
        format!("蓝光原画（自动最优 · {top_official_name}）")
    } else {
        "蓝光原画（自动最优）".to_string()
    };

    let mut line_groups: Vec<StreamLineGroup> = Vec::new();
    let mut curated_codes: Vec<String> = Vec::new();
    let mut seen_code: HashSet<String> = HashSet::new();

    for (pos, (cdn, lidx, _)) in selected_cdns.iter().enumerate() {
        let entries = grouped.get(cdn).cloned().unwrap_or_default();
        let mut sortable: Vec<(u8, i64, QualityOption)> = Vec::new();
        for (suffix, full_code) in entries {
            if let Some((ord, disp)) = suffix_to_official.get(&suffix) {
                sortable.push((
                    0,
                    *ord as i64,
                    QualityOption {
                        code: full_code,
                        label: disp.clone(),
                        tier: suffix,
                        requires_auth: false,
                    },
                ));
            } else {
                let (w, tier, disp) = fallback_tier_info(&suffix);
                sortable.push((
                    1,
                    -w,
                    QualityOption {
                        code: full_code,
                        label: disp,
                        tier,
                        requires_auth: false,
                    },
                ));
            }
        }
        sortable.sort_by_key(|(g, k, _)| (*g, *k));

        let mut q_list: Vec<QualityOption> = Vec::new();
        if has_best {
            q_list.push(QualityOption {
                code: "best".to_string(),
                label: auto_best_label.clone(),
                tier: "best".to_string(),
                requires_auth: false,
            });
            if seen_code.insert("best".to_string()) {
                curated_codes.push("best".to_string());
            }
        }
        for (_, _, opt) in sortable {
            if seen_code.insert(opt.code.clone()) {
                curated_codes.push(opt.code.clone());
            }
            q_list.push(opt);
        }

        let line_name = if *lidx > 0 {
            format!("线路{lidx}")
        } else {
            format!("线路{}", pos + 1)
        };
        line_groups.push(StreamLineGroup {
            id: cdn.clone(),
            name: line_name,
            qualities: q_list,
        });
    }

    ExtractedHuyaStreams {
        recipes,
        line_groups,
        curated_codes,
        best_order,
        backup_recipes,
        hls_recipes,
    }
}

/// 毫秒级探测虎牙流地址可用性（校验 HTTP 200 且首包为 FLV / HLS 魔数），
/// 彻底避免某个 CDN 边缘节点 403/404/挂起导致播放器报错黑屏。
async fn probe_stream_alive(probe_client: &Client, url: &str) -> bool {
    let fut = async {
        let resp = probe_client
            .get(url)
            .header("Referer", "https://www.huya.com/")
            .header("Origin", "https://www.huya.com")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return Some(false);
        }
        let mut resp = resp;
        let chunk = resp.chunk().await.ok()??;
        if chunk.len() >= 3 {
            let ok = &chunk[..3] == b"FLV" || &chunk[..3] == b"#EX";
            Some(ok)
        } else {
            Some(false)
        }
    };
    tokio::time::timeout(Duration::from_millis(3800), fut)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

pub async fn fetch_room_info(
    client: &Client,
    room_id: &str,
    include_qualities: bool,
) -> Result<RoomInfo, String> {
    let (room, url) = normalize_room(room_id);
    let resp = client
        .get(&url)
        .header("Referer", "https://www.huya.com/")
        .send()
        .await
        .map_err(|e| format!("请求虎牙房间页面失败: {e}"))?;
    let html = resp
        .text()
        .await
        .map_err(|e| format!("读取虎牙房间页面失败: {e}"))?;

    let (mut info, stream_data) = parse_html_metadata(&room, &url, &html);
    if include_qualities && info.is_live {
        if let Some(ref data) = stream_data {
            let extracted = extract_streams_and_lines(data);
            info.stream_lines = extracted.line_groups;
            info.qualities = extracted.curated_codes;
        }
    }
    Ok(info)
}

pub async fn resolve_stream(
    client: &Client,
    probe_client: &Client,
    room_id: &str,
    quality: &str,
) -> Result<ResolvedStreams, String> {
    let (room, url) = normalize_room(room_id);
    let resp = client
        .get(&url)
        .header("Referer", "https://www.huya.com/")
        .send()
        .await
        .map_err(|e| format!("请求虎牙房间失败: {e}"))?;
    let html = resp
        .text()
        .await
        .map_err(|e| format!("读取虎牙页面失败: {e}"))?;

    let (mut info, stream_data) = parse_html_metadata(&room, &url, &html);
    let Some(data) = stream_data else {
        return Err(format!("房间 {room} 当前未开播或未解析到可用直播流"));
    };

    let extracted = extract_streams_and_lines(&data);
    let recipes = extracted.recipes;
    let lines = extracted.line_groups;
    let curated = extracted.curated_codes;
    if recipes.is_empty() {
        return Err(format!("房间 {room} 当前未开播或未解析到可用直播流"));
    }

    let mut chosen_quality = if recipes.contains_key(quality) {
        quality.to_string()
    } else if recipes.contains_key("best") {
        "best".to_string()
    } else {
        curated
            .first()
            .cloned()
            .or_else(|| recipes.keys().next().cloned())
            .ok_or_else(|| format!("房间 {room} 暂无可用清晰度"))?
    };

    let mut chosen_recipe = recipes
        .get(&chosen_quality)
        .cloned()
        .ok_or_else(|| format!("未找到画质 {chosen_quality} 对应的直播流"))?;

    // 使用独立一次性探活签名检测可用性；通过后必重新签发全新 (uid, seqid, wsSecret) 给正式播放流，
    // 彻底避免虎牙 AL CDN 对复用 seqid 触发 0.08s 403 或 0.8s 断流黑屏！
    let probe_url = chosen_recipe
        .sign_fresh()
        .ok_or_else(|| "生成虎牙探活签名失败".to_string())?;
    if !probe_stream_alive(probe_client, &probe_url).await {
        let want_tier = lines
            .iter()
            .flat_map(|l| l.qualities.iter())
            .find(|q| q.code == chosen_quality)
            .map(|q| q.tier.clone())
            .unwrap_or_else(|| "best".to_string());

        let mut candidates: Vec<String> = Vec::new();
        for line in &lines {
            if let Some(same_tier) = line.qualities.iter().find(|q| q.tier == want_tier) {
                if same_tier.code != chosen_quality && !candidates.contains(&same_tier.code) {
                    candidates.push(same_tier.code.clone());
                }
            }
        }
        for code in &extracted.best_order {
            if code != &chosen_quality && !candidates.contains(code) {
                candidates.push(code.clone());
            }
        }

        let mut found_alive = false;
        for cand_code in candidates {
            if let Some(cand_recipe) = recipes.get(&cand_code) {
                if cand_recipe.base_url == chosen_recipe.base_url
                    && cand_recipe.bit_rate == chosen_recipe.bit_rate
                {
                    continue;
                }
                if let Some(cand_probe_u) = cand_recipe.sign_fresh() {
                    if probe_stream_alive(probe_client, &cand_probe_u).await {
                        if chosen_quality != "best" {
                            chosen_quality = cand_code;
                        }
                        chosen_recipe = cand_recipe.clone();
                        found_alive = true;
                        break;
                    }
                }
            }
        }
        if !found_alive {
            for backup_r in &extracted.backup_recipes {
                if let Some(bu) = backup_r.sign_fresh() {
                    if probe_stream_alive(probe_client, &bu).await {
                        chosen_recipe = backup_r.clone();
                        found_alive = true;
                        break;
                    }
                }
            }
        }
        if !found_alive {
            for hls_r in &extracted.hls_recipes {
                if let Some(hu) = hls_r.sign_fresh() {
                    if probe_stream_alive(probe_client, &hu).await {
                        chosen_recipe = hls_r.clone();
                        break;
                    }
                }
            }
        }
    }

    // 关键：为正式播放签发与探活完全独立的全新一次签名 URL
    let chosen_url = chosen_recipe
        .sign_fresh()
        .ok_or_else(|| format!("为画质 {chosen_quality} 生成正式虎牙签名失败"))?;

    info.is_live = true;
    info.qualities = curated.clone();
    info.stream_lines = lines.clone();

    Ok(ResolvedStreams {
        info,
        chosen_quality,
        chosen_url,
        qualities: curated,
        stream_lines: lines,
    })
}

// ---------- 虎牙官方分区与全站直播发现（按需拉取 + TTL 缓存） ----------

static CAT_CACHE: OnceLock<Mutex<Option<(Instant, Vec<CategoryGroup>)>>> = OnceLock::new();
static DISCOVER_CACHE: OnceLock<Mutex<HashMap<(i64, u32), (Instant, DiscoverPage)>>> =
    OnceLock::new();

fn curated_hot_group() -> CategoryGroup {
    let presets: &[(i64, &str)] = &[
        (0, "全部热门"),
        (862, "CS2"),
        (1, "英雄联盟"),
        (2336, "王者荣耀"),
        (5937, "无畏契约"),
        (2793, "绝地求生"),
        (9449, "三角洲行动"),
        (3203, "和平精英"),
        (7, "DOTA2"),
        (6219, "永劫无间"),
        (4, "穿越火线"),
        (2135, "一起看"),
        (1663, "星秀"),
        (2165, "户外"),
        (2633, "二次元"),
        (100032, "主机游戏"),
    ];
    CategoryGroup {
        id: "hot".to_string(),
        name: "热门精选".to_string(),
        items: presets
            .iter()
            .map(|(id, name)| CategoryItem {
                id: id.to_string(),
                name: (*name).to_string(),
                group: "热门精选".to_string(),
            })
            .collect(),
    }
}

pub async fn fetch_categories(client: &Client, force: bool) -> Vec<CategoryGroup> {
    let cache = CAT_CACHE.get_or_init(|| Mutex::new(None));
    if !force {
        if let Ok(guard) = cache.lock() {
            if let Some((ts, ref groups)) = *guard {
                if ts.elapsed() < Duration::from_secs(600) {
                    return groups.clone();
                }
            }
        }
    }

    let specs = [
        (1, "pc", "网游竞技"),
        (2, "console", "单机热游"),
        (3, "mobile", "手游休闲"),
        (8, "ent", "娱乐天地"),
    ];

    let mut groups = vec![curated_hot_group()];
    let futs = specs.iter().map(|(bt, gid, gname)| {
        let cli = client.clone();
        let url = format!("https://live.cdn.huya.com/liveconfig/game/bussLive?bussType={bt}");
        let gid_s = (*gid).to_string();
        let gname_s = (*gname).to_string();
        async move {
            let mut items: Vec<CategoryItem> = Vec::new();
            if let Ok(resp) = cli.get(&url).send().await {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                        for entry in arr.iter().take(28) {
                            let id = value_as_i64(entry.get("gid"));
                            let name = value_as_str(entry.get("gameFullName"));
                            if id > 0 && !name.is_empty() {
                                items.push(CategoryItem {
                                    id: id.to_string(),
                                    name,
                                    group: gname_s.clone(),
                                });
                            }
                        }
                    }
                }
            }
            CategoryGroup {
                id: gid_s,
                name: gname_s,
                items,
            }
        }
    });

    let fetched = futures_util::future::join_all(futs).await;
    for g in fetched {
        if !g.items.is_empty() {
            groups.push(g);
        }
    }

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), groups.clone()));
    }
    groups
}

/// 按主播名/关键词搜索虎牙直播间（合并主播列表与在播房间，优先展示正在直播）
pub async fn search_rooms(client: &Client, keyword: &str) -> Result<Vec<SearchRoomResult>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://search.cdn.huya.com/?m=Search&do=getSearchContent&q={}&uid=0&v=4&typ=-5&livestate=0&rows=20&start=0",
        urlencoding::encode(kw)
    );
    let resp = client
        .get(&url)
        .header("Referer", "https://www.huya.com/")
        .send()
        .await
        .map_err(|e| format!("虎牙搜索请求失败: {e}"))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析虎牙搜索结果失败: {e}"))?;

    let mut by_id: HashMap<String, SearchRoomResult> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    if let Some(docs) = json.pointer("/response/3/docs").and_then(|v| v.as_array()) {
        for d in docs {
            let rid = value_as_str(d.get("room_id"));
            if rid.is_empty() || rid == "0" {
                continue;
            }
            let streamer = value_as_str(d.get("game_nick"));
            let title = value_as_str(d.get("game_roomName"))
                .if_empty_or(|| value_as_str(d.get("game_introduction")));
            let avatar = fix_url(&value_as_str(d.get("game_avatarUrl180"))
                .if_empty_or(|| value_as_str(d.get("game_avatarUrl52"))));
            let cover = fix_url(&value_as_str(d.get("game_screenshot")));
            let category = value_as_str(d.get("game_name"));
            let viewers = value_as_i64(d.get("game_total_count"))
                .max(value_as_i64(d.get("game_activityCount")));
            if !by_id.contains_key(&rid) {
                order.push(rid.clone());
            }
            by_id.insert(
                rid.clone(),
                SearchRoomResult {
                    platform: "huya".to_string(),
                    room_id: rid,
                    streamer: if streamer.is_empty() { "虎牙主播".to_string() } else { streamer },
                    title,
                    avatar,
                    cover,
                    category,
                    is_live: true,
                    viewer_count: viewers,
                },
            );
        }
    }

    if let Some(docs) = json.pointer("/response/1/docs").and_then(|v| v.as_array()) {
        for d in docs {
            let rid = value_as_str(d.get("room_id"));
            if rid.is_empty() || rid == "0" {
                continue;
            }
            let is_live = d
                .get("gameLiveOn")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let streamer = value_as_str(d.get("game_nick"));
            let title = value_as_str(d.get("live_intro"))
                .if_empty_or(|| value_as_str(d.get("recommended_text")));
            let avatar = fix_url(&value_as_str(d.get("game_avatarUrl180"))
                .if_empty_or(|| value_as_str(d.get("game_avatarUrl52"))));
            let category = value_as_str(d.get("game_name"))
                .if_empty_or(|| value_as_str(d.get("rec_game_name")));
            let viewers = value_as_i64(d.get("game_activityCount"));

            if let Some(existing) = by_id.get_mut(&rid) {
                if existing.avatar.is_empty() {
                    existing.avatar = avatar;
                }
                if existing.title.is_empty() {
                    existing.title = title;
                }
                existing.is_live = existing.is_live || is_live;
                existing.viewer_count = existing.viewer_count.max(viewers);
            } else {
                order.push(rid.clone());
                by_id.insert(
                    rid.clone(),
                    SearchRoomResult {
                        platform: "huya".to_string(),
                        room_id: rid,
                        streamer: if streamer.is_empty() { "虎牙主播".to_string() } else { streamer },
                        title,
                        avatar,
                        cover: String::new(),
                        category,
                        is_live,
                        viewer_count: viewers,
                    },
                );
            }
        }
    }

    let mut results: Vec<SearchRoomResult> = order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect();
    results.sort_by(|a, b| {
        b.is_live
            .cmp(&a.is_live)
            .then_with(|| b.viewer_count.cmp(&a.viewer_count))
    });
    results.truncate(24);
    Ok(results)
}

trait StrEmptyExt {
    fn if_empty_or<F: FnOnce() -> String>(self, f: F) -> String;
}

impl StrEmptyExt for String {
    fn if_empty_or<F: FnOnce() -> String>(self, f: F) -> String {
        if self.trim().is_empty() {
            f()
        } else {
            self
        }
    }
}

pub async fn fetch_discover_rooms(
    client: &Client,
    game_id: i64,
    page: u32,
    force: bool,
) -> Result<DiscoverPage, String> {
    let page = page.max(1);
    let cache = DISCOVER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if !force {
        if let Ok(guard) = cache.lock() {
            if let Some((ts, ref cached)) = guard.get(&(game_id, page)) {
                if ts.elapsed() < Duration::from_secs(60) {
                    return Ok(cached.clone());
                }
            }
        }
    }

    let url = if game_id > 0 {
        format!(
            "https://www.huya.com/cache.php?m=LiveList&do=getLiveListByPage&gameId={game_id}&tagAll=0&page={page}"
        )
    } else {
        format!(
            "https://www.huya.com/cache.php?m=LiveList&do=getLiveListByPage&tagAll=0&page={page}"
        )
    };

    let resp = client
        .get(&url)
        .header("Referer", "https://www.huya.com/l")
        .send()
        .await
        .map_err(|e| format!("拉取虎牙直播列表失败: {e}"))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析虎牙直播列表失败: {e}"))?;

    let data = json.get("data").unwrap_or(&Value::Null);
    let total_pages = value_as_i64(data.get("totalPage")).max(1) as u32;
    let datas = data
        .get("datas")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut seen_rooms = HashSet::new();
    let mut rooms = Vec::with_capacity(datas.len());
    for item in datas {
        let profile_room = value_as_str(item.get("profileRoom"));
        let private_host = value_as_str(item.get("privateHost"));
        let room_id = if !profile_room.is_empty() {
            profile_room
        } else {
            private_host
        };
        if room_id.is_empty() || !seen_rooms.insert(room_id.clone()) {
            continue;
        }
        let intro = value_as_str(item.get("introduction"));
        let rname = value_as_str(item.get("roomName"));
        let title = if !intro.is_empty() {
            intro
        } else if !rname.is_empty() {
            rname
        } else {
            format!("虎牙直播间 {room_id}")
        };
        let streamer = value_as_str(item.get("nick"));
        let avatar = fix_url(&value_as_str(item.get("avatar180")));
        let cover = fix_url(&value_as_str(item.get("screenshot")));
        let category = value_as_str(item.get("gameFullName"));
        let gid = value_as_i64(item.get("gid"));
        let viewer_count = value_as_i64(item.get("totalCount"));
        let tag = value_as_str(item.get("recommendTagName"));
        let bluray_rate = value_as_str(item.get("bluRayMBitRate"));

        rooms.push(DiscoverRoom {
            platform: "huya".to_string(),
            room_id,
            title,
            streamer,
            avatar,
            cover,
            category,
            category_id: gid.to_string(),
            viewer_count,
            tag,
            bluray_rate,
        });
    }

    let result = DiscoverPage {
        platform: "huya".to_string(),
        category_id: game_id.to_string(),
        page,
        total_pages,
        rooms,
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((game_id, page), (Instant::now(), result.clone()));
    }

    Ok(result)
}

// ---------- 纯 Rust 虎牙异步实时弹幕循环 ----------

pub async fn run_danmaku_loop<F, S>(
    client: Client,
    room_id: String,
    presenter_uid: Option<i64>,
    mut stop_rx: watch::Receiver<bool>,
    on_danmaku: F,
    on_status: S,
) where
    F: Fn(String, String, String, String) + Send + Sync + 'static,
    S: Fn(String) + Send + Sync + 'static,
{
    let mut uid = presenter_uid;
    if uid.is_none() {
        for _ in 0..3 {
            if *stop_rx.borrow() {
                return;
            }
            if let Ok(info) = fetch_room_info(&client, &room_id, false).await {
                if info.presenter_uid.is_some() {
                    uid = info.presenter_uid;
                    break;
                }
            }
            tokio::select! {
                _ = stop_rx.changed() => { if *stop_rx.borrow() { return; } }
                _ = tokio::time::sleep(Duration::from_millis(1500)) => {}
            }
        }
    }

    let Some(uid) = uid else {
        on_status(format!("未获取到房间 {room_id} 的主播 UID"));
        return;
    };

    on_status(format!("弹幕已连接 (UID={uid})"));

    let join_pkt = tars::build_join_packet(uid, uid, uid);
    let reg_pkt = tars::build_register_packet(uid);
    let hb_pkt = tars::build_heartbeat_packet();
    let mut recent_seen: HashMap<String, Instant> = HashMap::new();

    while !*stop_rx.borrow() {
        let req = match "wss://cdnws.api.huya.com".into_client_request() {
            Ok(r) => r,
            Err(_) => return,
        };

        let conn_res = tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() { return; }
                continue;
            }
            res = tokio_tungstenite::connect_async(req) => res,
        };

        if let Ok((mut ws, _)) = conn_res {
            if ws.send(Message::Binary(join_pkt.clone())).await.is_ok()
                && ws.send(Message::Binary(reg_pkt.clone())).await.is_ok()
            {
                let mut hb_interval = tokio::time::interval(Duration::from_secs(45));
                hb_interval.tick().await; // 跳过首次立即触发

                loop {
                    tokio::select! {
                        _ = stop_rx.changed() => {
                            if *stop_rx.borrow() {
                                let _ = ws.close(None).await;
                                return;
                            }
                        }
                        _ = hb_interval.tick() => {
                            if ws.send(Message::Binary(hb_pkt.clone())).await.is_err() {
                                break;
                            }
                        }
                        msg = ws.next() => {
                            match msg {
                                Some(Ok(Message::Binary(data))) => {
                                    let now = Instant::now();
                                    if recent_seen.len() > 256 {
                                        recent_seen.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(3));
                                    }
                                    for (nick, text, ass_bgr, web_rgb) in tars::extract_danmaku_from_frame(&data) {
                                        let dedup_key = format!("{nick}\0{text}");
                                        if let Some(prev) = recent_seen.get(&dedup_key) {
                                            if now.duration_since(*prev) < Duration::from_millis(2500) {
                                                continue;
                                            }
                                        }
                                        recent_seen.insert(dedup_key, now);
                                        on_danmaku(nick, text, ass_bgr, web_rgb);
                                    }
                                }
                                Some(Ok(Message::Ping(p))) => {
                                    let _ = ws.send(Message::Pong(p)).await;
                                }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                                    break;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        if *stop_rx.borrow() {
            return;
        }
        tokio::select! {
            _ = stop_rx.changed() => { if *stop_rx.borrow() { return; } }
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_verify_huya_rust_pipeline() {
        let client = build_http_client();
        let cats = fetch_categories(&client, true).await;
        assert!(cats.len() >= 2, "categories should load");
        println!("Categories groups: {}", cats.len());

        let page = fetch_discover_rooms(&client, 0, 1, true)
            .await
            .expect("discover rooms should succeed");
        assert!(!page.rooms.is_empty(), "discover rooms should be non-empty");
        println!(
            "Discover page 1/{}: {} rooms, first = {} ({})",
            page.total_pages,
            page.rooms.len(),
            page.rooms[0].room_id,
            page.rooms[0].streamer
        );

        // Pick a live room and verify our pure-Rust FLV signature + auto-probe returns real FLV bytes
        let stream_cli = build_relaxed_stream_client();
        let test_room_id = &page.rooms[0].room_id;
        let resolved = resolve_stream(&client, &stream_cli, test_room_id, "best")
            .await
            .expect("resolve_stream should succeed");
        assert!(!resolved.stream_lines.is_empty(), "stream_lines non-empty");
        println!(
            "Resolved room {} -> {} | lines: {:?} | top quality: {:?}",
            test_room_id,
            resolved.chosen_quality,
            resolved.stream_lines.iter().map(|l| &l.name).collect::<Vec<_>>(),
            resolved.stream_lines[0].qualities.first().map(|q| &q.label)
        );

        let mut resp = stream_cli
            .get(&resolved.chosen_url)
            .header("Origin", "https://www.huya.com")
            .header("Referer", "https://www.huya.com/")
            .send()
            .await
            .expect("FLV HTTP GET should connect");
        assert!(
            resp.status().is_success(),
            "FLV HTTP status was {}",
            resp.status()
        );
        let first_chunk = resp
            .chunk()
            .await
            .expect("read chunk")
            .expect("non-empty chunk");
        assert!(
            first_chunk.len() >= 3 && &first_chunk[..3] == b"FLV",
            "expected FLV header, got {:?}",
            &first_chunk[..first_chunk.len().min(16)]
        );
        // 持续读取 >= 3.2 秒，验证重新签发 seqid 后绝不会出现 0.8s 断流黑屏
        let t_sustain = Instant::now();
        let mut total_b: usize = first_chunk.len();
        while t_sustain.elapsed() < Duration::from_millis(3200) {
            let next_c = tokio::time::timeout(Duration::from_secs(4), resp.chunk())
                .await
                .expect("sustained read timeout")
                .expect("sustained read ok")
                .expect("stream must NOT EOF within 3.2s!");
            total_b += next_c.len();
        }
        println!(
            "LIVE FLV SUSTAINED VERIFIED! HTTP {} | {:.2}s total {} KB | magic: FLV",
            resp.status(),
            t_sustain.elapsed().as_secs_f64(),
            total_b / 1024
        );
    }
}
