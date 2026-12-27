//! 纯 Rust 引擎自动安装器：
//! - 动态拉取 hooke007/mpv_PlayKit 官方 Releases 清单；
//! - 多镜像并发测速选优 + 6 线程分片并发 HTTP Range 加速下载 + 持久化断点续传（失败/取消保留缓存，重试秒续）；
//! - 内置官方 Public Domain 7-Zip 26.04 (`7zr.exe`)，100% 支持 LZMA2 / BCJ2 / ARM64([10]) 及多分卷 `.7z.001/.002`
//!   多线程极速静默解压（附带实时解压进度回报），彻底根治 sevenz-rust 不支持新压缩算法的问题。

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::doctor::run_environment_doctor;
use super::hardware::{find_files_bounded, get_free_disk_space_mb, suggest_default_install_dir};
use super::models::DoctorReport;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const GITHUB_RELEASE_API: &str =
    "https://api.github.com/repos/hooke007/mpv_PlayKit/releases/latest";
const FALLBACK_TAG: &str = "20260510";

/// 官方 7-Zip 26.04 独立控制台解压器（Public Domain, ~588 KB），完整支持 ARM64([10]) / BCJ2 / LZMA2 / 多分卷 7z。
const EMBEDDED_7ZR_EXE: &[u8] = include_bytes!("../../assets/7zr.exe");

/// 实测可用的国内 GitHub Release 镜像池（启动下载前会并发实测 256KB 吞吐量自动择优，不再盲选慢节点）。
const MIRROR_NODES: &[(&str, &str)] = &[
    ("香港加速节点", "https://hk.gh-proxy.org/"),
    ("主加速节点", "https://gh-proxy.org/"),
    ("CDN 加速节点", "https://cdn.gh-proxy.org/"),
    ("EdgeOne 节点", "https://edgeone.gh-proxy.org/"),
    ("备用加速 A", "https://gh-proxy.com/"),
    ("备用加速 B", "https://ghproxy.net/"),
];

