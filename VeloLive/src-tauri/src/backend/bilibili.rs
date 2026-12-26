//! B站直播（live.bilibili.com）纯 Rust 解析器：
//! - 自动拉取 buvid3/buvid4 与 WBI 签名密钥（带 TTL 缓存，零外部依赖）；
//! - 房间元数据解析（短号自动转真实房间号）与官方全清晰度/多线路 FLV 拉流（支持可选用户 Cookie 解锁 1080P 原画/2K/4K）；
//! - 按需拉取 B站官方分区目录与实时高人气在播列表（60s 缓存，观看期间零后台开销）；
//! - 纯 Rust 异步 WebSocket 实时弹幕接收循环（支持 plain / zlib / brotli 全协议解压）。

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flate2::read::ZlibDecoder;
use futures_util::{SinkExt, StreamExt};
use md5::{Digest, Md5};
use qrcode::render::svg;
use qrcode::QrCode;
use regex::Regex;
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

use super::models::{
    CategoryGroup, CategoryItem, DiscoverPage, DiscoverRoom, QualityOption, RoomInfo,
    SearchRoomResult, StreamLineGroup,
};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

#[derive(Clone)]
struct BiliWbiAuth {
    fetched_at: Instant,
    buvid3: String,
    buvid4: String,
    mixin_key: String,
}

static AUTH_CACHE: OnceLock<Mutex<Option<BiliWbiAuth>>> = OnceLock::new();
static CAT_CACHE: OnceLock<Mutex<Option<(Instant, Vec<CategoryGroup>)>>> = OnceLock::new();
static DISCOVER_CACHE: OnceLock<Mutex<HashMap<(String, u32), (Instant, DiscoverPage)>>> =
    OnceLock::new();

pub struct ResolvedBiliStream {
    pub info: RoomInfo,
    pub chosen_url: String,
    pub chosen_quality: String,
    pub qualities: Vec<String>,
    pub stream_lines: Vec<StreamLineGroup>,
    pub cookie_header: Option<String>,
}

fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    let out = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in out {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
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

pub fn normalize_room(raw_input: &str) -> (String, String) {
    let text = raw_input.trim();
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    let re = RE_URL.get_or_init(|| {
        Regex::new(r"(?i)live\.bilibili\.com/(?:blanc/|h5/)?(\d+)").unwrap()
    });
    let room = if let Some(cap) = re.captures(text) {
        cap[1].to_string()
    } else {
        text.trim_matches(|c| c == '/' || c == ' ').to_string()
    };
    let room = if room.is_empty() {
        "6".to_string()
    } else {
        room
    };
    let url = format!("https://live.bilibili.com/{room}");
    (room, url)
}

fn normalize_user_cookie(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.contains('=') {
        s.to_string()
    } else {
        // 允许用户直接粘贴纯 SESSDATA 值
        format!("SESSDATA={s}")
    }
}

fn merge_cookie(auth: &BiliWbiAuth, user_cookie: &str) -> String {
    let u = normalize_user_cookie(user_cookie);
    let mut parts = Vec::new();
    if !auth.buvid3.is_empty() && !u.contains("buvid3=") {
        parts.push(format!("buvid3={}", auth.buvid3));
    }
    if !auth.buvid4.is_empty() && !u.contains("buvid4=") {
        parts.push(format!("buvid4={}", auth.buvid4));
    }
    if !u.is_empty() {
        parts.push(u);
    }
    parts.join("; ")
}

fn extract_dede_uid(user_cookie: &str) -> u64 {
    for seg in user_cookie.split(';') {
        if let Some((k, v)) = seg.trim().split_once('=') {
            if k.trim().eq_ignore_ascii_case("DedeUserID") {
                if let Ok(uid) = v.trim().parse::<u64>() {
                    return uid;
                }
            }
        }
    }
    0
}

async fn ensure_wbi_auth(client: &Client) -> BiliWbiAuth {
    let cache = AUTH_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(ref cached) = *guard {
            if cached.fetched_at.elapsed() < Duration::from_secs(3000)
                && !cached.mixin_key.is_empty()
            {
                return cached.clone();
            }
        }
    }

    let mut buvid3 = String::new();
    let mut buvid4 = String::new();
    if let Ok(resp) = client
        .get("https://api.bilibili.com/x/frontend/finger/spi")
        .header("Referer", "https://live.bilibili.com/")
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(d) = json.get("data") {
                buvid3 = value_as_str(d.get("b_3"));
                buvid4 = value_as_str(d.get("b_4"));
            }
        }
    }

    let mut mixin_key = String::new();
    let cookie = format!("buvid3={buvid3}; buvid4={buvid4}");
    if let Ok(resp) = client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("Referer", "https://live.bilibili.com/")
        .header("Cookie", &cookie)
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(wbi) = json.get("data").and_then(|d| d.get("wbi_img")) {
                let img_url = value_as_str(wbi.get("img_url"));
                let sub_url = value_as_str(wbi.get("sub_url"));
                let img_key = img_url
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .split('.')
                    .next()
                    .unwrap_or("");
                let sub_key = sub_url
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .split('.')
                    .next()
                    .unwrap_or("");
                let raw: Vec<char> = format!("{img_key}{sub_key}").chars().collect();
                if raw.len() >= 64 {
                    mixin_key = MIXIN_KEY_ENC_TAB
                        .iter()
                        .take(32)
                        .filter_map(|&idx| raw.get(idx))
                        .collect();
                }
            }
        }
    }

    let auth = BiliWbiAuth {
        fetched_at: Instant::now(),
        buvid3,
        buvid4,
        mixin_key,
    };
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(auth.clone());
    }
    auth
}

