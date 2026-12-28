export const APP_META = {
  name: "流帧直播 · Velo Live",
  version: "2.3.8",
  build: "2026.12.28",
  channel: "Stable · Windows x64",
  arch: "Tauri v2 · Pure Rust · Vue 3",
  githubRepo: "https://github.com/Nuanyouyou/Velo-Live",
  githubIssues: "https://github.com/Nuanyouyou/Velo-Live/issues",
} as const;

export type EngineType = "drba" | "drba_lite" | "rife" | "mvt" | "svp" | "vsr" | "none";
export type GpuBackendPref = "auto" | "trt" | "dml" | "vulkan" | "svp" | "mvt";
export type PlatformType = "huya" | "douyu" | "bilibili";

export const PLATFORM_LIST: Array<{
  id: PlatformType;
  name: string;
  short: string;
  color: string;
  hint: string;
}> = [
  { id: "huya", name: "虎牙直播", short: "虎牙", color: "#f59e0b", hint: "蓝光30M 原画" },
  { id: "douyu", name: "斗鱼直播", short: "斗鱼", color: "#f97316", hint: "原画1080P60" },
  { id: "bilibili", name: "B站直播", short: "B站", color: "#fb7299", hint: "FLV 低延迟" },
];

export const PLATFORM_META: Record<
  PlatformType,
  { id: PlatformType; name: string; short: string; color: string; hint: string }
> = {
  huya: PLATFORM_LIST[0],
  douyu: PLATFORM_LIST[1],
  bilibili: PLATFORM_LIST[2],
};

export function detectPlatformFromInput(
  raw: string,
  fallback: PlatformType = "huya"
): PlatformType {
  const low = raw.trim().toLowerCase();
  if (low.includes("douyu.com")) return "douyu";
  if (low.includes("bilibili.com") || low.includes("b23.tv")) return "bilibili";
  if (low.includes("huya.com")) return "huya";
  return fallback;
}
export type NavPage = "home" | "live" | "settings";
export type DrawerTab = "chat" | "danmaku" | "quality";
export type CloseBehavior = "ask" | "minimize" | "exit";
export type ProxyMode = "direct" | "system" | "custom";
export type AspectMode = "auto" | "fill" | "stretch" | "16:9" | "4:3";

export interface DanmakuConfig {
  enabled: boolean;
  font_size: number;
  opacity: number;
  area_ratio: number;
  duration: number;
  max_active: number;
  bold: boolean;
  outline: number;
  font_name: string;
  block_keywords: string[];
}

export interface VisualConfig {
  cs_tune: boolean;
  rcas_sharpness: number;
  qcom_strength: number;
  saturation: number;
  contrast: number;
  brightness: number;
  volume: number;
  muted: boolean;
  aspect_mode: AspectMode;
}

export interface EngineConfig {
  engine: EngineType;
  gpu_backend?: GpuBackendPref;
  gpu_device_id?: number;
  hud_lock: boolean;
  pre_clean_crosshair: boolean;
  odd_sharpness: boolean;
  vsr_scale: number;
  vsr_stack?: boolean;
}

export interface AppConfig {
  mpv_path: string;
  default_quality: string;
  close_behavior: CloseBehavior;
  mini_always_on_top: boolean;
  mini_lock_aspect: boolean;
  default_platform: PlatformType;
  default_home_tab: "favorites" | "discover";
  discover_platforms?: PlatformType[];
  proxy_mode?: ProxyMode;
  proxy_url?: string;
  auto_refresh_favorites: boolean;
  bilibili_cookie: string;
  douyu_cookie: string;
  record_dir?: string;
  ignored_update_version?: string;
  setup_completed?: boolean;
  danmaku: DanmakuConfig;
  visual: VisualConfig;
  engine: EngineConfig;
}

export interface BiliQrSession {
  qrcode_key: string;
  url: string;
  svg: string;
}

export interface BiliLoginUser {
  logged_in: boolean;
  uname: string;
  face: string;
  mid: number;
}