const PARALLEL_CHUNK_SIZE: u64 = 4 * 1024 * 1024; // 4 MiB / 片
const PARALLEL_WORKERS: usize = 6; // 6 并发连接加速拉取
const CHUNK_STALL_TIMEOUT_SECS: u64 = 22;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackAssetFile {
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnginePackInfo {
    /// "standard_dml" | "vs_nv" | "no_vs"
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub badge: String,
    pub size_mb: u64,
    pub required_free_mb: u64,
    pub supported_gpus: Vec<String>,
    pub features: Vec<String>,
    pub files: Vec<PackAssetFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub tag: String,
    pub source: String,
    pub packs: Vec<EnginePackInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupScanResponse {
    pub doctor: DoctorReport,
    pub default_install_dir: String,
    pub default_drive_free_mb: u64,
    pub setup_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallRequest {
    pub pack_id: String,
    pub target_dir: String,
    #[serde(default = "default_true")]
    pub use_mirror: bool,
    #[serde(default = "default_true")]
    pub apply_recommended_engine: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkMpvRequest {
    pub mpv_path: String,
    #[serde(default = "default_true")]
    pub apply_recommended_engine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstallProgress {
    /// "idle" | "downloading" | "extracting" | "verifying" | "done" | "error" | "cancelled"
    pub stage: String,
    pub pack_id: String,
    pub target_dir: String,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_mbps: f64,
    pub current_file: String,
    pub file_index: usize,
    pub file_count: usize,
    pub message: String,
    pub error: String,
    pub mpv_path: String,
}

impl InstallProgress {
    pub fn idle() -> Self {
        Self {
            stage: "idle".to_string(),
            ..Default::default()
        }
    }
}

pub struct InstallerManager {
    progress: Arc<Mutex<InstallProgress>>,
    cancel_tx: Mutex<Option<watch::Sender<bool>>>,
}

impl InstallerManager {
    pub fn new() -> Self {
        Self {
            progress: Arc::new(Mutex::new(InstallProgress::idle())),
            cancel_tx: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> InstallProgress {
        self.progress
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| InstallProgress::idle())
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.snapshot().stage.as_str(),
            "downloading" | "extracting" | "verifying"
        )
    }

    pub fn cancel(&self) -> bool {
        if let Ok(mut guard) = self.cancel_tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(true);
                return true;
            }
        }
        false
    }

    pub fn update_and_emit<F>(&self, emit: &F, mutator: impl FnOnce(&mut InstallProgress))
    where
        F: Fn(&str, Value),
    {
        let snap = {
            let Ok(mut g) = self.progress.lock() else {
                return;
            };
            mutator(&mut g);
            g.clone()
        };
        if let Ok(val) = serde_json::to_value(&snap) {
            emit("setup.progress", val);
        }
    }

    pub fn begin_cancel_channel(&self) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        if let Ok(mut g) = self.cancel_tx.lock() {
            if let Some(prev) = g.replace(tx) {
                let _ = prev.send(true);
            }
        }
        rx
    }

    pub fn finish_cancel_channel(&self) {
        if let Ok(mut g) = self.cancel_tx.lock() {
            *g = None;
        }
    }
}

pub fn build_scan_response(
    mpv_path: &str,
    preferred_backend: &str,
    setup_completed: bool,
) -> SetupScanResponse {
    let doctor = run_environment_doctor(mpv_path, preferred_backend);
    let (default_install_dir, default_drive_free_mb) = suggest_default_install_dir();
    SetupScanResponse {
        doctor,
        default_install_dir,
        default_drive_free_mb,
        setup_completed,
    }
}

fn build_packs_from_assets(tag: &str, assets: &[(String, String, u64)]) -> Vec<EnginePackInfo> {
    let find_one = |pred: &dyn Fn(&str) -> bool| -> Option<PackAssetFile> {
        assets.iter().find(|(n, _, _)| pred(n)).map(|(n, u, s)| PackAssetFile {
            name: n.clone(),
            url: u.clone(),
            size_bytes: *s,
        })
    };

    let standard_exe = find_one(&|n| {
        let low = n.to_lowercase();
        low.starts_with("mpv-lazy-") && low.ends_with(".exe")
    });
    let no_vs = find_one(&|n| {
        let low = n.to_lowercase();
        low.contains("novs") && low.ends_with(".7z")
    });
    let mut vs_nv_parts: Vec<PackAssetFile> = assets
        .iter()
        .filter(|(n, _, _)| {
            let low = n.to_lowercase();
            low.contains("vsnv") && (low.contains(".7z.") || low.ends_with(".7z"))
        })
        .map(|(n, u, s)| PackAssetFile {
            name: n.clone(),
            url: u.clone(),
            size_bytes: *s,
        })
        .collect();
    vs_nv_parts.sort_by(|a, b| a.name.cmp(&b.name));

    let mut packs = Vec::new();

    if let Some(std_file) = standard_exe {
        let size_mb = (std_file.size_bytes / (1024 * 1024)).max(120);
        packs.push(EnginePackInfo {
            id: "standard_dml".into(),
            name: "标准通用补帧版 (DirectML + MVTools)".into(),
            subtitle: format!("mpv_PlayKit {tag} · 全显卡开箱即用"),
            badge: "AMD / Intel / GTX 独显与核显推荐".into(),
            size_mb,
            required_free_mb: 900,
            supported_gpus: vec![
                "AMD Radeon".into(),
                "Intel Arc / 核显".into(),
                "NVIDIA GTX 16/10".into(),
            ],
            features: vec![
                "仅约 126 MB，多线程高速下载与自动静默解压".into(),
                "内置 DirectML 混合高画质 DRBA / RIFE，A/I/GTX 卡皆可保留原画锐度流畅补帧".into(),
                "内置升级版 MVT_MQ 半像素高精光流，GTX 1650 与轻薄本核显亦可原生 1080p 稳跑 120fps".into(),
            ],
            files: vec![std_file],
        });
    }

    if let Some(ref base_novs) = no_vs {
        if !vs_nv_parts.is_empty() {
            let mut files = vec![base_novs.clone()];
            files.extend(vs_nv_parts.clone());
            let total_bytes: u64 = files.iter().map(|f| f.size_bytes).sum();
            let size_mb = (total_bytes / (1024 * 1024)).max(2700);
            packs.push(EnginePackInfo {
                id: "vs_nv".into(),
                name: "NVIDIA TensorRT 满血补帧版 (CUDA + DirectML)".into(),
                subtitle: format!("mpv_PlayKit {tag} · RTX 显卡满血性能"),
                badge: "NVIDIA RTX 独显推荐".into(),
                size_mb,
                required_free_mb: 6500,
                supported_gpus: vec!["NVIDIA RTX 20/30/40/50".into()],
                features: vec![
                    "内置完整 CUDA + TensorRT 10 运行时与全部 DRBA / RIFE 模型".into(),
                    "支持多节点测速 + 6 线程断点续传 + 内置 7-Zip 26 多线程极速解压".into(),
                    "解锁原生 1080p 120fps FP16 满血 TensorRT 加速与 RTX VSR 超分".into(),
                ],
                files,
            });
        }

        let size_mb = (base_novs.size_bytes / (1024 * 1024)).max(45);
        packs.push(EnginePackInfo {
            id: "no_vs".into(),
            name: "纯净聚合直播版（不安装补帧）".into(),
            subtitle: format!("mpv_PlayKit {tag} · 仅约 {size_mb} MB · 秒装即看"),
            badge: "不装补帧 · 极速轻量".into(),
            size_mb,
            required_free_mb: 350,
            supported_gpus: vec!["任意电脑 / 核显 / 独显".into()],
            features: vec![
                "仅安装纯净 MPV 播放内核与电竞锐化，不下载任何 AI 补帧模型".into(),
                "适合只想当作纯净无广告聚合直播客户端、不追求补帧或配置轻薄本的用户".into(),
                "后续若想体验 120fps 补帧，可随时在「偏好设置 → 引擎安装向导」一键升级".into(),
            ],
            files: vec![base_novs.clone()],
        });
    }

    packs
}

pub fn fallback_manifest() -> ReleaseManifest {
    let base = format!(
        "https://github.com/hooke007/mpv_PlayKit/releases/download/{FALLBACK_TAG}"
    );
    let assets = vec![
        (
            format!("mpv-lazy-{FALLBACK_TAG}.exe"),
            format!("{base}/mpv-lazy-{FALLBACK_TAG}.exe"),
            132_330_000u64,
        ),
        (
            format!("mpv-lazy-{FALLBACK_TAG}-noVS.7z"),
            format!("{base}/mpv-lazy-{FALLBACK_TAG}-noVS.7z"),
            49_280_000u64,
        ),
        (
            format!("mpv-lazy-{FALLBACK_TAG}-vsNV.7z.001"),
            format!("{base}/mpv-lazy-{FALLBACK_TAG}-vsNV.7z.001"),
            1_610_612_736u64,
        ),
        (
            format!("mpv-lazy-{FALLBACK_TAG}-vsNV.7z.002"),
            format!("{base}/mpv-lazy-{FALLBACK_TAG}-vsNV.7z.002"),
            1_295_300_000u64,
        ),
    ];
    ReleaseManifest {
        tag: FALLBACK_TAG.to_string(),
        source: "builtin-fallback".to_string(),
        packs: build_packs_from_assets(FALLBACK_TAG, &assets),
    }
}

/// 动态拉取 hooke007/mpv_PlayKit 最新官方 Release；若受限则平滑回退到内置已校验清单。
pub async fn fetch_release_manifest(http: &Client) -> ReleaseManifest {
    let resp = http
        .get(GITHUB_RELEASE_API)
        .header("User-Agent", "Velo-Desktop/2.2")
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(9))
        .send()
        .await;

    if let Ok(r) = resp {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                let tag = v
                    .get("tag_name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let mut assets = Vec::new();
                if let Some(arr) = v.get("assets").and_then(|x| x.as_array()) {
                    for a in arr {
                        let name = a
                            .get("name")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let url = a
                            .get("browser_download_url")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
                        if !name.is_empty() && !url.is_empty() {
                            assets.push((name, url, size));
                        }
                    }
                }
                if !tag.is_empty() && !assets.is_empty() {
                    let packs = build_packs_from_assets(&tag, &assets);
                    if !packs.is_empty() {
                        return ReleaseManifest {
                            tag,
                            source: "github-live".to_string(),
                            packs,
                        };
                    }
                }
            }
        }
    }
    fallback_manifest()
}

// ---------- 文件魔数校验与多节点并发测速 ----------

fn is_valid_asset_header(filename: &str, head: &[u8]) -> bool {
    if head.len() < 4 {
        return false;
    }
    // 严格拦截镜像返回的 HTML 报错页 / JSON 限流页
    let prefix_low = String::from_utf8_lossy(&head[..head.len().min(32)])
        .trim_start()
        .to_ascii_lowercase();
    if prefix_low.starts_with("<!doc")
        || prefix_low.starts_with("<html")
        || prefix_low.starts_with("<?xml")
        || prefix_low.starts_with("{\"")
    {
        return false;
    }
    let low = filename.to_ascii_lowercase();
    if low.ends_with(".7z") || low.ends_with(".7z.001") {
        return head.len() >= 6 && &head[..6] == b"7z\xbc\xaf\x27\x1c";
    }
    if low.ends_with(".exe") {
        return &head[..2] == b"MZ";
    }
    true
}

