//! 流帧直播 · Velo Live PC 端应用内自动更新器：
//! - 双源并发检查更新：GitHub Releases API（实时）+ jsDelivr / gh-proxy `version.json`（国内零限流秒开）；
//! - 国内下载自动并发测速优选镜像池（海外/香港自动直连 GitHub），并校验 PE 魔数 (`MZ`) 严防错页污染；
//! - 支持实时下载进度、速率显示、断点取消、失败自动切换备用节点以及一键拉起 NSIS 安装向导无缝升级。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const CURRENT_PC_VERSION: &str = env!("CARGO_PKG_VERSION");

const GITHUB_LATEST_API: &str =
    "https://api.github.com/repos/Nuanyouyou/Velo-Live/releases/latest";
const JSDELIVR_VERSION_JSON: &str =
    "https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@main/version.json";
const GHPROXY_VERSION_JSON: &str =
    "https://gh-proxy.org/https://raw.githubusercontent.com/Nuanyouyou/Velo-Live/main/version.json";
const DEFAULT_RELEASE_PAGE: &str = "https://github.com/Nuanyouyou/Velo-Live/releases";

/// 国内 + 香港 GitHub Release 加速节点池（下载前并发测速并校验魔数择优，同时包含 GitHub 官方直连）
const UPDATE_MIRROR_NODES: &[(&str, &str)] = &[
    ("国内主加速节点", "https://gh-proxy.org/"),
    ("EdgeOne 加速节点", "https://edgeone.gh-proxy.org/"),
    ("CDN 加速节点", "https://cdn.gh-proxy.org/"),
    ("香港加速节点", "https://hk.gh-proxy.org/"),
    ("备用加速 A", "https://gh-proxy.com/"),
    ("备用加速 B", "https://ghproxy.net/"),
    ("GitHub 官方直连", ""),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub tag: String,
    pub published_at: String,
    pub release_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub notes: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateDownloadProgress {
    /// "idle" | "probing" | "downloading" | "ready" | "installing" | "error" | "cancelled"
    pub stage: String,
    pub version: String,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_mbps: f64,
    pub node_name: String,
    pub file_path: String,
    pub message: String,
    pub error: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartUpdateDownloadRequest {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default = "default_true")]
    pub use_mirror: bool,
}

fn default_true() -> bool {
    true
}

pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn extract_pc_version_from_name(name: &str) -> Option<String> {
    let re = Regex::new(r"(?i)Velo-Live-(\d+\.\d+\.\d+)-win-x64").ok()?;
    re.captures(name)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn clean_published_date(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 10 {
        s[..10].to_string()
    } else {
        s.to_string()
    }
}

fn parse_github_release(val: &Value, current_version: &str) -> Option<UpdateInfo> {
    let tag = val.get("tag_name").and_then(|v| v.as_str())?.trim().to_string();
    let html_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_PAGE.to_string());
    let body = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let published_at = clean_published_date(
        val.get("published_at")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );

    let assets = val.get("assets").and_then(|v| v.as_array())?;
    let chosen = assets
        .iter()
        .find(|a| {
            let n = a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            n.ends_with("-setup.exe") && n.contains("win-x64")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
                n.ends_with(".exe")
            })
        })?;

    let asset_name = chosen.get("name").and_then(|v| v.as_str())?.trim().to_string();
    let download_url = chosen
        .get("browser_download_url")
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    let size_bytes = chosen.get("size").and_then(|v| v.as_u64()).unwrap_or(0);

    let latest_version = extract_pc_version_from_name(&asset_name)
        .unwrap_or_else(|| tag.trim_start_matches(['v', 'V']).to_string());

    Some(UpdateInfo {
        current_version: current_version.to_string(),
        has_update: is_newer_version(&latest_version, current_version),
        latest_version,
        tag,
        published_at,
        release_url: html_url,
        asset_name,
        download_url,
        size_bytes,
        notes: body,
        source: "github_api".to_string(),
    })
}