export interface BiliQrPollResult {
  status: "waiting" | "scanned" | "expired" | "confirmed";
  message: string;
  user?: BiliLoginUser | null;
}

export interface QualityOption {
  code: string;
  label: string;
  tier: string;
  requires_auth?: boolean;
}

export interface AuthDialogPayload {
  platform: PlatformType;
  quality_code: string;
  quality_label: string;
}

export interface StreamLineGroup {
  id: string;
  name: string;
  qualities: QualityOption[];
}

export interface RoomInfo {
  platform: PlatformType;
  room_id: string;
  url: string;
  title: string;
  streamer: string;
  avatar: string;
  cover: string;
  category: string;
  is_live: boolean;
  viewer_count: number;
  presenter_uid?: number | null;
  qualities: string[];
  stream_lines: StreamLineGroup[];
}

export interface FavoriteRoom {
  platform: PlatformType;
  room_id: string;
  alias: string;
  streamer: string;
  avatar: string;
  added_at: number;
  live_info?: RoomInfo | null;
}

export interface PlayerTelemetry {
  state: string;
  platform?: PlatformType;
  room_id: string;
  engine: EngineType | string;
  gpu_backend?: string;
  vsr_stacked?: boolean;
  quality: string;
  line_name: string;
  quality_label: string;
  src_fps: number;
  out_fps: number;
  display_fps: number;
  width: number;
  height: number;
  bitrate_mbps: number;
  dropped_frames: number;
  decoder_dropped: number;
  cache_sec: number;
  avsync_ms: number;
  video_codec: string;
  pixel_format: string;
  hwdec: string;
  colormatrix: string;
  audio_info: string;
  volume: number;
  muted: boolean;
  paused: boolean;
}

export interface ChatMessage {
  id: number;
  user: string;
  text: string;
  color: string;
  ts: number;
}

export interface GpuAdapterInfo {
  index: number;
  dxgi_index?: number;
  name: string;
  vendor: "nvidia" | "amd" | "intel" | "other";
  vendor_id: number;
  device_id: number;
  vram_mb: number;
  shared_mem_mb: number;
  is_discrete: boolean;
  tier: "high" | "mid" | "entry" | "igpu";
  supports_cuda_trt: boolean;
  supports_rtx_vsr: boolean;
  supports_directml: boolean;
}

export interface RuntimeCapabilities {
  mpv_found: boolean;
  mpv_version: string;
  has_vapoursynth: boolean;
  has_trt: boolean;
  has_dml: boolean;
  has_vulkan_rife: boolean;
  has_svp: boolean;
  has_mvtools: boolean;
  has_drba_models: boolean;
  has_drba_fp16_models: boolean;
  has_rife_models: boolean;
  trt_cache_count: number;
  has_qcom_shader: boolean;
}

export interface EngineAvailability {
  id: EngineType;
  available: boolean;
  recommended: boolean;
  backend: string;
  backend_label: string;
  reason: string;
}

export interface DoctorCheckItem {
  id: string;
  name: string;
  status: "ok" | "warn" | "error";
  detail: string;
  hint: string;
}

export interface DoctorReport {
  gpu_name: string;
  gpu_vendor: "nvidia" | "amd" | "intel" | "other";
  gpu_tier: "high" | "mid" | "entry" | "igpu";
  gpu_vram_mb: number;
  gpu_index: number;
  driver_version: string;
  display_hz: number;
  gpus: GpuAdapterInfo[];
  mpv_path: string;
  mpv_found: boolean;
  runtime: RuntimeCapabilities;
  active_backend: string;
  active_backend_label: string;
  recommended_engine: EngineType;
  recommended_pack: "standard_dml" | "vs_nv" | "no_vs";
  available_engines: EngineAvailability[];
  detected_mpv_candidates: string[];
  checks: DoctorCheckItem[];
}

export interface PackAssetFile {
  name: string;
  url: string;
  size_bytes: number;
}

export interface EnginePackInfo {
  id: "standard_dml" | "vs_nv" | "no_vs";
  name: string;
  subtitle: string;
  badge: string;
  size_mb: number;
  required_free_mb: number;
  supported_gpus: string[];
  features: string[];
  files: PackAssetFile[];
}