fn verify_completed_file(path: &Path, filename: &str, expected_size: u64) -> Option<u64> {
    let meta = fs::metadata(path).ok()?;
    let len = meta.len();
    if len < 64 * 1024 {
        return None;
    }
    if expected_size > 0 {
        // 允许官方 API 估算值与实际字节数极小偏差（fallback 清单中为近似值时放宽 2%，精确值完全一致）
        let diff = len.abs_diff(expected_size);
        if diff > (expected_size / 50).max(1024 * 1024) {
            return None;
        }
    }
    let mut f = File::open(path).ok()?;
    let mut head = [0u8; 32];
    let n = f.read(&mut head).ok()?;
    if !is_valid_asset_header(filename, &head[..n]) {
        return None;
    }
    Some(len)
}

#[derive(Debug, Clone)]
struct ProbedNode {
    label: String,
    url: String,
    supports_range: bool,
    total_size: u64,
    speed_bps: f64,
}

fn parse_content_range_total(val: &str) -> Option<u64> {
    let (_, total_str) = val.rsplit_once('/')?;
    total_str.trim().parse::<u64>().ok()
}

async fn probe_single_node(
    http: &Client,
    label: String,
    url: String,
    filename: &str,
) -> Option<ProbedNode> {
    let probe_fut = async {
        let t0 = Instant::now();
        let resp = http
            .get(&url)
            .header("User-Agent", "Velo-Desktop/2.2")
            .header("Range", "bytes=0-262143")
            .send()
            .await
            .ok()?;

        let status = resp.status();
        if !status.is_success() {
            return None;
        }
        let is_206 = status.as_u16() == 206;
        let total_size = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
            .or_else(|| {
                if !is_206 {
                    resp.content_length()
                } else {
                    None
                }
            })
            .unwrap_or(0);

        let t_body = Instant::now();
        let mut stream = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::with_capacity(262_144);
        while let Some(Ok(chunk)) = stream.next().await {
            buf.extend_from_slice(&chunk);
            if buf.len() >= 262_144 || t_body.elapsed() >= Duration::from_secs(3) {
                break;
            }
        }
        if buf.len() < 4096 || !is_valid_asset_header(filename, &buf) {
            return None;
        }
        let elapsed = t_body.elapsed().as_secs_f64().max(0.05);
        // 综合测速分：实测带宽，轻微惩罚高首包延迟
        let ttfb_penalty = (1.0 + t0.elapsed().as_secs_f64() * 0.15).max(1.0);
        let speed_bps = (buf.len() as f64 / elapsed) / ttfb_penalty;
        Some(ProbedNode {
            label,
            url,
            supports_range: is_206 && total_size > 0,
            total_size,
            speed_bps,
        })
    };

    tokio::time::timeout(Duration::from_secs(8), probe_fut)
        .await
        .ok()
        .flatten()
}