fn parse_version_json(val: &Value, current_version: &str, source: &str) -> Option<UpdateInfo> {
    let pc = val.get("pc")?;
    let latest_version = pc
        .get("version")
        .and_then(|v| v.as_str())?
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let download_url = pc
        .get("setup_url")
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    if latest_version.is_empty() || download_url.is_empty() {
        return None;
    }
    let asset_name = pc
        .get("setup_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Velo-Live-{latest_version}-win-x64-setup.exe"));
    let tag = pc
        .get("tag")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("v{latest_version}"));
    let release_url = pc
        .get("release_url")
        .and_then(|v| v.as_str())
        .or_else(|| val.get("release_page").and_then(|v| v.as_str()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_PAGE.to_string());
    let published_at = clean_published_date(
        pc.get("published_at")
            .and_then(|v| v.as_str())
            .or_else(|| val.get("updated_at").and_then(|v| v.as_str()))
            .unwrap_or(""),
    );
    let notes = pc
        .get("notes")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let size_bytes = pc.get("size_bytes").and_then(|v| v.as_u64()).unwrap_or(0);

    Some(UpdateInfo {
        current_version: current_version.to_string(),
        has_update: is_newer_version(&latest_version, current_version),
        latest_version,
        tag,
        published_at,
        release_url,
        asset_name,
        download_url,
        size_bytes,
        notes,
        source: source.to_string(),
    })
}

async fn fetch_json_with_timeout(http: &Client, url: &str, timeout_secs: u64) -> Option<Value> {
    let resp = http
        .get(url)
        .header("Accept", "application/vnd.github+json, application/json")
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(timeout_secs))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

/// 并发检查 GitHub Releases API 与国内 CDN `version.json`，择取更高版本号返回，彻底规避国内直连 API 限流与超时。
pub async fn check_latest_pc_update(http: &Client, current_version: &str) -> Result<UpdateInfo, String> {
    let (gh_val, cdn_val) = tokio::join!(
        fetch_json_with_timeout(http, GITHUB_LATEST_API, 7),
        fetch_json_with_timeout(http, JSDELIVR_VERSION_JSON, 6),
    );

    let gh_info = gh_val
        .as_ref()
        .and_then(|v| parse_github_release(v, current_version));
    let mut cdn_info = cdn_val
        .as_ref()
        .and_then(|v| parse_version_json(v, current_version, "jsdelivr_cdn"));

    if gh_info.is_none() && cdn_info.is_none() {
        if let Some(proxy_val) = fetch_json_with_timeout(http, GHPROXY_VERSION_JSON, 7).await {
            cdn_info = parse_version_json(&proxy_val, current_version, "gh_proxy");
        }
    }

    match (gh_info, cdn_info) {
        (Some(g), Some(c)) => {
            if parse_semver(&c.latest_version) > parse_semver(&g.latest_version) {
                Ok(c)
            } else {
                Ok(g)
            }
        }
        (Some(g), None) => Ok(g),
        (None, Some(c)) => Ok(c),
        (None, None) => Err("无法连接更新服务器，请检查网络或在设置中调整网络代理后重试".to_string()),
    }
}

fn check_magic_bytes(asset_name: &str, bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let low = asset_name.to_lowercase();
    if low.ends_with(".exe") {
        bytes[0] == b'M' && bytes[1] == b'Z'
    } else if low.ends_with(".zip") {
        bytes[0] == b'P' && bytes[1] == b'K'
    } else {
        true
    }
}

fn build_mirror_url(prefix: &str, raw_url: &str) -> String {
    if prefix.is_empty() {
        raw_url.to_string()
    } else {
        format!("{prefix}{raw_url}")
    }
}