export interface ReleaseManifest {
  tag: string;
  source: string;
  packs: EnginePackInfo[];
}

export interface SetupScanResponse {
  doctor: DoctorReport;
  default_install_dir: string;
  default_drive_free_mb: number;
  setup_completed: boolean;
}

export interface InstallProgress {
  stage: "idle" | "downloading" | "extracting" | "verifying" | "done" | "error" | "cancelled";
  pack_id: string;
  target_dir: string;
  percent: number;
  downloaded_bytes: number;
  total_bytes: number;
  speed_mbps: number;
  current_file: string;
  file_index: number;
  file_count: number;
  message: string;
  error: string;
  mpv_path: string;
}

export interface BackendInfo {
  baseUrl: string;
  wsUrl: string;
  token: string;
  port: number;
}

export interface CategoryItem {
  id: string;
  name: string;
  group: string;
}

export interface CategoryGroup {
  id: string;
  name: string;
  items: CategoryItem[];
}

export interface DiscoverRoom {
  platform: PlatformType;
  room_id: string;
  title: string;
  streamer: string;
  avatar: string;
  cover: string;
  category: string;
  category_id: string;
  viewer_count: number;
  tag: string;
  bluray_rate: string;
}

export interface SearchRoomResult {
  platform: PlatformType;
  room_id: string;
  streamer: string;
  title: string;
  avatar: string;
  cover: string;
  category: string;
  is_live: boolean;
  viewer_count: number;
}

export interface DiscoverPage {
  platform: PlatformType;
  category_id: string;
  page: number;
  total_pages: number;
  rooms: DiscoverRoom[];
}

export const ENGINE_OPTIONS: Array<{
  id: EngineType;
  name: string;
  short: string;
  bestFor: string;
  summary: string;
  desc: string;
}> = [
  {
    id: "drba",
    name: "DRBA 清晰补帧",
    short: "DRBA 120",
    bestFor: "高阶 RTX 独显首选 · 画面最顺滑清晰",
    summary: "60→120帧全分辨率 AI 补帧，文字与准星边缘最清晰",
    desc: "把 60 帧直播实时补成 120 帧，在高速 FPS/MOBA 画面中消除拖影，同时用原生 AVX2 静态锁保护准星与界面文字不糊。推荐 NVIDIA RTX 3060 Ti / 4060 及以上独显（TensorRT）开启。",
  },
  {
    id: "drba_lite",
    name: "DRBA 轻量补帧",
    short: "DRBA 轻量",
    bestFor: "主流 A/I/N 独显 · 省卡稳帧 120fps",
    summary: "偶数帧 100% 原画无损，奇数 AI 帧 720p 混合稳帧",
    desc: "采用混合全分辨率管线：保留 100% 原生 1080p 偶数帧与静态文字锁，奇数 AI 插值帧在 TensorRT 下以 720p 高速推理（吞吐比满血版高 33%）、DirectML 下按显卡档位自适应缩放。非常适合主流 RTX/AMD/Intel 独显或边玩游戏边看直播。",
  },
  {
    id: "rife",
    name: "RIFE v4.6 补帧",
    short: "RIFE 120",
    bestFor: "动画 / 电影 / 慢节奏直播 · 200+fps 余裕",
    summary: "经典柔和 AI 补帧，动态过渡更圆润不冻屏",
    desc: "经典 RIFE v4.6 AI 补帧模型，镜头平移和大动态场景过渡柔和自然；采用 100% 原生 1080p 偶数帧 + 810p/720p 奇数 AI 帧混合高画质管线，兼顾清晰度与 200+ fps 高帧率余裕。",
  },
  {
    id: "mvt",
    name: "MVTools 高精光流",
    short: "MVT 120",
    bestFor: "GTX 1650 / 入门独显 / 核显首选",
    summary: "100% 原生 1080p 逐像素 FlowFPS 光流，零显卡占用",
    desc: "升级版 MVT_MQ 逐像素 FlowFPS 半像素光流 + 静态原画文字锁，大幅减少旧版块状撕裂，无需 AI 显存与 Tensor Core，100% 保留原生 1080p 清晰度且轻松稳跑 120 帧。推荐 GTX 1650/1050Ti、RX 6400/6500XT、核显轻薄本使用。",
  },
  {
    id: "svp",
    name: "SVPflow 光流补帧",
    short: "SVP 120",
    bestFor: "进阶玩家可选",
    summary: "经典传统光流补帧（需自行安装 SVP 插件）",
    desc: "经典 SVP OpenCL 实时光流补帧方案，适合已自行安装 svpflow 插件的进阶玩家使用。",
  },
  {
    id: "vsr",
    name: "NVIDIA RTX VSR 超分",
    short: "RTX VSR",
    bestFor: "RTX 显卡专属 · 只提画质不补帧",
    summary: "保持原帧率，需先在 NVIDIA App 开启「超分辨率」",
    desc: "不增加帧率（保持 60 帧），利用 NVIDIA RTX 显卡消除低码率直播的马赛克与模糊感，延迟极低且风扇安静。使用前提：需先打开「NVIDIA App → 系统 → 视频 → RTX 视频增强」开启「超分辨率」（或在 NVIDIA 控制面板 → 调整视频图像设置中开启），清晰度档位（低/中/高）亦在驱动内调节，播放时状态变为「已激活」即生效。",
  },
  {
    id: "none",
    name: "原画直出（关闭补帧）",
    short: "原画直出",
    bestFor: "省电静音 / 纯聚合看直播",
    summary: "不补帧、不超分，最低占用直接看原始直播",
    desc: "关闭所有补帧与超分算法，直接使用显卡原生硬解播放原始画面，功耗最低、发热最小，适合只想当作纯净聚合直播客户端使用。",
  },
];