/// 并发实测所有可用镜像与 GitHub 官方源，按真实下载速度降序排列。
async fn rank_download_nodes(
    http: &Client,
    asset_url: &str,
    filename: &str,
    use_mirror: bool,
) -> Vec<ProbedNode> {
    let mut candidates: Vec<(String, String)> = Vec::new();
    if use_mirror {
        for (label, prefix) in MIRROR_NODES {
            candidates.push(((*label).to_string(), format!("{prefix}{asset_url}")));
        }
    }
    candidates.push(("GitHub 官方源".to_string(), asset_url.to_string()));

    let futs = candidates.into_iter().map(|(label, url)| {
        let cli = http.clone();
        let fname = filename.to_string();
        async move { probe_single_node(&cli, label, url, &fname).await }
    });

    let mut ranked: Vec<ProbedNode> = futures_util::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect();

    ranked.sort_by(|a, b| {
        b.supports_range
            .cmp(&a.supports_range)
            .then_with(|| {
                b.speed_bps
                    .partial_cmp(&a.speed_bps)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    ranked
}

// ---------- 6 线程分片并发 HTTP Range 下载 + 持久化断点续传 ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ParallelChunkMeta {
    total_size: u64,
    chunk_size: u64,
    completed: Vec<usize>,
}

fn load_chunk_meta(path: &Path, expected_total: u64, chunk_size: u64) -> HashSet<usize> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    let Ok(meta) = serde_json::from_str::<ParallelChunkMeta>(&raw) else {
        return HashSet::new();
    };
    if meta.total_size == expected_total && meta.chunk_size == chunk_size {
        meta.completed.into_iter().collect()
    } else {
        HashSet::new()
    }
}

fn save_chunk_meta(path: &Path, total_size: u64, chunk_size: u64, done: &HashSet<usize>) {
    let mut completed: Vec<usize> = done.iter().copied().collect();
    completed.sort_unstable();
    let meta = ParallelChunkMeta {
        total_size,
        chunk_size,
        completed,
    };
    if let Ok(text) = serde_json::to_string(&meta) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

async fn download_one_range_chunk(
    http: &Client,
    url: &str,
    start: u64,
    end: u64,
    cancel_rx: &watch::Receiver<bool>,
    progress_counter: &Arc<AtomicU64>,
) -> Result<Vec<u8>, String> {
    let expected_len = (end - start + 1) as usize;
    let range_hdr = format!("bytes={start}-{end}");
    let resp = tokio::time::timeout(
        Duration::from_secs(16),
        http.get(url)
            .header("User-Agent", "Velo-Desktop/2.2")
            .header("Range", range_hdr)
            .send(),
    )
    .await
    .map_err(|_| "请求分片超时".to_string())?
    .map_err(|e| format!("连接异常: {e}"))?;

    if resp.status().as_u16() != 206 {
        return Err(format!("节点返回非 206 状态 HTTP {}", resp.status()));
    }

    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity(expected_len);
    let mut reported: u64 = 0;

    loop {
        if *cancel_rx.borrow() {
            progress_counter.fetch_sub(reported, Ordering::Relaxed);
            return Err("已取消安装".to_string());
        }
        let next_chunk = tokio::time::timeout(
            Duration::from_secs(CHUNK_STALL_TIMEOUT_SECS),
            stream.next(),
        )
        .await;

        match next_chunk {
            Ok(Some(Ok(bytes))) => {
                if !bytes.is_empty() {
                    let take = bytes.len().min(expected_len.saturating_sub(buf.len()));
                    buf.extend_from_slice(&bytes[..take]);
                    reported += take as u64;
                    progress_counter.fetch_add(take as u64, Ordering::Relaxed);
                    if buf.len() >= expected_len {
                        break;
                    }
                }
            }
            Ok(Some(Err(e))) => {
                progress_counter.fetch_sub(reported, Ordering::Relaxed);
                return Err(format!("分片流中断: {e}"));
            }
            Ok(None) => break,
            Err(_) => {
                progress_counter.fetch_sub(reported, Ordering::Relaxed);
                return Err("分片读取卡顿超时".to_string());
            }
        }
    }

    if buf.len() != expected_len {
        progress_counter.fetch_sub(reported, Ordering::Relaxed);
        return Err(format!(
            "分片长度不完整 ({}/{expected_len})",
            buf.len()
        ));
    }
    Ok(buf)
}

#[allow(clippy::too_many_arguments)]
async fn download_file_parallel<F>(
    manager: &Arc<InstallerManager>,
    emit: &Arc<F>,
    http: &Client,
    nodes: &[ProbedNode],
    dest_file: &Path,
    filename: &str,
    file_idx: usize,
    file_count: usize,
    base_downloaded: u64,
    total_pack_bytes: u64,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<u64, String>
where
    F: Fn(&str, Value) + Send + Sync + 'static,
{
    let range_nodes: Vec<ProbedNode> = nodes
        .iter()
        .filter(|n| n.supports_range && n.total_size > 0)
        .cloned()
        .collect();
    if range_nodes.is_empty() {
        return Err("无可分片下载节点".to_string());
    }
    let total_size = range_nodes[0].total_size;
    let chunk_size = PARALLEL_CHUNK_SIZE;
    let num_chunks = total_size.div_ceil(chunk_size) as usize;

    let part_file = dest_file.with_file_name(format!("{filename}.part"));
    let meta_file = dest_file.with_file_name(format!("{filename}.velo_meta.json"));

    let mut done_set = if part_file.metadata().map(|m| m.len()).unwrap_or(0) == total_size {
        load_chunk_meta(&meta_file, total_size, chunk_size)
    } else {
        HashSet::new()
    };

    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&part_file)
        .map_err(|e| format!("无法打开缓存文件 {}: {e}", part_file.display()))?;

    if file.metadata().map(|m| m.len()).unwrap_or(0) != total_size {
        file.set_len(total_size)
            .map_err(|e| format!("预分配磁盘空间失败: {e}"))?;
        done_set.clear();
        let _ = fs::remove_file(&meta_file);
    }

    let already_bytes: u64 = done_set
        .iter()
        .map(|&idx| {
            let s = (idx as u64) * chunk_size;
            let e = (s + chunk_size).min(total_size);
            e.saturating_sub(s)
        })
        .sum();

    let mut queue_vec = VecDeque::new();
    for idx in 0..num_chunks {
        if !done_set.contains(&idx) {
            queue_vec.push_back(idx);
        }
    }

    let workers_count = PARALLEL_WORKERS.min(queue_vec.len().max(1));
    let top_node_label = range_nodes[0].label.clone();
    let resumed_hint = if already_bytes > 0 {
        format!(
            "（断点续传，已复用 {:.1} MB）",
            already_bytes as f64 / (1024.0 * 1024.0)
        )
    } else {
        String::new()
    };

    manager.update_and_emit(emit.as_ref(), |p| {
        p.stage = "downloading".into();
        p.current_file = filename.to_string();
        p.file_index = file_idx + 1;
        p.file_count = file_count;
        p.total_bytes = total_pack_bytes.max(base_downloaded + total_size);
        p.message = format!(
            "已优选 {top_node_label} · {workers_count} 线程并发下载 ({}/{}): {filename}{resumed_hint}",
            file_idx + 1,
            file_count
        );
    });

    let queue = Arc::new(Mutex::new(queue_vec));
    let done_shared = Arc::new(Mutex::new(done_set));
    let writer = Arc::new(Mutex::new(file));
    let progress_counter = Arc::new(AtomicU64::new(already_bytes));
    let abort_flag = Arc::new(AtomicBool::new(false));
    let fatal_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let nodes_arc = Arc::new(range_nodes);

    // 独立进度上报协程（每 250ms 汇总 6 线程聚合速度并推送前端）
    let ticker_done = Arc::new(AtomicBool::new(false));
    let ticker_done_c = Arc::clone(&ticker_done);
    let mgr_t = Arc::clone(manager);
    let emit_t = Arc::clone(emit);
    let prog_t = Arc::clone(&progress_counter);
    let total_pack_eff = total_pack_bytes.max(base_downloaded + total_size);
    let ticker_handle = tokio::spawn(async move {
        let mut last_bytes = prog_t.load(Ordering::Relaxed);
        let mut last_tick = Instant::now();
        while !ticker_done_c.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(260)).await;
            let cur = prog_t.load(Ordering::Relaxed);
            let dt = last_tick.elapsed().as_secs_f64().max(0.05);
            let delta = cur.saturating_sub(last_bytes);
            let speed = (delta as f64 / (1024.0 * 1024.0)) / dt;
            let overall = base_downloaded + cur;
            let pct = if total_pack_eff > 0 {
                ((overall as f64 / total_pack_eff as f64) * 82.0).clamp(1.0, 82.0)
            } else {
                40.0
            };
            mgr_t.update_and_emit(emit_t.as_ref(), |p| {
                p.downloaded_bytes = overall;
                p.total_bytes = total_pack_eff.max(overall);
                p.percent = pct;
                p.speed_mbps = (speed * 10.0).round() / 10.0;
            });
            last_bytes = cur;
            last_tick = Instant::now();
        }
    });

    let mut handles = Vec::with_capacity(workers_count);
    for worker_id in 0..workers_count {
        let cli = http.clone();
        let q = Arc::clone(&queue);
        let dset = Arc::clone(&done_shared);
        let wr = Arc::clone(&writer);
        let prog = Arc::clone(&progress_counter);
        let ab = Arc::clone(&abort_flag);
        let ferr = Arc::clone(&fatal_err);
        let nds = Arc::clone(&nodes_arc);
        let crx = cancel_rx.clone();
        let mpath = meta_file.clone();

        handles.push(tokio::spawn(async move {
            loop {
                if ab.load(Ordering::Relaxed) || *crx.borrow() {
                    break;
                }
                let next_idx = {
                    let Ok(mut g) = q.lock() else { break };
                    g.pop_front()
                };
                let Some(chunk_idx) = next_idx else {
                    break;
                };

                let start = (chunk_idx as u64) * chunk_size;
                let end = (start + chunk_size - 1).min(total_size - 1);
                let mut chunk_ok = false;
                let mut last_e = String::new();

                // 每个分片最多尝试 5 次，失败自动在高速节点池中轮换容灾
                let max_attempts = (nds.len() * 2).clamp(4, 6);
                for attempt in 0..max_attempts {
                    if ab.load(Ordering::Relaxed) || *crx.borrow() {
                        break;
                    }
                    // 首轮优先用最快节点，重连自动切下一个健康节点（也按 worker_id 略作负载均衡）
                    let node_idx = if attempt == 0 {
                        if nds.len() >= 2 && nds[1].speed_bps >= nds[0].speed_bps * 0.72 {
                            worker_id % 2
                        } else {
                            0
                        }
                    } else {
                        (worker_id + attempt) % nds.len()
                    };
                    let node = &nds[node_idx];

                    match download_one_range_chunk(&cli, &node.url, start, end, &crx, &prog).await {
                        Ok(buf) => {
                            let write_res = (|| -> io::Result<()> {
                                let mut f = wr
                                    .lock()
                                    .map_err(|_| io::Error::other("file lock poisoned"))?;
                                f.seek(SeekFrom::Start(start))?;
                                f.write_all(&buf)?;
                                Ok(())
                            })();
                            if let Err(e) = write_res {
                                last_e = format!("写入缓存分片失败: {e}");
                                ab.store(true, Ordering::Relaxed);
                                break;
                            }
                            if let Ok(mut ds) = dset.lock() {
                                ds.insert(chunk_idx);
                                // 每完成 2 片落盘一次断点记录，兼顾性能与崩溃续传精度
                                if ds.len() % 2 == 0 || ds.len() == num_chunks {
                                    save_chunk_meta(&mpath, total_size, chunk_size, &ds);
                                }
                            }
                            chunk_ok = true;
                            break;
                        }
                        Err(e) => {
                            if e.contains("已取消") {
                                ab.store(true, Ordering::Relaxed);
                                last_e = e;
                                break;
                            }
                            last_e = format!("{}({})", node.label, e);
                            tokio::time::sleep(Duration::from_millis(350 * (attempt as u64 + 1)))
                                .await;
                        }
                    }
                }

                if !chunk_ok {
                    ab.store(true, Ordering::Relaxed);
                    if let Ok(mut g) = ferr.lock() {
                        if g.is_none() {
                            *g = Some(if last_e.is_empty() {
                                "分片下载多次重试仍失败".to_string()
                            } else {
                                last_e
                            });
                        }
                    }
                    break;
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }
    ticker_done.store(true, Ordering::Relaxed);
    let _ = ticker_handle.await;

    // 落盘最新断点状态（确保即使中途取消或出错，已完成分片 100% 持久保存）
    if let Ok(ds) = done_shared.lock() {
        save_chunk_meta(&meta_file, total_size, chunk_size, &ds);
    }

    if *cancel_rx.borrow() {
        return Err("已取消安装（已保存断点缓存，下次重试将自动续传）".to_string());
    }
    if let Ok(g) = fatal_err.lock() {
        if let Some(ref e) = *g {
            return Err(format!("分片下载失败（已保留断点缓存，点击重试将自动续传）：{e}"));
        }
    }

    // 刷盘并关闭句柄后做最终魔数校验再原子重命名为正式文件
    if let Ok(mut f) = writer.lock() {
        let _ = f.flush();
    }
    drop(writer);

    let mut head = [0u8; 32];
    let n = File::open(&part_file)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    if !is_valid_asset_header(filename, &head[..n]) {
        let _ = fs::remove_file(&part_file);
        let _ = fs::remove_file(&meta_file);
        return Err("校验下载文件头失败（可能被网络劫持），已清理损坏分片，请重试".to_string());
    }

    let _ = fs::remove_file(dest_file);
    fs::rename(&part_file, dest_file)
        .map_err(|e| format!("提交下载文件 {} 失败: {e}", dest_file.display()))?;
    let _ = fs::remove_file(&meta_file);

    Ok(total_size)
}

#[allow(clippy::too_many_arguments)]
async fn download_file_streaming_fallback<F>(
    manager: &Arc<InstallerManager>,
    emit: &Arc<F>,
    http: &Client,
    nodes: &[ProbedNode],
    dest_file: &Path,
    filename: &str,
    file_idx: usize,
    file_count: usize,
    base_downloaded: u64,
    total_pack_bytes: u64,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<u64, String>
where
    F: Fn(&str, Value) + Send + Sync + 'static,
{
    let part_file = dest_file.with_file_name(format!("{filename}.stream.part"));
    let mut last_err = String::new();

    for node in nodes {
        if *cancel_rx.borrow() {
            return Err("已取消安装".to_string());
        }
        let existing = part_file.metadata().map(|m| m.len()).unwrap_or(0);
        manager.update_and_emit(emit.as_ref(), |p| {
            p.stage = "downloading".into();
            p.current_file = filename.to_string();
            p.file_index = file_idx + 1;
            p.file_count = file_count;
            p.message = format!(
                "正在通过 {} 流式下载 ({}/{}): {filename}",
                node.label,
                file_idx + 1,
                file_count
            );
        });

        let mut req = http
            .get(&node.url)
            .header("User-Agent", "Velo-Desktop/2.2");
        if existing > 0 && node.supports_range {
            req = req.header("Range", format!("bytes={existing}-"));
        }

        let resp = match tokio::time::timeout(Duration::from_secs(16), req.send()).await {
            Ok(Ok(r)) if r.status().is_success() => r,
            Ok(Ok(r)) => {
                last_err = format!("{} 返回 HTTP {}", node.label, r.status());
                continue;
            }
            Ok(Err(e)) => {
                last_err = format!("{} 连接失败: {e}", node.label);
                continue;
            }
            Err(_) => {
                last_err = format!("{} 响应超时", node.label);
                continue;
            }
        };

        let resumed = resp.status().as_u16() == 206 && existing > 0;
        let mut file = if resumed {
            OpenOptions::new()
                .append(true)
                .open(&part_file)
                .map_err(|e| format!("打开续传文件失败: {e}"))?
        } else {
            File::create(&part_file).map_err(|e| format!("创建临时文件失败: {e}"))?
        };
        let mut cur_bytes: u64 = if resumed { existing } else { 0 };
        let mut stream = resp.bytes_stream();
        let mut last_tick = Instant::now();
        let mut last_tick_bytes = cur_bytes;
        let mut stream_ok = true;

        loop {
            if *cancel_rx.borrow() {
                let _ = file.flush();
                return Err("已取消安装（已保存断点缓存）".to_string());
            }
            match tokio::time::timeout(Duration::from_secs(24), stream.next()).await {
                Ok(Some(Ok(chunk))) => {
                    if let Err(e) = file.write_all(&chunk) {
                        last_err = format!("写入磁盘失败: {e}");
                        stream_ok = false;
                        break;
                    }
                    cur_bytes += chunk.len() as u64;
                    let elapsed = last_tick.elapsed();
                    if elapsed >= Duration::from_millis(250) {
                        let delta = cur_bytes.saturating_sub(last_tick_bytes);
                        let speed = (delta as f64 / (1024.0 * 1024.0))
                            / elapsed.as_secs_f64().max(0.01);
                        let overall = base_downloaded + cur_bytes;
                        let pct = if total_pack_bytes > 0 {
                            ((overall as f64 / total_pack_bytes as f64) * 82.0).clamp(1.0, 82.0)
                        } else {
                            40.0
                        };
                        manager.update_and_emit(emit.as_ref(), |p| {
                            p.downloaded_bytes = overall;
                            p.total_bytes = total_pack_bytes.max(overall);
                            p.percent = pct;
                            p.speed_mbps = (speed * 10.0).round() / 10.0;
                        });
                        last_tick = Instant::now();
                        last_tick_bytes = cur_bytes;
                    }
                }
                Ok(Some(Err(e))) => {
                    last_err = format!("{} 流中断: {e}", node.label);
                    stream_ok = false;
                    break;
                }
                Ok(None) => break,
                Err(_) => {
                    last_err = format!("{} 读取超时", node.label);
                    stream_ok = false;
                    break;
                }
            }
        }
        let _ = file.flush();
        drop(file);

        if stream_ok && cur_bytes > 64 * 1024 {
            let mut head = [0u8; 32];
            let n = File::open(&part_file)
                .and_then(|mut f| f.read(&mut head))
                .unwrap_or(0);
            if is_valid_asset_header(filename, &head[..n]) {
                let _ = fs::remove_file(dest_file);
                fs::rename(&part_file, dest_file)
                    .map_err(|e| format!("提交下载文件失败: {e}"))?;
                return Ok(cur_bytes);
            }
            let _ = fs::remove_file(&part_file);
            last_err = format!("{} 返回了无效文件内容", node.label);
        }
    }

    Err(if last_err.is_empty() {
        "所有下载节点均不可用，请检查网络或切换代理模式".to_string()
    } else {
        last_err
    })
}

// ---------- 7z / SFX 解压引擎（内置官方 7-Zip 26.04 7zr.exe + 实时进度回报） ----------

/// 纯 Rust 多分卷拼接只读 Reader（仅作极端场景末级兜底）。
struct MultiVolumeReader {
    files: Vec<(File, u64)>,
    total_len: u64,
    pos: u64,
}

impl MultiVolumeReader {
    fn open(paths: &[PathBuf]) -> io::Result<Self> {
        let mut files = Vec::with_capacity(paths.len());
        let mut total_len = 0u64;
        for p in paths {
            let f = File::open(p)?;
            let len = f.metadata()?.len();
            total_len += len;
            files.push((f, len));
        }
        Ok(Self {
            files,
            total_len,
            pos: 0,
        })
    }
}

impl Read for MultiVolumeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.total_len || buf.is_empty() {
            return Ok(0);
        }
        let mut offset = 0u64;
        for (file, len) in &mut self.files {
            if self.pos < offset + *len {
                let inner_pos = self.pos - offset;
                file.seek(SeekFrom::Start(inner_pos))?;
                let remain = (*len - inner_pos) as usize;
                let to_read = buf.len().min(remain);
                let n = file.read(&mut buf[..to_read])?;
                self.pos += n as u64;
                return Ok(n);
            }
            offset += *len;
        }
        Ok(0)
    }
}

impl Seek for MultiVolumeReader {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let next: i128 = match style {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.total_len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid seek to negative position",
            ));
        }
        self.pos = (next as u64).min(self.total_len);
        Ok(self.pos)
    }
}

fn find_7z_executable(target_dir: &Path, dl_dir: &Path) -> Option<PathBuf> {
    let candidates = vec![
        target_dir.join("7z.exe"),
        target_dir.join("mpv-lazy").join("7z.exe"),
        PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"),
        PathBuf::from(r"C:\Program Files (x86)\7-Zip\7z.exe"),
    ];
    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }
    // 释放内置官方 7-Zip 26.04 独立解压器 (`7zr.exe`)，100% 兼容 ARM64([10]) / BCJ2 / LZMA2 / 分卷 7z
    let embedded_path = dl_dir.join("_velo_7zr.exe");
    let need_write = embedded_path
        .metadata()
        .map(|m| m.len() != EMBEDDED_7ZR_EXE.len() as u64)
        .unwrap_or(true);
    if need_write {
        if fs::write(&embedded_path, EMBEDDED_7ZR_EXE).is_err() {
            return None;
        }
    }
    if embedded_path.is_file() {
        Some(embedded_path)
    } else {
        None
    }
}

fn parse_7z_percent_from_chunk(text: &str) -> Option<u8> {
    let mut best: Option<u8> = None;
    for part in text.split('%') {
        let digits: String = part
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if let Ok(v) = digits.parse::<u8>() {
            if v <= 100 {
                best = Some(v);
            }
        }
    }
    best
}

fn extract_7z_archive<P>(
    archive_parts: &[PathBuf],
    dest_dir: &Path,
    dl_dir: &Path,
    cancel_rx: &watch::Receiver<bool>,
    on_pct: P,
) -> Result<(), String>
where
    P: Fn(u8) + Send + Sync + 'static,
{
    if archive_parts.is_empty() {
        return Err("待解压文件列表为空".into());
    }
    fs::create_dir_all(dest_dir).map_err(|e| format!("创建目标目录失败: {e}"))?;
    let on_pct = Arc::new(on_pct);

    if let Some(seven_z) = find_7z_executable(dest_dir, dl_dir) {
        let first = &archive_parts[0];
        let out_arg = format!("-o{}", dest_dir.display());
        let mut cmd = Command::new(&seven_z);
        cmd.args(["x", "-y", "-aoa", "-bsp1", &out_arg])
            .arg(first)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.spawn() {
            Ok(mut child) => {
                // 异步读取 7z `-bsp1` 实时百分比输出
                let on_pct_t = Arc::clone(&on_pct);
                let stdout_handle = child.stdout.take().map(|out| {
                    std::thread::spawn(move || {
                        let mut reader = BufReader::new(out);
                        let mut buf = [0u8; 256];
                        while let Ok(n) = reader.read(&mut buf) {
                            if n == 0 {
                                break;
                            }
                            let chunk = String::from_utf8_lossy(&buf[..n]);
                            if let Some(p) = parse_7z_percent_from_chunk(&chunk) {
                                on_pct_t(p);
                            }
                        }
                    })
                });
                let stderr_handle = child.stderr.take().map(|err_io| {
                    std::thread::spawn(move || {
                        let mut s = String::new();
                        let mut r = BufReader::new(err_io);
                        let _ = r.read_line(&mut s);
                        let mut rest = String::new();
                        let _ = r.read_to_string(&mut rest);
                        format!("{s}{rest}").trim().to_string()
                    })
                });

                loop {
                    if *cancel_rx.borrow() {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err("已取消安装（已保留下载缓存）".into());
                    }
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            if let Some(h) = stdout_handle {
                                let _ = h.join();
                            }
                            let stderr_msg = stderr_handle
                                .and_then(|h| h.join().ok())
                                .unwrap_or_default();
                            if status.success() {
                                on_pct(100);
                                return Ok(());
                            }
                            let detail = if stderr_msg.is_empty() {
                                format!("退出码 {:?}", status.code())
                            } else {
                                stderr_msg.chars().take(180).collect()
                            };
                            return Err(format!("7-Zip 解压失败（已保留下载缓存，可重试）：{detail}"));
                        }
                        Ok(None) => std::thread::sleep(Duration::from_millis(160)),
                        Err(e) => return Err(format!("等待解压进程失败: {e}")),
                    }
                }
            }
            Err(_) => {
                // 极端情况下（安全软件拦截外置 exe）回退至纯 Rust 解压
            }
        }
    }

    let mut reader = MultiVolumeReader::open(archive_parts)
        .map_err(|e| format!("打开压缩包失败: {e}"))?;
    let total_len = reader.total_len;
    sevenz_rust::decompress(&mut reader, dest_dir)
        .map_err(|e| format!("内置 7z 解压失败 ({total_len} bytes): {e}"))?;
    Ok(())
}

