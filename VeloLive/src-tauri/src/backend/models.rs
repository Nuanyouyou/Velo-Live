//! 流帧 Velo 纯 Rust 后端数据模型（完整兼容现有前端与持久化 JSON 格式）。

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}
fn default_font_size() -> u32 {
    34
}
fn default_opacity() -> f64 {
    0.47
}
fn default_area_ratio() -> f64 {
    0.27
}
fn default_duration() -> f64 {
    11.2
}
fn default_max_active() -> u32 {
    24
}
fn default_outline() -> f64 {
    1.0
}
fn default_font_name() -> String {
    "Microsoft YaHei".to_string()
}
fn default_rcas_sharpness() -> f64 {
    0.85
}
fn default_qcom_strength() -> f64 {
    5.0
}
fn default_saturation() -> i32 {
    5
}
fn default_contrast() -> i32 {
    2
}
fn default_volume() -> i32 {
    100
}
fn default_aspect_mode() -> String {
    "auto".to_string()
}
fn default_engine_name() -> String {
    "drba".to_string()
}
fn default_vsr_scale() -> f64 {
    1.3333333
}
fn default_gpu_backend() -> String {
    "auto".to_string()
}
fn default_gpu_device_id() -> i32 {
    -1
}
fn default_mpv_path() -> String {
    r"D:\mpv_PlayKit\mpv.exe".to_string()
}
fn default_quality() -> String {
    "best".to_string()
}
fn default_close_behavior() -> String {
    "ask".to_string()
}
fn default_platform() -> String {
    "huya".to_string()
}
fn default_home_tab() -> String {
    "discover".to_string()
}
fn default_discover_platforms() -> Vec<String> {
    vec![
        "huya".to_string(),
        "douyu".to_string(),
        "bilibili".to_string(),
    ]
}
fn default_proxy_mode() -> String {
    "direct".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DanmakuConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "default_area_ratio")]
    pub area_ratio: f64,
    #[serde(default = "default_duration")]
    pub duration: f64,
    #[serde(default = "default_max_active")]
    pub max_active: u32,
    #[serde(default = "default_true")]
    pub bold: bool,
    #[serde(default = "default_outline")]
    pub outline: f64,
    #[serde(default = "default_font_name")]
    pub font_name: String,
    #[serde(default)]
    pub block_keywords: Vec<String>,
}

impl Default for DanmakuConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            font_size: default_font_size(),
            opacity: default_opacity(),
            area_ratio: default_area_ratio(),
            duration: default_duration(),
            max_active: default_max_active(),
            bold: true,
            outline: default_outline(),
            font_name: default_font_name(),
            block_keywords: Vec::new(),
        }
    }
}

impl DanmakuConfig {
    pub fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(18, 64);
        self.opacity = self.opacity.clamp(0.10, 1.0);
        self.area_ratio = self.area_ratio.clamp(0.12, 0.90);
        self.duration = self.duration.clamp(5.0, 20.0);
        self.max_active = self.max_active.clamp(6, 60);
        self.outline = self.outline.clamp(0.0, 3.0);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualConfig {
    #[serde(default = "default_true")]
    pub cs_tune: bool,
    #[serde(default = "default_rcas_sharpness")]
    pub rcas_sharpness: f64,
    #[serde(default = "default_qcom_strength")]
    pub qcom_strength: f64,
    #[serde(default = "default_saturation")]
    pub saturation: i32,
    #[serde(default = "default_contrast")]
    pub contrast: i32,
    #[serde(default)]
    pub brightness: i32,
    #[serde(default = "default_volume")]
    pub volume: i32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_aspect_mode")]
    pub aspect_mode: String,
}

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            cs_tune: true,
            rcas_sharpness: default_rcas_sharpness(),
            qcom_strength: default_qcom_strength(),
            saturation: default_saturation(),
            contrast: default_contrast(),
            brightness: 0,
            volume: default_volume(),
            muted: false,
            aspect_mode: default_aspect_mode(),
        }
    }
}

impl VisualConfig {
    pub fn sanitize(&mut self) {
        self.rcas_sharpness = self.rcas_sharpness.clamp(0.0, 1.0);
        self.qcom_strength = self.qcom_strength.clamp(0.0, 10.0);
        self.saturation = self.saturation.clamp(-50, 50);
        self.contrast = self.contrast.clamp(-50, 50);
        self.brightness = self.brightness.clamp(-50, 50);
        self.volume = self.volume.clamp(0, 100);
        if !matches!(
            self.aspect_mode.as_str(),
            "auto" | "fill" | "stretch" | "16:9" | "4:3"
        ) {
            self.aspect_mode = "auto".to_string();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    #[serde(default = "default_engine_name")]
    pub engine: String,
    #[serde(default = "default_gpu_backend")]
    pub gpu_backend: String,
    #[serde(default = "default_gpu_device_id")]
    pub gpu_device_id: i32,
    #[serde(default = "default_true")]
    pub hud_lock: bool,
    #[serde(default = "default_true")]
    pub pre_clean_crosshair: bool,
    #[serde(default = "default_true")]
    pub odd_sharpness: bool,
    #[serde(default = "default_vsr_scale")]
    pub vsr_scale: f64,
    #[serde(default)]
    pub vsr_stack: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            engine: default_engine_name(),
            gpu_backend: default_gpu_backend(),
            gpu_device_id: default_gpu_device_id(),
            hud_lock: true,
            pre_clean_crosshair: true,
            odd_sharpness: true,
            vsr_scale: default_vsr_scale(),
            vsr_stack: false,
        }
    }
}