fn sign_wbi_query(params: &[(&str, String)], mixin_key: &str) -> String {
    let wts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string();
    let mut pairs: Vec<(String, String)> = params
        .iter()
        .map(|(k, v)| {
            let clean: String = v
                .chars()
                .filter(|c| !matches!(c, '!' | '\'' | '(' | ')' | '*'))
                .collect();
            ((*k).to_string(), clean)
        })
        .collect();
    pairs.push(("wts".to_string(), wts));
    pairs.sort_by(|a, b| a.0.cmp(&b.0));

    let qs = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let w_rid = md5_hex(&format!("{qs}{mixin_key}"));
    format!("{qs}&w_rid={w_rid}")
}

pub async fn fetch_room_info(
    client: &Client,
    raw_input: &str,
    user_cookie: &str,
    with_qualities: bool,
) -> Result<RoomInfo, String> {
    let (room_raw, _) = normalize_room(raw_input);
    let auth = ensure_wbi_auth(client).await;
    let cookie = merge_cookie(&auth, user_cookie);

    let resp = client
        .get(format!(
            "https://api.live.bilibili.com/room/v1/Room/get_info?room_id={room_raw}"
        ))
        .header("Referer", "https://live.bilibili.com/")
        .header("Cookie", &cookie)
        .send()
        .await
        .map_err(|e| format!("获取 B站直播间信息失败: {e}"))?;

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站房间信息失败: {e}"))?;
    if value_as_i64(json.get("code")) != 0 {
        let msg = value_as_str(json.get("message"));
        return Err(if msg.is_empty() {
            format!("未找到 B站直播间 {room_raw}")
        } else {
            format!("B站直播间 {room_raw}: {msg}")
        });
    }

    let data = json
        .get("data")
        .ok_or_else(|| format!("未找到 B站直播间 {room_raw}"))?;
    let real_rid = {
        let n = value_as_i64(data.get("room_id"));
        if n > 0 {
            n.to_string()
        } else {
            room_raw.clone()
        }
    };
    let uid = value_as_i64(data.get("uid"));
    let live_status = value_as_i64(data.get("live_status"));
    let is_live = live_status == 1;
    let title = {
        let s = value_as_str(data.get("title"));
        if s.is_empty() {
            format!("B站直播间 {real_rid}")
        } else {
            s
        }
    };
    let cover = {
        let k = value_as_str(data.get("keyframe"));
        let u = value_as_str(data.get("user_cover"));
        fix_url(if !k.is_empty() { &k } else { &u })
    };
    let category = value_as_str(data.get("area_name"));
    let viewer_count = value_as_i64(data.get("online"));

    let mut streamer = format!("B站主播 {real_rid}");
    let mut avatar = String::new();
    if uid > 0 {
        if let Ok(ar) = client
            .get(format!(
                "https://api.live.bilibili.com/live_user/v1/Master/info?uid={uid}"
            ))
            .header("Referer", "https://live.bilibili.com/")
            .header("Cookie", &cookie)
            .send()
            .await
        {
            if let Ok(aj) = ar.json::<Value>().await {
                if let Some(uinfo) = aj.get("data").and_then(|d| d.get("info")) {
                    let uname = value_as_str(uinfo.get("uname"));
                    let face = fix_url(&value_as_str(uinfo.get("face")));
                    if !uname.is_empty() {
                        streamer = uname;
                    }
                    if !face.is_empty() {
                        avatar = face;
                    }
                }
            }
        }
    }

    let mut info = RoomInfo {
        platform: "bilibili".to_string(),
        room_id: real_rid.clone(),
        url: format!("https://live.bilibili.com/{real_rid}"),
        title,
        streamer,
        avatar,
        cover,
        category,
        is_live,
        viewer_count,
        presenter_uid: if uid > 0 { Some(uid) } else { None },
        qualities: Vec::new(),
        stream_lines: Vec::new(),
    };

    if with_qualities && info.is_live {
        if let Ok(resolved) =
            resolve_playinfo(client, &real_rid, "best", &cookie, !user_cookie.trim().is_empty())
                .await
        {
            info.stream_lines = resolved.3;
            info.qualities = resolved.2;
        }
    }

    Ok(info)
}

fn qn_default_label(qn: i64) -> &'static str {
    match qn {
        30000 => "杜比",
        25000 => "杜比视界",
        20000 => "4K",
        15000 => "2K",
        10000 => "原画",
        400 => "蓝光",
        250 => "超清",
        150 => "高清",
        80 => "流畅",
        _ => "清晰度",
    }
}

fn parse_bili_quality(quality: &str) -> (usize, i64) {
    let q = quality.trim();
    if let Some(rest) = q.strip_prefix("line:") {
        if let Some((line_s, qn_s)) = rest.split_once(":qn:") {
            let line_idx = line_s.parse::<usize>().unwrap_or(0);
            let qn = qn_s.parse::<i64>().unwrap_or(10000);
            return (line_idx, qn);
        }
    }
    (0, 10000)
}