fn extract_sfx_exe(
    sfx_path: &Path,
    dest_dir: &Path,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<(), String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("创建目标目录失败: {e}"))?;
    let out_arg = format!("-o{}", dest_dir.display());
    let mut cmd = Command::new(sfx_path);
    cmd.args(["-y", &out_arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动自解压包失败: {e}"))?;
    loop {
        if *cancel_rx.borrow() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已取消安装（已保留下载缓存）".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                return Err(format!("自解压包异常退出 (code {:?})", status.code()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(format!("等待自解压完成失败: {e}")),
        }
    }
}

/// 在解压后的目标目录中智能定位真实 mpv.exe 路径（自动兼容平铺结构或 mpv-lazy 子目录）。
pub fn locate_mpv_in_dir(root: &Path) -> Option<PathBuf> {
    let direct = root.join("mpv.exe");
    if direct.is_file() {
        return Some(direct);
    }
    let nested = root.join("mpv-lazy").join("mpv.exe");
    if nested.is_file() {
        return Some(nested);
    }
    let hits = find_files_bounded(root, 3, 1, &|p| {
        p.is_file()
            && p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("mpv.exe"))
                .unwrap_or(false)
    });
    hits.into_iter().next()
}

/// 执行完整测速 → 6 线程分片下载（断点续传）→ 内置 7-Zip 26 静默解压 → 校验流程。
pub async fn run_install_pipeline<F>(
    manager: Arc<InstallerManager>,
    http: Client,
    req: InstallRequest,
    cancel_rx: watch::Receiver<bool>,
    emit: F,
) -> Result<PathBuf, String>
where
    F: Fn(&str, Value) + Send + Sync + 'static,
{
    let emit = Arc::new(emit);
    let target_dir = PathBuf::from(req.target_dir.trim());
    if req.target_dir.trim().is_empty() {
        return Err("请先选择有效的引擎安装目录".into());
    }

    manager.update_and_emit(emit.as_ref(), |p| {
        *p = InstallProgress {
            stage: "downloading".into(),
            pack_id: req.pack_id.clone(),
            target_dir: target_dir.display().to_string(),
            percent: 1.0,
            message: "正在获取最新 mpv_PlayKit 官方发行清单...".into(),
            ..Default::default()
        };
    });

    let manifest = fetch_release_manifest(&http).await;
    let pack = manifest
        .packs
        .into_iter()
        .find(|pk| pk.id == req.pack_id)
        .ok_or_else(|| format!("未找到对应的引擎方案: {}", req.pack_id))?;

    // 检查目标盘符空间
    if let Some(free_mb) = get_free_disk_space_mb(&target_dir) {
        if free_mb < pack.required_free_mb {
            return Err(format!(
                "目标磁盘剩余空间不足（当前 {:.1} GB，该方案建议预留至少 {:.1} GB），请更换其他盘符目录。",
                free_mb as f64 / 1024.0,
                pack.required_free_mb as f64 / 1024.0
            ));
        }
    }

    let dl_dir = target_dir.join(".velo_download");
    fs::create_dir_all(&dl_dir).map_err(|e| format!("无法创建下载目录 {}: {e}", dl_dir.display()))?;

    let total_expected: u64 = pack.files.iter().map(|f| f.size_bytes).sum();
    let file_count = pack.files.len();
    let mut downloaded_paths: Vec<PathBuf> = Vec::with_capacity(file_count);
    let mut base_downloaded: u64 = 0;

    for (idx, asset) in pack.files.iter().enumerate() {
        if *cancel_rx.borrow() {
            return Err("已取消安装（已保留下载缓存，下次重试将自动续传）".into());
        }

        let dest_file = dl_dir.join(&asset.name);

        // 1. 优先复用本地已完整下载并校验通过的缓存文件（0 秒秒过）
        if let Some(cached_len) = verify_completed_file(&dest_file, &asset.name, asset.size_bytes) {
            base_downloaded += cached_len;
            let pct = if total_expected > 0 {
                ((base_downloaded as f64 / total_expected as f64) * 82.0).clamp(1.0, 82.0)
            } else {
                40.0
            };
            manager.update_and_emit(emit.as_ref(), |p| {
                p.stage = "downloading".into();
                p.current_file = asset.name.clone();
                p.file_index = idx + 1;
                p.file_count = file_count;
                p.downloaded_bytes = base_downloaded;
                p.total_bytes = total_expected.max(base_downloaded);
                p.percent = pct;
                p.speed_mbps = 0.0;
                p.message = format!(
                    "已校验并复用本地缓存 ({}/{}): {}",
                    idx + 1,
                    file_count,
                    asset.name
                );
            });
            downloaded_paths.push(dest_file);
            continue;
        }

        // 2. 并发实测国内加速镜像池 + GitHub 官方源，动态选择实测最快节点
        manager.update_and_emit(emit.as_ref(), |p| {
            p.stage = "downloading".into();
            p.current_file = asset.name.clone();
            p.file_index = idx + 1;
            p.file_count = file_count;
            p.total_bytes = total_expected.max(base_downloaded);
            p.speed_mbps = 0.0;
            p.message = format!(
                "正在并发测速优选最快节点 ({}/{}): {}...",
                idx + 1,
                file_count,
                asset.name
            );
        });

        let ranked_nodes = rank_download_nodes(&http, &asset.url, &asset.name, req.use_mirror).await;
        if ranked_nodes.is_empty() {
            return Err(format!(
                "下载 {} 失败：全部加速节点与 GitHub 官方源均无法连通，请在「设置 → 网络代理」中切换代理模式后重试（已保留断点缓存）。",
                asset.name
            ));
        }

        let top_supports_parallel =
            ranked_nodes[0].supports_range && ranked_nodes[0].total_size > PARALLEL_CHUNK_SIZE;

        let got_bytes = if top_supports_parallel {
            match download_file_parallel(
                &manager,
                &emit,
                &http,
                &ranked_nodes,
                &dest_file,
                &asset.name,
                idx,
                file_count,
                base_downloaded,
                total_expected,
                &cancel_rx,
            )
            .await
            {
                Ok(n) => n,
                Err(err) => {
                    if err.contains("已取消") {
                        return Err(err);
                    }
                    // 分片全部异常时自动降级流式续传
                    download_file_streaming_fallback(
                        &manager,
                        &emit,
                        &http,
                        &ranked_nodes,
                        &dest_file,
                        &asset.name,
                        idx,
                        file_count,
                        base_downloaded,
                        total_expected,
                        &cancel_rx,
                    )
                    .await?
                }
            }
        } else {
            download_file_streaming_fallback(
                &manager,
                &emit,
                &http,
                &ranked_nodes,
                &dest_file,
                &asset.name,
                idx,
                file_count,
                base_downloaded,
                total_expected,
                &cancel_rx,
            )
            .await?
        };

        base_downloaded += got_bytes;
        downloaded_paths.push(dest_file);
    }

    // 阶段二：内置 7-Zip 26.04 多线程静默解压（实时回报解压进度 82% -> 96%）
    manager.update_and_emit(emit.as_ref(), |p| {
        p.stage = "extracting".into();
        p.percent = 83.0;
        p.speed_mbps = 0.0;
        p.message = "正在使用内置 7-Zip 引擎多线程静默解压（全程无弹窗，请稍候）...".into();
    });

    let target_clone = target_dir.clone();
    let dl_dir_clone = dl_dir.clone();
    let dl_paths_clone = downloaded_paths.clone();
    let cancel_extract = cancel_rx.clone();
    let pack_id_clone = req.pack_id.clone();
    let mgr_ex = Arc::clone(&manager);
    let emit_ex = Arc::clone(&emit);

    let extract_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let report_extract = move |sub_pct: u8, start: f64, span: f64, label: &str| {
            let overall = (start + (sub_pct as f64 / 100.0) * span).clamp(83.0, 96.0);
            mgr_ex.update_and_emit(emit_ex.as_ref(), |p| {
                p.stage = "extracting".into();
                p.percent = (overall * 10.0).round() / 10.0;
                p.message = format!("{label}（{sub_pct}%）...");
            });
        };

        if pack_id_clone == "standard_dml" {
            // 优先使用内置 7-Zip 26.04 直接解压 SFX .exe（实时进度回报且避免 Windows SmartScreen 拦截执行）
            let rep = report_extract.clone();
            if extract_7z_archive(
                &dl_paths_clone[0..1],
                &target_clone,
                &dl_dir_clone,
                &cancel_extract,
                move |pct| rep(pct, 83.0, 13.0, "正在静默解压标准补帧引擎"),
            )
            .is_err()
            {
                if *cancel_extract.borrow() {
                    return Err("已取消安装（已保留下载缓存）".into());
                }
                extract_sfx_exe(&dl_paths_clone[0], &target_clone, &cancel_extract)?;
            }
        } else if pack_id_clone == "no_vs" {
            let rep = report_extract.clone();
            extract_7z_archive(
                &dl_paths_clone[0..1],
                &target_clone,
                &dl_dir_clone,
                &cancel_extract,
                move |pct| rep(pct, 83.0, 13.0, "正在静默解压精简核心"),
            )?;
        } else {
            // vs_nv: 1) 解压 noVS.7z (83% -> 86%)，2) 多分卷叠加解压 vsNV.7z.001/.002 (86% -> 96%)
            let rep1 = report_extract.clone();
            extract_7z_archive(
                &dl_paths_clone[0..1],
                &target_clone,
                &dl_dir_clone,
                &cancel_extract,
                move |pct| rep1(pct, 83.0, 3.0, "正在解压 MPV 核心底座 (1/2)"),
            )?;
            let merge_dir = locate_mpv_in_dir(&target_clone)
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| target_clone.clone());
            if dl_paths_clone.len() > 1 {
                let rep2 = report_extract.clone();
                extract_7z_archive(
                    &dl_paths_clone[1..],
                    &merge_dir,
                    &dl_dir_clone,
                    &cancel_extract,
                    move |pct| rep2(pct, 86.0, 10.0, "正在解压 TensorRT & AI 补帧模型 (2/2)"),
                )?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("解压任务异常: {e}"))?;

    // 解压失败时不删除 .velo_download 缓存，让用户可零流量重试！
    extract_res?;

    // 阶段三：校验 mpv.exe 通过后，再安全清理临时安装包缓存
    manager.update_and_emit(emit.as_ref(), |p| {
        p.stage = "verifying".into();
        p.percent = 97.0;
        p.message = "正在校验显卡与补帧插件环境...".into();
    });

    let mpv_exe = locate_mpv_in_dir(&target_dir)
        .ok_or_else(|| format!("解压完成，但在 {} 中未找到 mpv.exe（缓存已保留）", target_dir.display()))?;

    let _ = fs::remove_dir_all(&dl_dir);

    manager.update_and_emit(emit.as_ref(), |p| {
        p.stage = "done".into();
        p.percent = 100.0;
        p.mpv_path = mpv_exe.display().to_string();
        p.message = "引擎安装与硬件适配全部完成！".into();
        p.error.clear();
    });

    Ok(mpv_exe)
}