/// 并发测速镜像池 + GitHub 官方直连（仅下载前 64KB 并校验 PE 魔数），按真实吞吐速度由快到慢排序。
pub async fn probe_best_update_nodes(
    http: &Client,
    raw_url: &str,
    asset_name: &str,
    use_mirror: bool,
) -> Vec<(String, String, f64)> {
    let candidates: Vec<(&str, &str)> = if use_mirror {
        UPDATE_MIRROR_NODES.to_vec()
    } else {
        vec![("GitHub 官方直连", "")]
    };

    let mut handles = Vec::new();
    for (node_name, prefix) in candidates {
        let cli = http.clone();
        let url = build_mirror_url(prefix, raw_url);
        let name_owned = node_name.to_string();
        let asset_owned = asset_name.to_string();
        handles.push(tokio::spawn(async move {
            let start = Instant::now();
            let resp = match cli
                .get(&url)
                .header("Range", "bytes=0-65535")
                .timeout(Duration::from_secs(6))
                .send()
                .await
            {
                Ok(r) => r,
                Err(_) => return None,
            };
            let status = resp.status().as_u16();
            if status != 200 && status != 206 {
                return None;
            }
            let mut stream = resp.bytes_stream();
            let mut sample = Vec::with_capacity(65536);
            while let Some(chunk_res) = stream.next().await {
                let Ok(chunk) = chunk_res else {
                    break;
                };
                sample.extend_from_slice(&chunk);
                if sample.len() >= 65536 {
                    break;
                }
            }
            if sample.len() < 4096 || !check_magic_bytes(&asset_owned, &sample) {
                return None;
            }
            let elapsed = start.elapsed().as_secs_f64().max(0.05);
            let mbps = (sample.len() as f64) / elapsed / (1024.0 * 1024.0);
            Some((name_owned, url, mbps))
        }));
    }

    let mut ok_nodes = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.await {
            ok_nodes.push(item);
        }
    }
    ok_nodes.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    ok_nodes
}

pub fn updates_dir() -> PathBuf {
    std::env::temp_dir().join("VeloLiveUpdates")
}