impl EngineConfig {
    pub fn sanitize(&mut self) {
        if !matches!(
            self.engine.as_str(),
            "drba" | "drba_lite" | "rife" | "mvt" | "svp" | "vsr" | "none"
        ) {
            self.engine = "drba".to_string();
        }
        if !matches!(
            self.gpu_backend.as_str(),
            "auto" | "trt" | "dml" | "vulkan" | "svp" | "mvt"
        ) {
            self.gpu_backend = "auto".to_string();
        }
        self.gpu_device_id = self.gpu_device_id.clamp(-1, 8);
        self.vsr_scale = self.vsr_scale.clamp(1.0, 2.0);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_mpv_path")]
    pub mpv_path: String,
    #[serde(default = "default_quality")]
    pub default_quality: String,
    #[serde(default = "default_close_behavior")]
    pub close_behavior: String,
    #[serde(default = "default_true")]
    pub mini_always_on_top: bool,
    #[serde(default = "default_true")]
    pub mini_lock_aspect: bool,
    #[serde(default = "default_platform")]
    pub default_platform: String,
    #[serde(default = "default_home_tab")]
    pub default_home_tab: String,
    #[serde(default = "default_discover_platforms")]
    pub discover_platforms: Vec<String>,
    #[serde(default = "default_proxy_mode")]
    pub proxy_mode: String,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default = "default_true")]
    pub auto_refresh_favorites: bool,
    #[serde(default)]
    pub bilibili_cookie: String,
    #[serde(default)]
    pub douyu_cookie: String,
    #[serde(default)]
    pub record_dir: String,
    #[serde(default)]
    pub ignored_update_version: String,
    #[serde(default)]
    pub setup_completed: bool,
    #[serde(default)]
    pub danmaku: DanmakuConfig,
    #[serde(default)]
    pub visual: VisualConfig,
    #[serde(default)]
    pub engine: EngineConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mpv_path: default_mpv_path(),
            default_quality: default_quality(),
            close_behavior: default_close_behavior(),
            mini_always_on_top: true,
            mini_lock_aspect: true,
            default_platform: default_platform(),
            default_home_tab: default_home_tab(),
            discover_platforms: default_discover_platforms(),
            proxy_mode: default_proxy_mode(),
            proxy_url: String::new(),
            auto_refresh_favorites: true,
            bilibili_cookie: String::new(),
            douyu_cookie: String::new(),
            record_dir: String::new(),
            ignored_update_version: String::new(),
            setup_completed: false,
            danmaku: DanmakuConfig::default(),
            visual: VisualConfig::default(),
            engine: EngineConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn sanitize(&mut self) {
        if !matches!(self.close_behavior.as_str(), "ask" | "minimize" | "exit") {
            self.close_behavior = "ask".to_string();
        }
        if !matches!(self.default_platform.as_str(), "huya" | "douyu" | "bilibili") {
            self.default_platform = "huya".to_string();
        }
        if !matches!(self.default_home_tab.as_str(), "favorites" | "discover") {
            self.default_home_tab = "favorites".to_string();
        }
        let mut cleaned_plats: Vec<String> = Vec::new();
        for p in &self.discover_platforms {
            let norm = p.trim().to_lowercase();
            if matches!(norm.as_str(), "huya" | "douyu" | "bilibili")
                && !cleaned_plats.contains(&norm)
            {
                cleaned_plats.push(norm);
            }
        }
        if cleaned_plats.is_empty() {
            cleaned_plats = default_discover_platforms();
        }
        self.discover_platforms = cleaned_plats;
        if !matches!(self.proxy_mode.as_str(), "direct" | "system" | "custom") {
            self.proxy_mode = default_proxy_mode();
        }
        self.proxy_url = self.proxy_url.trim().to_string();
        self.record_dir = self.record_dir.trim().to_string();
        self.danmaku.sanitize();
        self.visual.sanitize();
        self.engine.sanitize();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FavoriteRoom {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub room_id: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub streamer: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub added_at: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_info: Option<RoomInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityOption {
    pub code: String,
    pub label: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub requires_auth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamLineGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub qualities: Vec<QualityOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomInfo {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub room_id: String,
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub streamer: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub is_live: bool,
    #[serde(default)]
    pub viewer_count: i64,
    #[serde(default)]
    pub presenter_uid: Option<i64>,
    #[serde(default)]
    pub qualities: Vec<String>,
    #[serde(default)]
    pub stream_lines: Vec<StreamLineGroup>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerStartRequest {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub room_id: String,
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default)]
    pub hwnd: i64,
    #[serde(default)]
    pub engine: Option<EngineConfig>,
    #[serde(default)]
    pub visual: Option<VisualConfig>,
    #[serde(default)]
    pub danmaku: Option<DanmakuConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerReloadEngineRequest {
    pub engine: EngineConfig,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub hwnd: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PlayerVisualPatch {
    pub volume: Option<i32>,
    pub muted: Option<bool>,
    pub paused: Option<bool>,
    pub saturation: Option<i32>,
    pub contrast: Option<i32>,
    pub brightness: Option<i32>,
    pub rcas_sharpness: Option<f64>,
    pub qcom_strength: Option<f64>,
    pub aspect_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlayerTelemetry {
    pub state: String,
    #[serde(default = "default_platform")]
    pub platform: String,
    pub room_id: String,
    pub engine: String,
    #[serde(default)]
    pub gpu_backend: String,
    #[serde(default)]
    pub vsr_stacked: bool,
    pub quality: String,
    pub line_name: String,
    pub quality_label: String,
    pub src_fps: f64,
    pub out_fps: f64,
    pub display_fps: f64,
    pub width: i32,
    pub height: i32,
    pub bitrate_mbps: f64,
    pub dropped_frames: i64,
    pub decoder_dropped: i64,
    pub cache_sec: f64,
    pub avsync_ms: f64,
    pub video_codec: String,
    pub pixel_format: String,
    pub hwdec: String,
    pub colormatrix: String,
    pub audio_info: String,
    pub volume: i32,
    pub muted: bool,
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuAdapterInfo {
    pub index: u32,
    /// Windows 原生 IDXGIFactory1::EnumAdapters1(idx) 物理索引，供 DirectML 精准绑定显卡
    #[serde(default)]
    pub dxgi_index: u32,
    pub name: String,
    /// "nvidia" | "amd" | "intel" | "other"
    pub vendor: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub vram_mb: i64,
    pub shared_mem_mb: i64,
    pub is_discrete: bool,
    /// "high" | "mid" | "entry" | "igpu"
    pub tier: String,
    pub supports_cuda_trt: bool,
    pub supports_rtx_vsr: bool,
    pub supports_directml: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeCapabilities {
    pub mpv_found: bool,
    pub mpv_version: String,
    pub has_vapoursynth: bool,
    pub has_trt: bool,
    pub has_dml: bool,
    pub has_vulkan_rife: bool,
    pub has_svp: bool,
    pub has_mvtools: bool,
    pub has_drba_models: bool,
    pub has_drba_fp16_models: bool,
    pub has_rife_models: bool,
    pub trt_cache_count: usize,
    pub has_qcom_shader: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineAvailability {
    pub id: String,
    pub available: bool,
    pub recommended: bool,
    pub backend: String,
    pub backend_label: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheckItem {
    pub id: String,
    pub name: String,
    pub status: String,
    pub detail: String,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub gpu_name: String,
    pub gpu_vendor: String,
    pub gpu_tier: String,
    pub gpu_vram_mb: i64,
    pub gpu_index: u32,
    pub driver_version: String,
    pub display_hz: u32,
    pub gpus: Vec<GpuAdapterInfo>,
    pub mpv_path: String,
    pub mpv_found: bool,
    pub runtime: RuntimeCapabilities,
    pub active_backend: String,
    pub active_backend_label: String,
    pub recommended_engine: String,
    pub recommended_pack: String,
    pub available_engines: Vec<EngineAvailability>,
    pub detected_mpv_candidates: Vec<String>,
    pub checks: Vec<DoctorCheckItem>,
}

// ---------- 多平台分区发现（虎牙 / 斗鱼 / B站，按需拉取，零后台常驻开销） ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryItem {
    pub id: String,
    pub name: String,
    pub group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryGroup {
    pub id: String,
    pub name: String,
    pub items: Vec<CategoryItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverRoom {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub room_id: String,
    pub title: String,
    pub streamer: String,
    pub avatar: String,
    pub cover: String,
    pub category: String,
    pub category_id: String,
    pub viewer_count: i64,
    pub tag: String,
    pub bluray_rate: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverPage {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub category_id: String,
    pub page: u32,
    pub total_pages: u32,
    pub rooms: Vec<DiscoverRoom>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchRoomResult {
    pub platform: String,
    pub room_id: String,
    pub streamer: String,
    pub title: String,
    pub avatar: String,
    pub cover: String,
    pub category: String,
    pub is_live: bool,
    pub viewer_count: i64,
}