async fn resolve_playinfo(
    client: &Client,
    real_rid: &str,
    quality: &str,
    cookie: &str,
    has_user_cookie: bool,
) -> Result<(String, String, Vec<String>, Vec<StreamLineGroup>), String> {
    let (req_line_idx, req_qn) = parse_bili_quality(quality);
    let url = format!(
        "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id={real_rid}&no_playurl=0&mask=1&qn={req_qn}&platform=web&protocol=0,1&format=0,1,2&codec=0,1&dolby=5&panorama=1"
    );

    let resp = client
        .get(&url)
        .header("Referer", format!("https://live.bilibili.com/{real_rid}"))
        .header("Origin", "https://live.bilibili.com")
        .header("Cookie", cookie)
        .send()
        .await
        .map_err(|e| format!("请求 B站直播流地址失败: {e}"))?;

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站直播流响应失败: {e}"))?;
    if value_as_i64(json.get("code")) != 0 {
        return Err("获取 B站直播流失败".to_string());
    }

    let playurl = json
        .get("data")
        .and_then(|d| d.get("playurl_info"))
        .and_then(|p| p.get("playurl"))
        .ok_or_else(|| "B站直播间当前未开播或无可用播放流".to_string())?;

    // 精确提取 B站直播间官方完整画质名（如 "1080P 原画（高帧率）" / "1080P 蓝光" / "720P 超清"）
    let mut qn_desc_map: HashMap<i64, String> = HashMap::new();
    if let Some(arr) = playurl.get("g_qn_desc").and_then(|v| v.as_array()) {
        for item in arr {
            let qn = value_as_i64(item.get("qn"));
            if qn <= 0 {
                continue;
            }
            let detail = item
                .get("media_base_desc")
                .and_then(|m| m.get("detail_desc"));
            let detail_desc = value_as_str(detail.and_then(|d| d.get("desc")));
            let tags: Vec<String> = detail
                .and_then(|d| d.get("tag"))
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            let label = if !detail_desc.is_empty() {
                if !tags.is_empty() {
                    format!("{detail_desc}（{}）", tags.join(" · "))
                } else {
                    detail_desc
                }
            } else {
                let short_desc = value_as_str(item.get("desc"));
                if !short_desc.is_empty() {
                    short_desc
                } else {
                    qn_default_label(qn).to_string()
                }
            };
            qn_desc_map.insert(qn, label);
        }
    }

    let streams = playurl
        .get("stream")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "B站未返回有效播放流列表".to_string())?;

    // 优先选择 http_stream (flv) + avc，其次 hevc，其次 http_hls
    let mut picked_codec: Option<&Value> = None;
    let search_order = [
        ("http_stream", "flv", "avc"),
        ("http_stream", "flv", "hevc"),
        ("http_hls", "fmp4", "avc"),
        ("http_hls", "ts", "avc"),
    ];
    'outer: for (want_proto, want_fmt, want_codec) in search_order {
        for s in streams {
            if value_as_str(s.get("protocol_name")) != want_proto {
                continue;
            }
            if let Some(fmts) = s.get("format").and_then(|v| v.as_array()) {
                for f in fmts {
                    if value_as_str(f.get("format_name")) != want_fmt {
                        continue;
                    }
                    if let Some(codecs) = f.get("codec").and_then(|v| v.as_array()) {
                        for c in codecs {
                            if value_as_str(c.get("codec_name")) == want_codec {
                                let has_url = c
                                    .get("url_info")
                                    .and_then(|v| v.as_array())
                                    .map(|a| !a.is_empty())
                                    .unwrap_or(false);
                                if has_url {
                                    picked_codec = Some(c);
                                    break 'outer;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let codec = picked_codec.ok_or_else(|| "未找到兼容的 B站 FLV/HLS 直播流".to_string())?;
    let base_url = value_as_str(codec.get("base_url"));
    let current_qn = value_as_i64(codec.get("current_qn"));
    let mut accept_qn: Vec<i64> = codec
        .get("accept_qn")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_i64())
                .filter(|&q| q > 0)
                .collect()
        })
        .unwrap_or_default();
    if accept_qn.is_empty() && current_qn > 0 {
        accept_qn.push(current_qn);
    }
    if current_qn > 0 && !accept_qn.contains(&current_qn) {
        accept_qn.push(current_qn);
    }
    accept_qn.sort_by(|a, b| b.cmp(a));
    accept_qn.dedup();

    let url_infos = codec
        .get("url_info")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if url_infos.is_empty() {
        return Err("B站 CDN 节点列表为空".to_string());
    }

    let mut urls: Vec<String> = Vec::new();
    for u in &url_infos {
        let host = value_as_str(u.get("host"));
        let extra = value_as_str(u.get("extra"));
        if !host.is_empty() {
            urls.push(format!("{host}{base_url}{extra}"));
        }
    }
    if urls.is_empty() {
        return Err("B站直播流地址拼接失败".to_string());
    }

    let chosen_line = req_line_idx.min(urls.len().saturating_sub(1));
    let chosen_url = urls[chosen_line].clone();

    // 严格按当前房间 accept_qn 输出官方选项，不虚增“自动最优”；未登录被限流的高画质明确标注「需登录」
    let mut stream_lines = Vec::new();
    let mut all_codes = Vec::new();

    for idx in 0..urls.len().min(5) {
        let line_name = if idx == 0 {
            "主线".to_string()
        } else {
            format!("备线 {idx}")
        };
        let mut qualities = Vec::new();
        for &qn in &accept_qn {
            let base_label = qn_desc_map
                .get(&qn)
                .cloned()
                .unwrap_or_else(|| qn_default_label(qn).to_string());
            let requires_auth = qn > current_qn
                && qn >= 400
                && (!has_user_cookie || (req_qn >= 400 && current_qn < req_qn));
            let label = if requires_auth {
                format!("{base_label} · 需登录")
            } else {
                base_label
            };
            let code = format!("line:{idx}:qn:{qn}");
            qualities.push(QualityOption {
                code: code.clone(),
                label,
                tier: format!("qn:{qn}"),
                requires_auth,
            });
            all_codes.push(code);
        }

        stream_lines.push(StreamLineGroup {
            id: format!("line_{idx}"),
            name: line_name,
            qualities,
        });
    }

    let actual_qn = if current_qn > 0 {
        current_qn
    } else {
        accept_qn.first().copied().unwrap_or(250)
    };
    let chosen_quality = format!("line:{chosen_line}:qn:{actual_qn}");

    Ok((chosen_url, chosen_quality, all_codes, stream_lines))
}

pub async fn resolve_stream(
    client: &Client,
    raw_input: &str,
    quality: &str,
    user_cookie: &str,
) -> Result<ResolvedBiliStream, String> {
    let mut info = fetch_room_info(client, raw_input, user_cookie, false).await?;
    if !info.is_live {
        return Err(format!("B站房间 {} ({}) 当前未开播", info.room_id, info.streamer));
    }

    let auth = ensure_wbi_auth(client).await;
    let cookie = merge_cookie(&auth, user_cookie);
    let (chosen_url, chosen_quality, qualities, stream_lines) = resolve_playinfo(
        client,
        &info.room_id,
        quality,
        &cookie,
        !user_cookie.trim().is_empty(),
    )
    .await?;

    info.qualities = qualities.clone();
    info.stream_lines = stream_lines.clone();

    Ok(ResolvedBiliStream {
        info,
        chosen_url,
        chosen_quality,
        qualities,
        stream_lines,
        cookie_header: if cookie.is_empty() {
            None
        } else {
            Some(cookie)
        },
    })
}

// ---------- B站分区目录与按需直播列表 ----------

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

    let mut groups: Vec<CategoryGroup> = Vec::new();
    let mut hot_items: Vec<CategoryItem> = vec![CategoryItem {
        id: "0:0".to_string(),
        name: "全部热门".to_string(),
        group: "热门精选".to_string(),
    }];

    if let Ok(resp) = client
        .get("https://api.live.bilibili.com/xlive/web-interface/v1/index/getWebAreaList?source_id=2")
        .header("Referer", "https://live.bilibili.com/")
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(parents) = json
                .get("data")
                .and_then(|d| d.get("data"))
                .and_then(|v| v.as_array())
            {
                let mut parent_groups = Vec::new();
                let mut all_subs: Vec<(String, String)> = Vec::new();

                for p in parents.iter().take(10) {
                    let pid = value_as_i64(p.get("id"));
                    let pname = value_as_str(p.get("name"));
                    if pid <= 0 || pname.is_empty() {
                        continue;
                    }
                    let mut items = vec![CategoryItem {
                        id: format!("{pid}:0"),
                        name: format!("全部{pname}"),
                        group: pname.clone(),
                    }];
                    if let Some(sub_list) = p.get("list").and_then(|v| v.as_array()) {
                        for sub in sub_list.iter().take(28) {
                            let aid = value_as_str(sub.get("id"));
                            let aname = value_as_str(sub.get("name"));
                            if !aid.is_empty() && !aname.is_empty() {
                                let composite = format!("{pid}:{aid}");
                                all_subs.push((aname.clone(), composite.clone()));
                                items.push(CategoryItem {
                                    id: composite,
                                    name: aname,
                                    group: pname.clone(),
                                });
                            }
                        }
                    }
                    parent_groups.push(CategoryGroup {
                        id: format!("p_{pid}"),
                        name: pname,
                        items,
                    });
                }

                let preferred = [
                    "英雄联盟",
                    "CS2",
                    "无畏契约",
                    "王者荣耀",
                    "虚拟日常",
                    "虚拟Gamer",
                    "主机游戏",
                    "原神",
                    "绝地求生",
                    "DOTA2",
                    "聊天电台",
                    "影音馆",
                    "颜值",
                ];
                let mut used = HashSet::new();
                for target in preferred {
                    if let Some((_, cid)) = all_subs.iter().find(|(n, _)| n == target) {
                        if used.insert(cid.clone()) {
                            hot_items.push(CategoryItem {
                                id: cid.clone(),
                                name: target.to_string(),
                                group: "热门精选".to_string(),
                            });
                        }
                    }
                }

                groups.push(CategoryGroup {
                    id: "hot".to_string(),
                    name: "热门精选".to_string(),
                    items: std::mem::take(&mut hot_items),
                });
                groups.extend(parent_groups);
            }
        }
    }

    if groups.is_empty() {
        groups.push(CategoryGroup {
            id: "hot".to_string(),
            name: "热门精选".to_string(),
            items: hot_items,
        });
    }

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), groups.clone()));
    }
    groups
}