pub struct UpdateManager {
    progress: Arc<Mutex<UpdateDownloadProgress>>,
    cancel_flag: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

impl UpdateManager {
    pub fn new() -> Self {
        Self {
            progress: Arc::new(Mutex::new(UpdateDownloadProgress {
                stage: "idle".to_string(),
                ..Default::default()
            })),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn get_progress(&self) -> UpdateDownloadProgress {
        self.progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.progress.lock() {
            if matches!(g.stage.as_str(), "probing" | "downloading") {
                g.stage = "cancelled".to_string();
                g.message = "已取消更新下载".to_string();
            }
        }
    }

    pub fn start_download(
        &self,
        http: Client,
        req: StartUpdateDownloadRequest,
    ) -> Result<UpdateDownloadProgress, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("当前已有更新包正在下载中".to_string());
        }
        self.cancel_flag.store(false, Ordering::SeqCst);

        let safe_name = Path::new(&req.asset_name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Velo-Live-setup.exe")
            .to_string();

        {
            if let Ok(mut g) = self.progress.lock() {
                *g = UpdateDownloadProgress {
                    stage: "probing".to_string(),
                    version: req.version.clone(),
                    percent: 0.0,
                    downloaded_bytes: 0,
                    total_bytes: req.size_bytes,
                    speed_mbps: 0.0,
                    node_name: String::new(),
                    file_path: String::new(),
                    message: if req.use_mirror {
                        "正在并发测速优选国内加速节点...".to_string()
                    } else {
                        "正在连接 GitHub 官方源...".to_string()
                    },
                    error: String::new(),
                };
            }
        }

        let prog_arc = Arc::clone(&self.progress);
        let cancel_arc = Arc::clone(&self.cancel_flag);
        let running_arc = Arc::clone(&self.running);

        tokio::spawn(async move {
            let res = run_download_job(
                &http,
                &req,
                &safe_name,
                &prog_arc,
                &cancel_arc,
            )
            .await;

            if let Err(err_msg) = res {
                if !cancel_arc.load(Ordering::SeqCst) {
                    if let Ok(mut g) = prog_arc.lock() {
                        g.stage = "error".to_string();
                        g.error = err_msg.clone();
                        g.message = err_msg;
                    }
                }
            }
            running_arc.store(false, Ordering::SeqCst);
        });

        Ok(self.get_progress())
    }

    pub fn launch_installer(&self, file_path: &str) -> Result<(), String> {
        let path = PathBuf::from(file_path.trim());
        if !path.is_file() {
            return Err("未找到已下载的安装包文件，请重新下载".to_string());
        }
        let expected_dir = updates_dir();
        if let (Ok(canon_file), Ok(canon_dir)) = (fs::canonicalize(&path), fs::canonicalize(&expected_dir)) {
            if !canon_file.starts_with(&canon_dir) {
                return Err("非法安装包路径".to_string());
            }
        }

        let mut hdr = [0u8; 4];
        let mut f = File::open(&path).map_err(|e| format!("读取安装包失败: {e}"))?;
        let n = f.read(&mut hdr).map_err(|e| format!("校验安装包头失败: {e}"))?;
        if n < 2 || hdr[0] != b'M' || hdr[1] != b'Z' {
            return Err("安装包文件不完整或已损坏，请重新下载或前往 GitHub 下载".to_string());
        }

        if let Ok(mut g) = self.progress.lock() {
            g.stage = "installing".to_string();
            g.message = "正在启动安装向导...".to_string();
        }

        #[cfg(windows)]
        {
            // 使用 cmd /C start "" 走 Windows ShellExecute，兼容 NSIS 安装包 UAC 提权弹窗
            let path_str = path.to_string_lossy().to_string();
            let mut cmd = Command::new("cmd");
            cmd.args(["/C", "start", "", &path_str])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW);
            cmd.spawn()
                .map_err(|e| format!("拉起安装向导失败: {e}"))?;
        }

        #[cfg(not(windows))]
        {
            Command::new(&path)
                .spawn()
                .map_err(|e| format!("启动安装程序失败: {e}"))?;
        }

        Ok(())
    }
}

async fn run_download_job(
    http: &Client,
    req: &StartUpdateDownloadRequest,
    safe_name: &str,
    prog_arc: &Arc<Mutex<UpdateDownloadProgress>>,
    cancel_arc: &Arc<AtomicBool>,
) -> Result<(), String> {
    let dir = updates_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建临时更新目录失败: {e}"))?;
    let final_path = dir.join(safe_name);
    let part_path = dir.join(format!("{safe_name}.part"));

    // 若本地已完整下载过同一版本安装包且通过魔数校验，直接秒就绪
    if final_path.is_file() {
        if let Ok(meta) = fs::metadata(&final_path) {
            let size_ok = if req.size_bytes > 0 {
                meta.len() == req.size_bytes
            } else {
                meta.len() > 1_000_000
            };
            if size_ok {
                let mut hdr = [0u8; 4];
                if let Ok(mut f) = File::open(&final_path) {
                    if f.read(&mut hdr).unwrap_or(0) >= 2 && check_magic_bytes(safe_name, &hdr) {
                        if let Ok(mut g) = prog_arc.lock() {
                            g.stage = "ready".to_string();
                            g.percent = 100.0;
                            g.downloaded_bytes = meta.len();
                            g.total_bytes = meta.len();
                            g.node_name = "本地已校验缓存".to_string();
                            g.file_path = final_path.to_string_lossy().to_string();
                            g.message = "更新包已准备就绪，点击「立即安装更新」即可升级".to_string();
                        }
                        return Ok(());
                    }
                }
            }
        }
    }

    let mut nodes = probe_best_update_nodes(http, &req.download_url, safe_name, req.use_mirror).await;
    if cancel_arc.load(Ordering::SeqCst) {
        return Err("已取消".to_string());
    }
    if nodes.is_empty() {
        // 兜底尝试直连一次
        nodes.push(("GitHub 官方直连".to_string(), req.download_url.clone(), 0.0));
    }

    let mut last_err = String::from("所有加速节点下载失败，建议点击「前往 GitHub 更新」");

    for (node_name, url, _) in nodes {
        if cancel_arc.load(Ordering::SeqCst) {
            return Err("已取消".to_string());
        }

        if let Ok(mut g) = prog_arc.lock() {
            g.stage = "downloading".to_string();
            g.node_name = node_name.clone();
            g.downloaded_bytes = 0;
            g.percent = 0.0;
            g.message = format!("正在通过「{node_name}」下载安装包...");
        }

        let resp = match http
            .get(&url)
            .timeout(Duration::from_secs(180))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("{node_name} 返回 HTTP {}", r.status().as_u16());
                continue;
            }
            Err(e) => {
                last_err = format!("{node_name} 连接失败: {e}");
                continue;
            }
        };

        let total = resp.content_length().unwrap_or(req.size_bytes);
        if let Ok(mut g) = prog_arc.lock() {
            if total > 0 {
                g.total_bytes = total;
            }
        }

        let mut file = File::create(&part_path)
            .map_err(|e| format!("创建临时安装包失败: {e}"))?;
        let mut stream = resp.bytes_stream();
        let mut downloaded: u64 = 0;
        let mut first_bytes = Vec::with_capacity(8);
        let start_t = Instant::now();
        let mut last_ui = Instant::now();
        let mut stream_failed = false;

