//! 斗鱼直播纯 Rust 解析器：
//! - 房间元数据解析（betard + 移动端/OpenAPI 短号与特殊房号兜底，彻底消除解码异常）；
//! - 原生纯 Rust MD5 签名拉流（getEncryption + getH5PlayV1，完整保留官方多线路与房间真实清晰度列表，支持可选斗鱼 Cookie 解锁高码率原画1080P60）；
//! - 按需拉取斗鱼全站/分区直播列表与官方分区目录（内置 TTL 缓存，观看期间零后台开销）；
//! - 纯 Rust 异步 WebSocket + STT 实时弹幕接收循环。

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use md5::{Digest, Md5};
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

use super::models::{
    CategoryGroup, CategoryItem, DiscoverPage, DiscoverRoom, QualityOption, RoomInfo,
    SearchRoomResult, StreamLineGroup,
};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DEFAULT_DOUYU_DID: &str = "10000000000000000000000000001501";

static CAT_CACHE: OnceLock<Mutex<Option<(Instant, Vec<CategoryGroup>)>>> = OnceLock::new();
static DISCOVER_CACHE: OnceLock<Mutex<HashMap<(String, u32), (Instant, DiscoverPage)>>> =
    OnceLock::new();

pub struct ResolvedDouyuStream {
    pub info: RoomInfo,
    pub chosen_url: String,
    pub chosen_quality: String,
    pub qualities: Vec<String>,
    pub stream_lines: Vec<StreamLineGroup>,
    pub warning: Option<String>,
}

trait EmptyStrExt {
    fn if_empty_else<F: FnOnce() -> String>(self, f: F) -> String;
}
impl EmptyStrExt for String {
    fn if_empty_else<F: FnOnce() -> String>(self, f: F) -> String {
        if self.is_empty() {
            f()
        } else {
            self
        }
    }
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

fn extract_did_from_cookie(user_cookie: &str) -> String {
    for part in user_cookie.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("dy_did") || key.eq_ignore_ascii_case("acf_did") {
                let val = v.trim();
                if !val.is_empty() {
                    return val.to_string();
                }
            }
        }
    }
    DEFAULT_DOUYU_DID.to_string()
}

pub fn normalize_room(raw_input: &str) -> (String, String) {
    let text = raw_input.trim();
    static RE_RID_QUERY: OnceLock<Regex> = OnceLock::new();
    static RE_URL: OnceLock<Regex> = OnceLock::new();

    let re_q = RE_RID_QUERY.get_or_init(|| Regex::new(r"(?i)[?&]rid=(\d+)").unwrap());
    let re_u = RE_URL
        .get_or_init(|| Regex::new(r"(?i)(?:www\.|m\.)?douyu\.com/(?:topic/)?([^/?#\s]+)").unwrap());

    let room = if let Some(cap) = re_q.captures(text) {
        cap[1].to_string()
    } else if let Some(cap) = re_u.captures(text) {
        cap[1].to_string()
    } else {
        text.trim_matches(|c| c == '/' || c == ' ').to_string()
    };
    let room = if room.is_empty() {
        "6979222".to_string()
    } else {
        room
    };
    let url = format!("https://www.douyu.com/{room}");
    (room, url)
}