pub async fn fetch_discover_rooms(
    client: &Client,
    category_id: &str,
    page: u32,
    force: bool,
) -> Result<DiscoverPage, String> {
    let page = page.max(1);
    let cat_key = if category_id.trim().is_empty() || category_id.trim() == "0" {
        "0:0".to_string()
    } else {
        category_id.trim().to_string()
    };

    let cache = DISCOVER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if !force {
        if let Ok(guard) = cache.lock() {
            if let Some((ts, ref cached)) = guard.get(&(cat_key.clone(), page)) {
                if ts.elapsed() < Duration::from_secs(60) {
                    return Ok(cached.clone());
                }
            }
        }
    }

    let (pid, aid) = match cat_key.split_once(':') {
        Some((p, a)) => (p.parse::<i64>().unwrap_or(0), a.parse::<i64>().unwrap_or(0)),
        None => (cat_key.parse::<i64>().unwrap_or(0), 0),
    };

    let auth = ensure_wbi_auth(client).await;
    let cookie = merge_cookie(&auth, "");
    let url = format!(
        "https://api.live.bilibili.com/room/v3/area/getRoomList?platform=web&parent_area_id={pid}&cate_id=0&area_id={aid}&sort_type=online&page={page}&page_size=30&tag_version=1"
    );

    let resp = client
        .get(&url)
        .header("Referer", "https://live.bilibili.com/")
        .header("Cookie", &cookie)
        .send()
        .await
        .map_err(|e| format!("拉取 B站直播列表失败: {e}"))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站直播列表失败: {e}"))?;

    if value_as_i64(json.get("code")) != 0 {
        return Err(format!(
            "B站直播列表接口异常 ({})",
            value_as_i64(json.get("code"))
        ));
    }

    let data = json.get("data").unwrap_or(&Value::Null);
    let list = data
        .get("list")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let count = value_as_i64(data.get("count"));
    let total_pages = if count > 0 {
        ((count + 29) / 30).clamp(1, 50) as u32
    } else if list.len() >= 30 {
        page + 1
    } else {
        page
    };

    let mut seen = HashSet::new();
    let mut rooms = Vec::with_capacity(list.len());
    for item in list {
        let rid = value_as_i64(item.get("roomid"));
        if rid <= 0 {
            continue;
        }
        let room_id = rid.to_string();
        if !seen.insert(room_id.clone()) {
            continue;
        }
        let title = {
            let s = value_as_str(item.get("title"));
            if s.is_empty() {
                format!("B站直播间 {room_id}")
            } else {
                s
            }
        };
        let streamer = value_as_str(item.get("uname"));
        let avatar = fix_url(&value_as_str(item.get("face")));
        let cover = {
            let u1 = value_as_str(item.get("user_cover"));
            let u2 = value_as_str(item.get("cover"));
            let u3 = value_as_str(item.get("system_cover"));
            fix_url(if !u1.is_empty() {
                &u1
            } else if !u2.is_empty() {
                &u2
            } else {
                &u3
            })
        };
        let category = value_as_str(item.get("area_name"));
        let viewer_count = value_as_i64(item.get("online"));

        rooms.push(DiscoverRoom {
            platform: "bilibili".to_string(),
            room_id,
            title,
            streamer,
            avatar,
            cover,
            category,
            category_id: cat_key.clone(),
            viewer_count,
            tag: String::new(),
            bluray_rate: String::new(),
        });
    }

    let result = DiscoverPage {
        platform: "bilibili".to_string(),
        category_id: cat_key.clone(),
        page,
        total_pages,
        rooms,
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert((cat_key, page), (Instant::now(), result.clone()));
    }

    Ok(result)
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// 按主播名/关键词搜索 B站直播间（WBI 签名并发合并 live_room 与 live_user）
pub async fn search_rooms(
    client: &Client,
    keyword: &str,
    user_cookie: &str,
) -> Result<Vec<SearchRoomResult>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(Vec::new());
    }
    let auth = ensure_wbi_auth(client).await;
    let cookie = merge_cookie(&auth, user_cookie);

    let qs_room = sign_wbi_query(
        &[
            ("keyword", kw.to_string()),
            ("page", "1".to_string()),
            ("page_size", "20".to_string()),
            ("search_type", "live_room".to_string()),
        ],
        &auth.mixin_key,
    );
    let qs_user = sign_wbi_query(
        &[
            ("keyword", kw.to_string()),
            ("page", "1".to_string()),
            ("page_size", "16".to_string()),
            ("search_type", "live_user".to_string()),
        ],
        &auth.mixin_key,
    );

    let url_room = format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{qs_room}");
    let url_user = format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{qs_user}");

    let (res_room, res_user) = tokio::join!(
        client
            .get(&url_room)
            .header("Referer", "https://search.bilibili.com/")
            .header("Origin", "https://search.bilibili.com")
            .header("Cookie", &cookie)
            .send(),
        client
            .get(&url_user)
            .header("Referer", "https://search.bilibili.com/")
            .header("Origin", "https://search.bilibili.com")
            .header("Cookie", &cookie)
            .send(),
    );

    let mut by_id: HashMap<String, SearchRoomResult> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    if let Ok(resp) = res_room {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(arr) = json.pointer("/data/result").and_then(|v| v.as_array()) {
                for item in arr {
                    let rid = value_as_str(item.get("roomid"));
                    if rid.is_empty() || rid == "0" {
                        continue;
                    }
                    let streamer = strip_html_tags(&value_as_str(item.get("uname")));
                    let title = strip_html_tags(&value_as_str(item.get("title")));
                    let avatar = fix_url(&value_as_str(item.get("uface")));
                    let cover = fix_url(&value_as_str(item.get("cover")));
                    let cover = if cover.is_empty() {
                        fix_url(&value_as_str(item.get("user_cover")))
                    } else {
                        cover
                    };
                    let category = strip_html_tags(&value_as_str(item.get("cate_name")));
                    let is_live = value_as_i64(item.get("live_status")) == 1;
                    let viewers = value_as_i64(item.get("online"));
                    if !by_id.contains_key(&rid) {
                        order.push(rid.clone());
                    }
                    by_id.insert(
                        rid.clone(),
                        SearchRoomResult {
                            platform: "bilibili".to_string(),
                            room_id: rid,
                            streamer: if streamer.is_empty() { "B站主播".to_string() } else { streamer },
                            title,
                            avatar,
                            cover,
                            category,
                            is_live,
                            viewer_count: viewers,
                        },
                    );
                }
            }
        }
    }

    if let Ok(resp) = res_user {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(arr) = json.pointer("/data/result").and_then(|v| v.as_array()) {
                for item in arr {
                    let rid = value_as_str(item.get("roomid"));
                    if rid.is_empty() || rid == "0" {
                        continue;
                    }
                    let streamer = strip_html_tags(&value_as_str(item.get("uname")));
                    let avatar = fix_url(&value_as_str(item.get("uface")));
                    let category = strip_html_tags(&value_as_str(item.get("cate_name")));
                    let is_live = value_as_i64(item.get("live_status")) == 1
                        || item.get("is_live").and_then(|v| v.as_bool()).unwrap_or(false);
                    let viewers = value_as_i64(item.get("online"));

                    if let Some(existing) = by_id.get_mut(&rid) {
                        if existing.avatar.is_empty() {
                            existing.avatar = avatar;
                        }
                        existing.is_live = existing.is_live || is_live;
                    } else {
                        order.push(rid.clone());
                        by_id.insert(
                            rid.clone(),
                            SearchRoomResult {
                                platform: "bilibili".to_string(),
                                room_id: rid,
                                streamer: if streamer.is_empty() { "B站主播".to_string() } else { streamer },
                                title: if is_live { format!("{category} 直播中") } else { "暂未开播".to_string() },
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

// ---------- 纯 Rust B站 WebSocket 实时弹幕循环 ----------

fn encode_bili_packet(op: u32, body: &[u8]) -> Vec<u8> {
    let total_len = (16 + body.len()) as u32;
    let mut buf = Vec::with_capacity(total_len as usize);
    buf.extend_from_slice(&total_len.to_be_bytes());
    buf.extend_from_slice(&16u16.to_be_bytes()); // header_len
    buf.extend_from_slice(&1u16.to_be_bytes()); // proto_ver
    buf.extend_from_slice(&op.to_be_bytes());
    buf.extend_from_slice(&1u32.to_be_bytes()); // seq
    buf.extend_from_slice(body);
    buf
}

fn color_from_u32(rgb: u32) -> (String, String) {
    let c = if rgb == 0 { 0xFFFFFF } else { rgb & 0xFFFFFF };
    let r = (c >> 16) & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = c & 0xFF;
    (
        format!("{:02X}{:02X}{:02X}", b, g, r),
        format!("#{:02X}{:02X}{:02X}", r, g, b),
    )
}

fn decode_bili_frames(data: &[u8], out: &mut Vec<(String, String, String, String)>) {
    let mut pos = 0usize;
    while pos + 16 <= data.len() {
        let pkt_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let hdr_len = u16::from_be_bytes([data[pos + 4], data[pos + 5]]) as usize;
        let ver = u16::from_be_bytes([data[pos + 6], data[pos + 7]]);
        let op = u32::from_be_bytes([data[pos + 8], data[pos + 9], data[pos + 10], data[pos + 11]]);

        if pkt_len < 16 || hdr_len < 16 || pos + pkt_len > data.len() || hdr_len > pkt_len {
            break;
        }
        let body = &data[pos + hdr_len..pos + pkt_len];
        pos += pkt_len;

        if op != 5 {
            continue;
        }

        match ver {
            0 => {
                if let Ok(val) = serde_json::from_slice::<Value>(body) {
                    let cmd = value_as_str(val.get("cmd"));
                    if cmd == "DANMU_MSG" || cmd.starts_with("DANMU_MSG:") {
                        if let Some(info) = val.get("info").and_then(|v| v.as_array()) {
                            let text = info
                                .get(1)
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if !text.is_empty() {
                                let nick = info
                                    .get(2)
                                    .and_then(|v| v.as_array())
                                    .and_then(|a| a.get(1))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let col_u32 = info
                                    .first()
                                    .and_then(|v| v.as_array())
                                    .and_then(|a| a.get(3))
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0xFFFFFF) as u32;
                                let (bgr, rgb) = color_from_u32(col_u32);
                                out.push((nick, text, bgr, rgb));
                            }
                        }
                    }
                }
            }
            2 => {
                let mut dec = ZlibDecoder::new(body);
                let mut raw = Vec::new();
                if dec.read_to_end(&mut raw).is_ok() && !raw.is_empty() {
                    decode_bili_frames(&raw, out);
                }
            }
            3 => {
                let mut input = std::io::Cursor::new(body);
                let mut raw = Vec::new();
                if brotli_decompressor::BrotliDecompress(&mut input, &mut raw).is_ok()
                    && !raw.is_empty()
                {
                    decode_bili_frames(&raw, out);
                }
            }
            _ => {}
        }
    }
}

pub async fn run_danmaku_loop<F, S>(
    client: Client,
    room_id: String,
    user_cookie: String,
    mut stop_rx: watch::Receiver<bool>,
    on_danmaku: F,
    on_status: S,
) where
    F: Fn(String, String, String, String) + Send + Sync + 'static,
    S: Fn(String) + Send + Sync + 'static,
{
    let room_num = match room_id.parse::<u64>() {
        Ok(n) if n > 0 => n,
        _ => return,
    };

    let auth = ensure_wbi_auth(&client).await;
    let cookie = merge_cookie(&auth, &user_cookie);
    let uid = extract_dede_uid(&user_cookie);

    let mut ws_urls: Vec<String> = Vec::new();
    let mut dm_token = String::new();

    if !auth.mixin_key.is_empty() {
        let qs = sign_wbi_query(
            &[("id", room_id.clone()), ("type", "0".to_string())],
            &auth.mixin_key,
        );
        if let Ok(resp) = client
            .get(format!(
                "https://api.live.bilibili.com/xlive/web-room/v1/index/getDanmuInfo?{qs}"
            ))
            .header("Referer", format!("https://live.bilibili.com/{room_id}"))
            .header("Cookie", &cookie)
            .send()
            .await
        {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(d) = json.get("data") {
                    dm_token = value_as_str(d.get("token"));
                    if let Some(hosts) = d.get("host_list").and_then(|v| v.as_array()) {
                        for h in hosts {
                            let host = value_as_str(h.get("host"));
                            let port = value_as_i64(h.get("wss_port"));
                            if !host.is_empty() {
                                let p = if port > 0 { port } else { 443 };
                                ws_urls.push(format!("wss://{host}:{p}/sub"));
                            }
                        }
                    }
                }
            }
        }
    }

    if ws_urls.is_empty() {
        ws_urls.push("wss://broadcastlv.chat.bilibili.com:443/sub".to_string());
    }

    let auth_body = json!({
        "uid": uid,
        "roomid": room_num,
        "protover": 3,
        "buvid": auth.buvid3,
        "platform": "web",
        "type": 2,
        "key": dm_token,
    })
    .to_string();
    let auth_pkt = encode_bili_packet(7, auth_body.as_bytes());
    let hb_pkt = encode_bili_packet(2, b"[object Object]");

    let mut attempt = 0usize;
    while !*stop_rx.borrow() {
        let ep = &ws_urls[attempt % ws_urls.len()];
        attempt = attempt.wrapping_add(1);

        let req = match ep.as_str().into_client_request() {
            Ok(mut r) => {
                r.headers_mut().insert(
                    "Origin",
                    HeaderValue::from_static("https://live.bilibili.com"),
                );
                r.headers_mut()
                    .insert("User-Agent", HeaderValue::from_static(USER_AGENT));
                r
            }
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
            on_status(format!("B站弹幕已连接 (房间 {room_id})"));
            if ws.send(Message::Binary(auth_pkt.clone())).await.is_ok() {
                let mut hb_interval = tokio::time::interval(Duration::from_secs(30));
                hb_interval.tick().await;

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
                                    let mut items = Vec::new();
                                    decode_bili_frames(&data, &mut items);
                                    for (nick, text, bgr, rgb) in items {
                                        on_danmaku(nick, text, bgr, rgb);
                                    }
                                }
                                Some(Ok(Message::Ping(p))) => {
                                    let _ = ws.send(Message::Pong(p)).await;
                                }
                                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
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

// ---------- B站官方扫码登录（一键解锁 1080P60 原画 / 2K / 4K 与完整弹幕昵称） ----------

#[derive(Debug, Clone, Serialize)]
pub struct BiliQrSession {
    pub qrcode_key: String,
    pub url: String,
    pub svg: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BiliLoginUser {
    pub logged_in: bool,
    pub uname: String,
    pub face: String,
    pub mid: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BiliQrPollResult {
    pub status: String, // "waiting" | "scanned" | "expired" | "confirmed"
    pub message: String,
    #[serde(skip_serializing)]
    pub cookie: Option<String>,
    pub user: Option<BiliLoginUser>,
}

pub async fn generate_qr_login(client: &Client) -> Result<BiliQrSession, String> {
    let resp = client
        .get("https://passport.bilibili.com/x/passport-login/web/qrcode/generate")
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .await
        .map_err(|e| format!("申请 B站登录二维码失败: {e}"))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站二维码响应失败: {e}"))?;
    if value_as_i64(json.get("code")) != 0 {
        return Err("B站二维码服务暂不可用".to_string());
    }
    let data = json
        .get("data")
        .ok_or_else(|| "B站二维码返回数据为空".to_string())?;
    let url = value_as_str(data.get("url"));
    let qrcode_key = value_as_str(data.get("qrcode_key"));
    if url.is_empty() || qrcode_key.is_empty() {
        return Err("未获取到有效的登录二维码参数".to_string());
    }

    let code = QrCode::new(url.as_bytes()).map_err(|e| format!("生成二维码图形失败: {e}"))?;
    let svg_str = code
        .render::<svg::Color>()
        .min_dimensions(180, 180)
        .quiet_zone(true)
        .dark_color(svg::Color("#0f131a"))
        .light_color(svg::Color("#ffffff"))
        .build();

    Ok(BiliQrSession {
        qrcode_key,
        url,
        svg: svg_str,
    })
}

pub async fn fetch_login_user(client: &Client, user_cookie: &str) -> BiliLoginUser {
    let normalized = normalize_user_cookie(user_cookie);
    if normalized.is_empty() {
        return BiliLoginUser {
            logged_in: false,
            uname: String::new(),
            face: String::new(),
            mid: 0,
        };
    }
    let auth = ensure_wbi_auth(client).await;
    let cookie = merge_cookie(&auth, &normalized);
    if let Ok(resp) = client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("Referer", "https://live.bilibili.com/")
        .header("Cookie", &cookie)
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(d) = json.get("data") {
                let is_login = d
                    .get("isLogin")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if is_login {
                    return BiliLoginUser {
                        logged_in: true,
                        uname: value_as_str(d.get("uname")),
                        face: fix_url(&value_as_str(d.get("face"))),
                        mid: value_as_i64(d.get("mid")),
                    };
                }
            }
        }
    }
    BiliLoginUser {
        logged_in: false,
        uname: String::new(),
        face: String::new(),
        mid: 0,
    }
}

pub async fn poll_qr_login(client: &Client, qrcode_key: &str) -> Result<BiliQrPollResult, String> {
    let resp = client
        .get("https://passport.bilibili.com/x/passport-login/web/qrcode/poll")
        .query(&[("qrcode_key", qrcode_key)])
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .await
        .map_err(|e| format!("查询扫码状态失败: {e}"))?;

    // 从 Set-Cookie 响应头提取凭据
    let mut cookie_map: HashMap<String, String> = HashMap::new();
    for val in resp.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Ok(raw) = val.to_str() {
            if let Some(first_pair) = raw.split(';').next() {
                if let Some((k, v)) = first_pair.trim().split_once('=') {
                    let key = k.trim();
                    if matches!(
                        key,
                        "SESSDATA" | "bili_jct" | "DedeUserID" | "DedeUserID__ckMd5" | "sid"
                    ) {
                        cookie_map.insert(key.to_string(), v.trim().to_string());
                    }
                }
            }
        }
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析扫码状态响应失败: {e}"))?;
    let data = json.get("data").unwrap_or(&Value::Null);
    let code = value_as_i64(data.get("code"));

    match code {
        86101 => Ok(BiliQrPollResult {
            status: "waiting".to_string(),
            message: "请使用哔哩哔哩 App 扫描二维码".to_string(),
            cookie: None,
            user: None,
        }),
        86090 => Ok(BiliQrPollResult {
            status: "scanned".to_string(),
            message: "已扫码，请在手机上点击确认登录".to_string(),
            cookie: None,
            user: None,
        }),
        86038 => Ok(BiliQrPollResult {
            status: "expired".to_string(),
            message: "二维码已过期，请点击刷新".to_string(),
            cookie: None,
            user: None,
        }),
        0 => {
            // 兜底：若 Set-Cookie 未全带上，再从 data.url 的查询参数提取
            let callback_url = value_as_str(data.get("url"));
            if let Some((_, qs)) = callback_url.split_once('?') {
                for pair in qs.split('&') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if matches!(
                            k,
                            "SESSDATA" | "bili_jct" | "DedeUserID" | "DedeUserID__ckMd5"
                        ) && !cookie_map.contains_key(k)
                        {
                            let decoded = urlencoding::decode(v)
                                .map(|c| c.into_owned())
                                .unwrap_or_else(|_| v.to_string());
                            cookie_map.insert(k.to_string(), decoded);
                        }
                    }
                }
            }
            let cookie_str = cookie_map
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            let user = fetch_login_user(client, &cookie_str).await;
            Ok(BiliQrPollResult {
                status: "confirmed".to_string(),
                message: "B站登录成功，已解锁 1080P60 原画".to_string(),
                cookie: if cookie_str.is_empty() {
                    None
                } else {
                    Some(cookie_str)
                },
                user: Some(user),
            })
        }
        _ => Ok(BiliQrPollResult {
            status: "waiting".to_string(),
            message: value_as_str(data.get("message")),
            cookie: None,
            user: None,
        }),
    }
}