        while let Some(item) = stream.next().await {
            if cancel_arc.load(Ordering::SeqCst) {
                let _ = fs::remove_file(&part_path);
                return Err("已取消".to_string());
            }
            match item {
                Ok(chunk) => {
                    if first_bytes.len() < 4 {
                        let need = (4 - first_bytes.len()).min(chunk.len());
                        first_bytes.extend_from_slice(&chunk[..need]);
                        if first_bytes.len() >= 4 && !check_magic_bytes(safe_name, &first_bytes) {
                            last_err = format!("{node_name} 返回了非安装包内容，自动切换备用节点");
                            stream_failed = true;
                            break;
                        }
                    }
                    if let Err(e) = file.write_all(&chunk) {
                        let _ = fs::remove_file(&part_path);
                        return Err(format!("写入更新安装包失败: {e}"));
                    }
                    downloaded += chunk.len() as u64;
                    if last_ui.elapsed() >= Duration::from_millis(120) {
                        let secs = start_t.elapsed().as_secs_f64().max(0.1);
                        let mbps = (downloaded as f64) / secs / (1024.0 * 1024.0);
                        let pct = if total > 0 {
                            ((downloaded as f64 / total as f64) * 100.0).min(99.5)
                        } else {
                            0.0
                        };
                        if let Ok(mut g) = prog_arc.lock() {
                            g.downloaded_bytes = downloaded;
                            g.total_bytes = total;
                            g.percent = (pct * 10.0).round() / 10.0;
                            g.speed_mbps = (mbps * 100.0).round() / 100.0;
                            g.message = format!(
                                "正在通过「{node_name}」下载 · {:.2} MB/s",
                                g.speed_mbps
                            );
                        }
                        last_ui = Instant::now();
                    }
                }
                Err(e) => {
                    last_err = format!("{node_name} 下载中断: {e}");
                    stream_failed = true;
                    break;
                }
            }
        }

        let _ = file.flush();
        drop(file);

        if stream_failed || downloaded < 500_000 || !check_magic_bytes(safe_name, &first_bytes) {
            let _ = fs::remove_file(&part_path);
            continue;
        }
        if total > 0 && downloaded + 4096 < total {
            last_err = format!("{node_name} 下载不完整 ({downloaded}/{total})");
            let _ = fs::remove_file(&part_path);
            continue;
        }

        let _ = fs::remove_file(&final_path);
        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("保存更新安装包失败: {e}"))?;

        if let Ok(mut g) = prog_arc.lock() {
            g.stage = "ready".to_string();
            g.percent = 100.0;
            g.downloaded_bytes = downloaded;
            g.total_bytes = downloaded;
            g.node_name = node_name;
            g.file_path = final_path.to_string_lossy().to_string();
            g.error.clear();
            g.message = "下载并校验完成，点击「立即安装更新」即可一键升级".to_string();
        }
        return Ok(());
    }

    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::huya;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("2.3.4", "2.3.3"));
        assert!(is_newer_version("v2.4.0", "2.3.9"));
        assert!(!is_newer_version("2.3.3", "2.3.3"));
        assert!(!is_newer_version("2.3.2", "2.3.3"));
        assert_eq!(
            extract_pc_version_from_name("Velo-Live-2.3.4-win-x64-setup.exe").as_deref(),
            Some("2.3.4")
        );
    }

    #[tokio::test]
    async fn live_verify_pc_update_check_and_mirror_probe() {
        let http = huya::build_http_client();
        let info = check_latest_pc_update(&http, "2.3.0")
            .await
            .expect("update check should succeed");
        println!(
            "LIVE UPDATE CHECK: latest={} has_update={} source={} asset={} url={}",
            info.latest_version, info.has_update, info.source, info.asset_name, info.download_url
        );
        assert!(info.has_update, "2.3.0 should see newer release");
        assert!(info.download_url.starts_with("https://"));

        let nodes = probe_best_update_nodes(&http, &info.download_url, &info.asset_name, true).await;
        println!("PROBED {} VERIFIED MIRROR NODES:", nodes.len());
        for (name, _, mbps) in &nodes {
            println!("  - {name}: {mbps:.2} MB/s");
        }
        assert!(!nodes.is_empty(), "at least one verified update download node should respond");
    }
}