async fn resolve_real_rid_from_page(client: &Client, room: &str) -> Option<String> {
    // 优先查轻量移动端页面，短号/别名会自动露出真实 room_id
    for page_url in [
        format!("https://m.douyu.com/{room}"),
        format!("https://www.douyu.com/{room}"),
    ] {
        if let Ok(resp) = client
            .get(&page_url)
            .header("Referer", "https://www.douyu.com/")
            .send()
            .await
        {
            if let Ok(html) = resp.text().await {
                static RE_RID: OnceLock<Regex> = OnceLock::new();
                let re = RE_RID.get_or_init(|| {
                    Regex::new(r#"(?:\$ROOM\.room_id\s*=|"room_id"\s*:|"rid"\s*:)\s*"?(\d{2,12})"?"#)
                        .unwrap()
                });
                if let Some(cap) = re.captures(&html) {
                    let found = cap[1].to_string();
                    if !found.is_empty() {
                        return Some(found);
                    }
                }
            }
        }
    }
    None
}

async fn try_fetch_betard(client: &Client, rid: &str) -> Option<RoomInfo> {
    let resp = client
        .get(format!("https://www.douyu.com/betard/{rid}"))
        .header("Referer", format!("https://www.douyu.com/{rid}"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    let trimmed = body.trim_start();
    if !trimmed.starts_with('{') {
        return None;
    }
    let json: Value = serde_json::from_str(trimmed).ok()?;
    let room = json.get("room")?;

    let real_rid = {
        let n = value_as_i64(room.get("room_id"));
        if n > 0 {
            n.to_string()
        } else {
            rid.to_string()
        }
    };
    let show_status = value_as_i64(room.get("show_status"));
    let is_live = show_status == 1;
    let title = value_as_str(room.get("room_name"))
        .if_empty_else(|| format!("斗鱼直播间 {real_rid}"));
    let streamer = value_as_str(room.get("nickname"))
        .if_empty_else(|| format!("斗鱼主播 {real_rid}"));
    let avatar = {
        let av = room.get("avatar");
        let u = value_as_str(av.and_then(|a| a.get("middle")))
            .if_empty_else(|| value_as_str(av.and_then(|a| a.get("big"))));
        fix_url(&u)
    };
    let cover = fix_url(&value_as_str(room.get("room_pic")));
    let category = value_as_str(room.get("cate_name"));
    let viewer_count = value_as_i64(
        room.get("room_biz_all")
            .and_then(|b| b.get("hot"))
            .or_else(|| room.get("online")),
    );

    Some(RoomInfo {
        platform: "douyu".to_string(),
        room_id: real_rid.clone(),
        url: format!("https://www.douyu.com/{real_rid}"),
        title,
        streamer,
        avatar,
        cover,
        category,
        is_live,
        viewer_count,
        presenter_uid: None,
        qualities: Vec::new(),
        stream_lines: Vec::new(),
    })
}

async fn try_fetch_open_room_api(client: &Client, rid: &str) -> Option<RoomInfo> {
    let resp = client
        .get(format!("https://open.douyucdn.cn/api/RoomApi/room/{rid}"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    if value_as_i64(json.get("error")) != 0 {
        return None;
    }
    let data = json.get("data")?;
    let real_rid = value_as_str(data.get("room_id")).if_empty_else(|| rid.to_string());
    let is_live = value_as_str(data.get("room_status")) == "1";
    let title = value_as_str(data.get("room_name"))
        .if_empty_else(|| format!("斗鱼直播间 {real_rid}"));
    let streamer = value_as_str(data.get("owner_name"))
        .if_empty_else(|| format!("斗鱼主播 {real_rid}"));
    let avatar = fix_url(&value_as_str(data.get("avatar")));
    let cover = fix_url(&value_as_str(data.get("room_thumb")));
    let category = value_as_str(data.get("cate_name"));
    let viewer_count = value_as_i64(data.get("hn").or_else(|| data.get("online")));

    Some(RoomInfo {
        platform: "douyu".to_string(),
        room_id: real_rid.clone(),
        url: format!("https://www.douyu.com/{real_rid}"),
        title,
        streamer,
        avatar,
        cover,
        category,
        is_live,
        viewer_count,
        presenter_uid: None,
        qualities: Vec::new(),
        stream_lines: Vec::new(),
    })
}

pub async fn fetch_room_info(
    client: &Client,
    raw_input: &str,
    user_cookie: &str,
    with_qualities: bool,
) -> Result<RoomInfo, String> {
    let (room_raw, _) = normalize_room(raw_input);

    // 1. 若输入为纯数字，先尝试 betard；若 betard 返回 HTML（短号/别名/特殊房间），再从页面反查真实房号并兜底 OpenAPI
    let mut info = if room_raw.chars().all(|c| c.is_ascii_digit()) {
        try_fetch_betard(client, &room_raw).await
    } else {
        None
    };

    if info.is_none() {
        if let Some(real_rid) = resolve_real_rid_from_page(client, &room_raw).await {
            if real_rid != room_raw || !room_raw.chars().all(|c| c.is_ascii_digit()) {
                info = try_fetch_betard(client, &real_rid).await;
            }
            if info.is_none() {
                info = try_fetch_open_room_api(client, &real_rid).await;
            }
        }
    }

    if info.is_none() {
        info = try_fetch_open_room_api(client, &room_raw).await;
    }

    let mut info = info.ok_or_else(|| format!("未找到斗鱼房间 {room_raw}，请检查房间号是否正确"))?;

    if with_qualities && info.is_live {
        if let Ok((play, cookie_expired)) =
            request_h5_play_with_fallback(client, &info.room_id, "", 0, user_cookie).await
        {
            let has_valid_cookie = !user_cookie.trim().is_empty() && !cookie_expired;
            let (lines, codes, _) = build_stream_lines(&play, has_valid_cookie, 0);
            info.stream_lines = lines;
            info.qualities = codes;
        }
    }

    Ok(info)
}

struct DouyuEncData {
    ts: i64,
    key: String,
    rand_str: String,
    enc_time: usize,
    enc_data: String,
    is_special: i64,
}

async fn get_encryption(
    client: &Client,
    did: &str,
    user_cookie: &str,
) -> Result<DouyuEncData, String> {
    let mut req = client
        .get("https://www.douyu.com/wgapi/livenc/liveweb/websec/getEncryption")
        .query(&[("did", did)])
        .header("Referer", "https://www.douyu.com/");
    if !user_cookie.trim().is_empty() {
        req = req.header("Cookie", user_cookie.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("获取斗鱼拉流签名参数失败: {e}"))?;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析斗鱼签名响应失败: {e}"))?;

    let err_code = value_as_i64(json.get("error"));
    if err_code != 0 {
        let msg = value_as_str(json.get("msg"));
        return Err(if msg.is_empty() {
            format!("斗鱼签名接口返回错误 (错误码 {err_code})")
        } else {
            format!("斗鱼签名接口返回错误 ({err_code}): {msg}")
        });
    }
    let data = json
        .get("data")
        .ok_or_else(|| "斗鱼签名接口数据为空".to_string())?;

    Ok(DouyuEncData {
        ts,
        key: value_as_str(data.get("key")),
        rand_str: value_as_str(data.get("rand_str")),
        // 放宽上限兼容登录态更高 enc_time
        enc_time: value_as_i64(data.get("enc_time")).clamp(0, 4096) as usize,
        enc_data: value_as_str(data.get("enc_data")),
        is_special: value_as_i64(data.get("is_special")),
    })
}

fn compute_auth(rid: &str, enc: &DouyuEncData) -> String {
    let mut f = enc.rand_str.clone();
    for _ in 0..enc.enc_time {
        f = md5_hex(&format!("{f}{}", enc.key));
    }
    let suffix = if enc.is_special == 1 {
        String::new()
    } else {
        format!("{rid}{}", enc.ts)
    };
    md5_hex(&format!("{f}{}{suffix}", enc.key))
}

async fn request_h5_play(
    client: &Client,
    rid: &str,
    cdn: &str,
    rate: i64,
    user_cookie: &str,
) -> Result<Value, String> {
    let did = extract_did_from_cookie(user_cookie);
    let enc = get_encryption(client, &did, user_cookie).await?;
    let auth = compute_auth(rid, &enc);

    let tt_str = enc.ts.to_string();
    let rate_str = rate.to_string();
    let form = [
        ("enc_data", enc.enc_data.as_str()),
        ("tt", tt_str.as_str()),
        ("did", did.as_str()),
        ("auth", auth.as_str()),
        ("cdn", cdn),
        ("rate", rate_str.as_str()),
        ("hevc", "0"),
        ("fa", "0"),
        ("iar", "0"),
        ("ive", "0"),
    ];

    let mut req = client
        .post(format!("https://www.douyu.com/lapi/live/getH5PlayV1/{rid}"))
        .header("Referer", format!("https://www.douyu.com/{rid}"))
        .header("Origin", "https://www.douyu.com")
        .form(&form);
    if !user_cookie.trim().is_empty() {
        req = req.header("Cookie", user_cookie.trim());
    } else {
        req = req.header("Cookie", format!("dy_did={did}; acf_did={did}"));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求斗鱼直播流地址失败: {e}"))?;

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析斗鱼直播流响应失败: {e}"))?;

    let err_code = value_as_i64(json.get("error"));
    if err_code != 0 {
        let msg = value_as_str(json.get("msg"));
        return Err(if msg.is_empty() {
            format!("斗鱼拉流失败 (错误码 {err_code})，该房间可能未开播或已下播")
        } else {
            format!("斗鱼拉流失败: {msg}")
        });
    }

    let data = json
        .get("data")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| "斗鱼直播间当前未开播或无可用清晰度".to_string())?;
    Ok(data)
}

/// 带过期 Cookie 自动兜底的斗鱼拉流请求：
/// 当用户填写的斗鱼 Cookie 过期（例如 `getEncryption` 返回 error=902「登录信息已过期，请重新登录」）时，
/// 自动使用免登录访客签名重试一次，确保立即正常起播并告知用户更新 Cookie。
async fn request_h5_play_with_fallback(
    client: &Client,
    rid: &str,
    cdn: &str,
    rate: i64,
    user_cookie: &str,
) -> Result<(Value, bool), String> {
    match request_h5_play(client, rid, cdn, rate, user_cookie).await {
        Ok(data) => Ok((data, false)),
        Err(err) if !user_cookie.trim().is_empty() => {
            match request_h5_play(client, rid, cdn, rate, "").await {
                Ok(guest_data) => Ok((guest_data, true)),
                Err(_) => Err(err),
            }
        }
        Err(err) => Err(err),
    }
}

/// 严格按当前直播间实际返回的 cdnsWithName 与 multirates 构建官方线路和画质选项，
/// 并如实标记实际命中的 rate（避免服务端因未登录回落到蓝光4M 时界面却虚标原画1080P60）。
fn build_stream_lines(
    play_data: &Value,
    has_user_cookie: bool,
    req_rate: i64,
) -> (Vec<StreamLineGroup>, Vec<String>, String) {
    let actual_cdn = value_as_str(play_data.get("rtmp_cdn"));
    let actual_rate = value_as_i64(play_data.get("rate"));

    let mut cdns: Vec<(String, String, i64)> = Vec::new();
    let mut seen_cdn = HashSet::new();

    if let Some(arr) = play_data.get("cdnsWithName").and_then(|v| v.as_array()) {
        for item in arr {
            let cdn_code = value_as_str(item.get("cdn"));
            let name = value_as_str(item.get("name"));
            let weight = value_as_i64(item.get("re-weight"));
            if !cdn_code.is_empty() && seen_cdn.insert(cdn_code.clone()) {
                cdns.push((
                    cdn_code,
                    if name.is_empty() {
                        format!("线路 {}", cdns.len() + 1)
                    } else {
                        name
                    },
                    weight,
                ));
            }
        }
    }
    cdns.sort_by(|a, b| b.2.cmp(&a.2));

    if cdns.is_empty() {
        let fallback_cdn = if actual_cdn.is_empty() {
            "default".to_string()
        } else {
            actual_cdn.clone()
        };
        cdns.push((fallback_cdn, "主线路".to_string(), 0));
    }

    let mut rates: Vec<(i64, String, i64)> = Vec::new();
    let mut seen_rate = HashSet::new();
    if let Some(arr) = play_data.get("multirates").and_then(|v| v.as_array()) {
        for item in arr {
            let r = value_as_i64(item.get("rate"));
            let name = value_as_str(item.get("name"));
            let bit = value_as_i64(item.get("bit"));
            if !name.is_empty() && seen_rate.insert(r) {
                rates.push((r, name, bit));
            }
        }
    }
    if rates.is_empty() {
        rates.push((actual_rate, "原画".to_string(), 0));
    }

    // 若请求最高原画 (rate=0) 但未登录（或 Cookie 失效）被斗鱼限流回退到了蓝光4M (actual_rate != 0)，标注需Cookie鉴权
    let rate0_downgraded = actual_rate != 0
        && rates.iter().any(|(r, _, _)| *r == 0)
        && (!has_user_cookie || req_rate == 0);

    let mut lines = Vec::new();
    let mut all_codes = Vec::new();

    for (cdn_code, line_name, _) in &cdns {
        let mut qualities = Vec::new();
        for (rate_val, rate_name, _) in &rates {
            let code = format!("cdn:{cdn_code}:rate:{rate_val}");
            let requires_auth = *rate_val == 0 && rate0_downgraded;
            let label = if requires_auth {
                format!("{rate_name} · 需Cookie")
            } else {
                rate_name.clone()
            };
            qualities.push(QualityOption {
                code: code.clone(),
                label,
                tier: format!("rate:{rate_val}"),
                requires_auth,
            });
            all_codes.push(code);
        }

        lines.push(StreamLineGroup {
            id: cdn_code.clone(),
            name: line_name.clone(),
            qualities,
        });
    }

    // 精确定位当前真正正在播放的线路 + 画质 code
    let resolved_cdn = if cdns.iter().any(|(c, _, _)| c == &actual_cdn) {
        actual_cdn
    } else {
        cdns[0].0.clone()
    };
    let resolved_rate = if rates.iter().any(|(r, _, _)| *r == actual_rate) {
        actual_rate
    } else {
        rates[0].0
    };
    let active_code = format!("cdn:{resolved_cdn}:rate:{resolved_rate}");

    (lines, all_codes, active_code)
}

fn parse_quality_selector(quality: &str) -> (String, i64) {
    let q = quality.trim();
    if let Some(rest) = q.strip_prefix("cdn:") {
        if let Some((cdn, rate_str)) = rest.split_once(":rate:") {
            let rate = rate_str.parse::<i64>().unwrap_or(0);
            let cdn_clean = if cdn == "default" { "" } else { cdn };
            return (cdn_clean.to_string(), rate);
        }
    }
    (String::new(), 0)
}

pub async fn resolve_stream(
    client: &Client,
    raw_input: &str,
    quality: &str,
    user_cookie: &str,
) -> Result<ResolvedDouyuStream, String> {
    let mut info = fetch_room_info(client, raw_input, user_cookie, false).await?;
    if !info.is_live {
        return Err(format!("斗鱼房间 {} ({}) 当前未开播", info.room_id, info.streamer));
    }

    let (req_cdn, req_rate) = parse_quality_selector(quality);
    let (play_data, cookie_expired) =
        match request_h5_play_with_fallback(client, &info.room_id, &req_cdn, req_rate, user_cookie)
            .await
        {
            Ok(d) => d,
            Err(_) if !req_cdn.is_empty() || req_rate != 0 => {
                request_h5_play_with_fallback(client, &info.room_id, "", 0, user_cookie).await?
            }
            Err(e) => return Err(e),
        };

    let rtmp_url = value_as_str(play_data.get("rtmp_url"));
    let rtmp_live = value_as_str(play_data.get("rtmp_live"));
    if rtmp_url.is_empty() || rtmp_live.is_empty() {
        return Err("未获取到有效的斗鱼 FLV 直播流地址".to_string());
    }
    let chosen_url = format!(
        "{}/{}",
        rtmp_url.trim_end_matches('/'),
        rtmp_live.trim_start_matches('/')
    );

    let has_valid_cookie = !user_cookie.trim().is_empty() && !cookie_expired;
    let (stream_lines, qualities, chosen_quality) =
        build_stream_lines(&play_data, has_valid_cookie, req_rate);

    info.stream_lines = stream_lines.clone();
    info.qualities = qualities.clone();

    let warning = if cookie_expired {
        Some(
            "斗鱼 Cookie 已过期，已自动切换为免登录播放；如需 1080P60 原画，请点击带锁画质或前往「偏好设置 → 账号与高画质」更新 Cookie"
                .to_string(),
        )
    } else {
        None
    };

    Ok(ResolvedDouyuStream {
        info,
        chosen_url,
        chosen_quality,
        qualities,
        stream_lines,
        warning,
    })
}

// ---------- 斗鱼分区目录与按需直播列表 ----------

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
        id: "0".to_string(),
        name: "全部热门".to_string(),
        group: "热门精选".to_string(),
    }];

    if let Ok(resp) = client
        .get("https://m.douyu.com/api/cate/list")
        .header("Referer", "https://www.douyu.com/")
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            let data = json.get("data").unwrap_or(&Value::Null);
            let cate1 = data
                .get("cate1Info")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let cate2 = data
                .get("cate2Info")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            let preferred_names = [
                "英雄联盟",
                "CS2",
                "CS:GO",
                "王者荣耀",
                "无畏契约",
                "DOTA2",
                "绝地求生",
                "和平精英",
                "炉石传说",
                "穿越火线",
                "永劫无间",
                "一起看",
                "主机游戏",
                "户外",
                "颜值",
                "二次元",
            ];
            let mut picked_hot = HashSet::new();
            for target in preferred_names {
                if let Some(c2) = cate2.iter().find(|c| value_as_str(c.get("cate2Name")) == target)
                {
                    let id = value_as_i64(c2.get("cate2Id"));
                    if id > 0 && picked_hot.insert(id) {
                        hot_items.push(CategoryItem {
                            id: id.to_string(),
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

            for c1 in cate1.iter().take(8) {
                let c1_id = value_as_i64(c1.get("cate1Id"));
                let c1_name = value_as_str(c1.get("cate1Name"));
                if c1_id <= 0 || c1_name.is_empty() {
                    continue;
                }
                let mut items = Vec::new();
                for c2 in &cate2 {
                    if value_as_i64(c2.get("cate1Id")) == c1_id {
                        let id = value_as_i64(c2.get("cate2Id"));
                        let name = value_as_str(c2.get("cate2Name"));
                        if id > 0 && !name.is_empty() {
                            items.push(CategoryItem {
                                id: id.to_string(),
                                name,
                                group: c1_name.clone(),
                            });
                            if items.len() >= 28 {
                                break;
                            }
                        }
                    }
                }
                if !items.is_empty() {
                    groups.push(CategoryGroup {
                        id: format!("c1_{c1_id}"),
                        name: c1_name,
                        items,
                    });
                }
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
    let cat_key = if category_id.trim().is_empty() {
        "0".to_string()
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

    let url = if cat_key == "0" {
        format!("https://www.douyu.com/japi/weblist/apinc/allpage/6/{page}")
    } else {
        format!("https://www.douyu.com/gapi/rkc/directory/mixList/2_{cat_key}/{page}")
    };

    let resp = client
        .get(&url)
        .header("Referer", "https://www.douyu.com/directory/all")
        .send()
        .await
        .map_err(|e| format!("拉取斗鱼直播列表失败: {e}"))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析斗鱼直播列表失败: {e}"))?;

    let data = json.get("data").unwrap_or(&Value::Null);
    let total_pages = value_as_i64(data.get("pgcnt")).max(1) as u32;
    let rl = data
        .get("rl")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut rooms = Vec::with_capacity(rl.len());
    for item in rl {
        if let Some(t) = item.get("type").and_then(|v| v.as_i64()) {
            if t != 1 {
                continue;
            }
        }
        let rid = value_as_i64(item.get("rid"));
        if rid <= 0 {
            continue;
        }
        let room_id = rid.to_string();
        if !seen.insert(room_id.clone()) {
            continue;
        }
        let title = value_as_str(item.get("rn")).if_empty_else(|| format!("斗鱼直播间 {room_id}"));
        let streamer = value_as_str(item.get("nn"));
        let av_raw = value_as_str(item.get("av"));
        let avatar = if av_raw.starts_with("http") || av_raw.starts_with("//") {
            fix_url(&av_raw)
        } else if !av_raw.is_empty() {
            format!("https://apic.douyucdn.cn/upload/{av_raw}_middle.jpg")
        } else {
            String::new()
        };
        let cover = fix_url(
            &value_as_str(item.get("rs16"))
                .if_empty_else(|| value_as_str(item.get("rs1"))),
        );
        let category = value_as_str(item.get("c2name"));
        let cid = value_as_str(item.get("cid2")).if_empty_else(|| cat_key.clone());
        let viewer_count = value_as_i64(item.get("ol"));
        let tag = value_as_str(item.get("od"));

        rooms.push(DiscoverRoom {
            platform: "douyu".to_string(),
            room_id,
            title,
            streamer,
            avatar,
            cover,
            category,
            category_id: cid,
            viewer_count,
            tag,
            bluray_rate: String::new(),
        });
    }

    let result = DiscoverPage {
        platform: "douyu".to_string(),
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

fn parse_douyu_hot(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if let Some(num) = trimmed.strip_suffix('万') {
                (num.trim().parse::<f64>().unwrap_or(0.0) * 10_000.0).round() as i64
            } else if let Some(num) = trimmed.strip_suffix('亿') {
                (num.trim().parse::<f64>().unwrap_or(0.0) * 100_000_000.0).round() as i64
            } else {
                trimmed.parse::<i64>().unwrap_or(0)
            }
        }
        _ => 0,
    }
}

/// 按主播名/关键词搜索斗鱼直播间（并发合并在播房间 searchShow 与主播账号 searchUser）
pub async fn search_rooms(client: &Client, keyword: &str) -> Result<Vec<SearchRoomResult>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(Vec::new());
    }
    let enc = urlencoding::encode(kw);
    let url_show = format!("https://www.douyu.com/japi/search/api/searchShow?kw={enc}&page=1&pageSize=20");
    let url_user = format!(
        "https://www.douyu.com/japi/search/api/searchUser?kw={enc}&page=1&pageSize=12&filterType=0"
    );

    let (res_show, res_user) = tokio::join!(
        client
            .get(&url_show)
            .header("Referer", "https://www.douyu.com/")
            .send(),
        client
            .get(&url_user)
            .header("Referer", "https://www.douyu.com/")
            .send(),
    );

    let mut by_id: HashMap<String, SearchRoomResult> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    if let Ok(resp) = res_show {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(arr) = json.pointer("/data/relateShow").and_then(|v| v.as_array()) {
                for item in arr {
                    let rid = value_as_str(item.get("rid"));
                    if rid.is_empty() || rid == "0" {
                        continue;
                    }
                    let streamer = value_as_str(item.get("nickName"));
                    let title = value_as_str(item.get("roomName"));
                    let avatar = fix_url(&value_as_str(item.get("avatar")));
                    let cover = fix_url(&value_as_str(item.get("roomSrc")));
                    let category = value_as_str(item.get("cateName"));
                    let is_live = value_as_i64(item.get("isLive")) == 1;
                    let viewers = parse_douyu_hot(item.get("hot"));
                    if !by_id.contains_key(&rid) {
                        order.push(rid.clone());
                    }
                    by_id.insert(
                        rid.clone(),
                        SearchRoomResult {
                            platform: "douyu".to_string(),
                            room_id: rid,
                            streamer: if streamer.is_empty() { "斗鱼主播".to_string() } else { streamer },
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
            if let Some(arr) = json.pointer("/data/relateUser").and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(anchor) = item.get("anchorInfo") else {
                        continue;
                    };
                    let rid = value_as_str(anchor.get("rid"));
                    if rid.is_empty() || rid == "0" {
                        continue;
                    }
                    let streamer = value_as_str(anchor.get("nickName"));
                    let title = value_as_str(anchor.get("roomName"))
                        .if_empty_else(|| value_as_str(anchor.get("description")));
                    let avatar = fix_url(&value_as_str(anchor.get("avatar")));
                    let category = value_as_str(anchor.get("cateName"));
                    let is_live = value_as_i64(anchor.get("isLive")) == 1;
                    let viewers = parse_douyu_hot(anchor.get("hot"));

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
                                platform: "douyu".to_string(),
                                room_id: rid,
                                streamer: if streamer.is_empty() { "斗鱼主播".to_string() } else { streamer },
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

// ---------- 纯 Rust 斗鱼 WebSocket + STT 实时弹幕循环 ----------

fn encode_douyu_packet(body: &str) -> Vec<u8> {
    let payload_len = body.len() + 1;
    let total_len = (4 + 2 + 1 + 1 + payload_len) as u32;
    let mut buf = Vec::with_capacity(4 + total_len as usize);
    buf.extend_from_slice(&total_len.to_le_bytes());
    buf.extend_from_slice(&total_len.to_le_bytes());
    buf.extend_from_slice(&689u16.to_le_bytes());
    buf.push(0u8);
    buf.push(0u8);
    buf.extend_from_slice(body.as_bytes());
    buf.push(0u8);
    buf
}

fn unescape_stt(raw: &str) -> String {
    raw.replace("@S", "/").replace("@A", "@")
}

fn parse_stt_map(s: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in s.split('/') {
        if let Some((k, v)) = part.split_once("@=") {
            if !k.is_empty() {
                map.insert(k.to_string(), unescape_stt(v));
            }
        }
    }
    map
}

fn douyu_color(col: &str) -> (String, String) {
    let rgb = match col {
        "1" => 0xFF2D2D,
        "2" => 0x1E87F0,
        "3" => 0x7AC84B,
        "4" => 0xFF7F00,
        "5" => 0x9B39F4,
        "6" => 0xFF69B4,
        _ => 0xFFFFFF,
    };
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (
        format!("{:02X}{:02X}{:02X}", b, g, r),
        format!("#{:02X}{:02X}{:02X}", r, g, b),
    )
}

fn decode_douyu_frames(data: &[u8]) -> Vec<(String, String, String, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 12 <= data.len() {
        let len = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        if len < 8 || pos + 4 + len > data.len() {
            break;
        }
        let body_start = pos + 12;
        let body_end = pos + 4 + len;
        let slice = &data[body_start..body_end];
        let text = String::from_utf8_lossy(slice).trim_end_matches('\0').to_string();
        if text.contains("type@=chatmsg/") {
            let fields = parse_stt_map(&text);
            if fields.get("type").map(|s| s.as_str()) == Some("chatmsg") {
                if let Some(txt) = fields.get("txt") {
                    let clean = txt.trim().to_string();
                    if !clean.is_empty() {
                        let nick = fields.get("nn").cloned().unwrap_or_default();
                        let col = fields.get("col").map(|s| s.as_str()).unwrap_or("0");
                        let (bgr, rgb) = douyu_color(col);
                        out.push((nick, clean, bgr, rgb));
                    }
                }
            }
        }
        pos = body_end;
    }
    out
}

pub async fn run_danmaku_loop<F, S>(
    room_id: String,
    mut stop_rx: watch::Receiver<bool>,
    on_danmaku: F,
    on_status: S,
) where
    F: Fn(String, String, String, String) + Send + Sync + 'static,
    S: Fn(String) + Send + Sync + 'static,
{
    let endpoints = [
        "wss://danmuproxy.douyu.com:8506/",
        "wss://danmuproxy.douyu.com:8505/",
        "wss://danmuproxy.douyu.com:8504/",
        "wss://danmuproxy.douyu.com:8503/",
        "wss://danmuproxy.douyu.com:8502/",
    ];
    let login_pkt = encode_douyu_packet(&format!("type@=loginreq/roomid@={room_id}/"));
    let join_pkt = encode_douyu_packet(&format!("type@=joingroup/rid@={room_id}/gid@=-9999/"));
    let hb_pkt = encode_douyu_packet("type@=mrkl/");

    let mut attempt = 0usize;
    while !*stop_rx.borrow() {
        let ep = endpoints[attempt % endpoints.len()];
        attempt = attempt.wrapping_add(1);

        let req = match ep.into_client_request() {
            Ok(mut r) => {
                r.headers_mut()
                    .insert("Origin", HeaderValue::from_static("https://www.douyu.com"));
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
            on_status(format!("斗鱼弹幕已连接 (房间 {room_id})"));
            if ws.send(Message::Binary(login_pkt.clone())).await.is_ok()
                && ws.send(Message::Binary(join_pkt.clone())).await.is_ok()
            {
                let mut hb_interval = tokio::time::interval(Duration::from_secs(45));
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
                                    for (nick, text, bgr, rgb) in decode_douyu_frames(&data) {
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