export const GPU_BACKEND_OPTIONS: Array<{
  id: GpuBackendPref;
  label: string;
  desc: string;
}> = [
  { id: "auto", label: "自动匹配（推荐）", desc: "N 卡优先 TensorRT，A/I 卡自动切换 DirectML，核显自动适配" },
  { id: "trt", label: "NVIDIA TensorRT", desc: "N 卡 FP16 最高效率与清晰度（需 vsNV 满血包）" },
  { id: "dml", label: "DirectML GPU", desc: "AMD / Intel / NVIDIA 全显卡免编译通用 GPU 推理" },
  { id: "vulkan", label: "Vulkan ncnn", desc: "跨显卡 Vulkan RIFE（需安装 rife 插件）" },
  { id: "mvt", label: "MVTools CPU", desc: "纯 CPU 通用光流，不占用显卡算力" },
];

export const ASPECT_OPTIONS: Array<{
  id: AspectMode;
  short: string;
  label: string;
  desc: string;
}> = [
  { id: "auto", short: "自动比例", label: "自动（原始比例）", desc: "保持源画面比例，不变形不裁切" },
  { id: "fill", short: "填充铺满", label: "填充（等比铺满）", desc: "等比放大铺满画面，无黑边不变形" },
  { id: "stretch", short: "拉伸铺满", label: "拉伸（强制铺满）", desc: "拉伸填满整个窗口或屏幕" },
  { id: "16:9", short: "16:9", label: "强制 16:9", desc: "按标准 16:9 宽屏比例显示" },
  { id: "4:3", short: "4:3", label: "强制 4:3", desc: "按经典 4:3 比例显示" },
];

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  tag: string;
  published_at: string;
  release_url: string;
  asset_name: string;
  download_url: string;
  size_bytes: number;
  notes: string;
  source: string;
}

export interface UpdateDownloadProgress {
  stage: "idle" | "probing" | "downloading" | "ready" | "installing" | "error" | "cancelled";
  version: string;
  percent: number;
  downloaded_bytes: number;
  total_bytes: number;
  speed_mbps: number;
  node_name: string;
  file_path: string;
  message: string;
  error: string;
}