pub fn emit_install_error<F>(manager: &InstallerManager, emit: &F, err: String)
where
    F: Fn(&str, Value),
{
    let is_cancel = err.contains("已取消");
    manager.update_and_emit(emit, |p| {
        p.stage = if is_cancel {
            "cancelled".into()
        } else {
            "error".into()
        };
        p.speed_mbps = 0.0;
        p.message = if is_cancel {
            "安装已取消（已保留断点缓存）".into()
        } else {
            "引擎安装失败".into()
        };
        p.error = if is_cancel { String::new() } else { err };
    });
}

#[allow(dead_code)]
pub fn make_progress_json(p: &InstallProgress) -> Value {
    json!(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_verify_setup_scan_and_release_manifest() {
        let scan = build_scan_response(r"D:\mpv_PlayKit\mpv.exe", "auto", false);
        assert!(!scan.doctor.gpus.is_empty(), "应识别到至少 1 块显卡");
        assert!(scan.default_drive_free_mb > 0, "应读取到目标盘剩余空间");

        let http = Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap();
        let manifest = fetch_release_manifest(&http).await;
        assert!(!manifest.tag.is_empty(), "manifest tag non-empty");
        assert_eq!(manifest.packs.len(), 3, "应包含 standard_dml / vs_nv / no_vs 三个方案");

        // 验证并发测速与内嵌 7zr.exe 完整性
        assert!(EMBEDDED_7ZR_EXE.len() > 400_000, "embedded 7zr.exe present");
        assert_eq!(&EMBEDDED_7ZR_EXE[..2], b"MZ", "embedded 7zr.exe valid PE header");

        let no_vs = manifest.packs.iter().find(|p| p.id == "no_vs").unwrap();
        let ranked = rank_download_nodes(&http, &no_vs.files[0].url, &no_vs.files[0].name, true).await;
        assert!(!ranked.is_empty(), "at least one download node should be reachable");
        println!(
            "[RANKED NODES] top={} range={} size={} speed={:.2} MB/s (total healthy={})",
            ranked[0].label,
            ranked[0].supports_range,
            ranked[0].total_size,
            ranked[0].speed_bps / (1024.0 * 1024.0),
            ranked.len()
        );
    }
}
