//! 流帧 Velo 纯 Rust 内置引擎（Axum HTTP + WebSocket + 零拷贝 FLV 流中继 + MPV 控制器）。
//! 完全内嵌在 Velo.exe 进程中，零 Python 依赖、冷启动 < 50ms。

pub mod bilibili;
pub mod doctor;
pub mod douyu;
pub mod hardware;
pub mod huya;
pub mod installer;
pub mod models;
pub mod mpv;
pub mod relay;
pub mod store;
pub mod tars;
pub mod updater;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::ws::{Message as WsMsg, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch};
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

use self::installer::{InstallRequest, InstallerManager, LinkMpvRequest};
use self::models::{
    AppConfig, DanmakuConfig, EngineConfig, FavoriteRoom, PlayerReloadEngineRequest,
    PlayerStartRequest, PlayerTelemetry, PlayerVisualPatch, RoomInfo, VisualConfig,
};
use self::mpv::MpvController;
use self::relay::{RelaySession, RelayUpstream, StreamRelayHub};
use self::store::LocalStore;
use self::updater::{StartUpdateDownloadRequest, UpdateManager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendInfo {
    pub base_url: String,
    pub ws_url: String,
    pub token: String,
    pub port: u16,
}

struct SessionRuntime {
    state: String,
    room_id: String,
    platform: String,
    quality: String,
    hwnd: i64,
    current_room_info: Option<RoomInfo>,
    relay_token: Option<String>,
    relay_session: Option<Arc<RelaySession>>,
    engine_cfg: EngineConfig,
    visual_cfg: VisualConfig,
    danmaku_cfg: DanmakuConfig,
    dm_stop_tx: Option<watch::Sender<bool>>,
    monitor_stop_tx: Option<watch::Sender<bool>>,
    recording_path: Option<String>,
}

struct HttpClientPool {
    http: Client,
    stream_http: Client,
    relaxed_stream_http: Client,
}

impl HttpClientPool {
    fn from_proxy(proxy_mode: &str, proxy_url: &str) -> Self {
        Self {
            http: huya::build_http_client_with_proxy(proxy_mode, proxy_url),
            stream_http: huya::build_stream_client_with_proxy(proxy_mode, proxy_url),
            relaxed_stream_http: huya::build_relaxed_stream_client_with_proxy(proxy_mode, proxy_url),
        }
    }
}

struct EngineContext {
    port: u16,
    token: String,
    http_pool: RwLock<HttpClientPool>,
    store: LocalStore,
    relay: StreamRelayHub,
    mpv: MpvController,
    installer: Arc<InstallerManager>,
    updater: Arc<UpdateManager>,
    ws_tx: broadcast::Sender<String>,
    dm_seq: AtomicU64,
    session: Mutex<SessionRuntime>,
}

fn detect_platform_and_room(platform_hint: &str, raw_input: &str) -> (String, String) {
    let low = raw_input.trim().to_lowercase();
    let platform = if low.contains("douyu.com") {
        "douyu".to_string()
    } else if low.contains("bilibili.com") || low.contains("b23.tv") {
        "bilibili".to_string()
    } else if low.contains("huya.com") {
        "huya".to_string()
    } else {
        match platform_hint.trim().to_lowercase().as_str() {
            "douyu" => "douyu".to_string(),
            "bilibili" => "bilibili".to_string(),
            _ => "huya".to_string(),
        }
    };
    let room_id = match platform.as_str() {
        "douyu" => douyu::normalize_room(raw_input).0,
        "bilibili" => bilibili::normalize_room(raw_input).0,
        _ => huya::normalize_room(raw_input).0,
    };
    (platform, room_id)
}

fn platform_label(platform: &str) -> &'static str {
    match platform {
        "douyu" => "斗鱼",
        "bilibili" => "B站",
        _ => "虎牙",
    }
}

struct ResolvedAnyStream {
    info: RoomInfo,
    upstream: RelayUpstream,
    chosen_quality: String,
    qualities: Vec<String>,
    stream_lines: Vec<models::StreamLineGroup>,
    warning: Option<String>,
}

async fn resolve_platform_stream(
    http: &Client,
    probe_http: &Client,
    platform: &str,
    room_id: &str,
    quality: &str,
    bili_cookie: &str,
    douyu_cookie: &str,
) -> Result<ResolvedAnyStream, String> {
    match platform {
        "douyu" => {
            let r = douyu::resolve_stream(http, room_id, quality, douyu_cookie).await?;
            Ok(ResolvedAnyStream {
                info: r.info,
                upstream: RelayUpstream::douyu(r.chosen_url),
                chosen_quality: r.chosen_quality,
                qualities: r.qualities,
                stream_lines: r.stream_lines,
                warning: r.warning,
            })
        }
        "bilibili" => {
            let r = bilibili::resolve_stream(http, room_id, quality, bili_cookie).await?;
            Ok(ResolvedAnyStream {
                info: r.info,
                upstream: RelayUpstream::bilibili(r.chosen_url, r.cookie_header),
                chosen_quality: r.chosen_quality,
                qualities: r.qualities,
                stream_lines: r.stream_lines,
                warning: None,
            })
        }
        _ => {
            let r = huya::resolve_stream(http, probe_http, room_id, quality).await?;
            Ok(ResolvedAnyStream {
                info: r.info,
                upstream: RelayUpstream::huya(r.chosen_url),
                chosen_quality: r.chosen_quality,
                qualities: r.qualities,
                stream_lines: r.stream_lines,
                warning: None,
            })
        }
    }
}

impl EngineContext {
    fn http(&self) -> Client {
        self.http_pool
            .read()
            .map(|p| p.http.clone())
            .unwrap_or_else(|_| huya::build_http_client())
    }

    fn stream_http(&self) -> Client {
        self.http_pool
            .read()
            .map(|p| p.stream_http.clone())
            .unwrap_or_else(|_| huya::build_stream_client())
    }

    fn relaxed_stream_http(&self) -> Client {
        self.http_pool
            .read()
            .map(|p| p.relaxed_stream_http.clone())
            .unwrap_or_else(|_| huya::build_relaxed_stream_client())
    }

    fn reload_http_clients(&self, cfg: &AppConfig) {
        let next = HttpClientPool::from_proxy(&cfg.proxy_mode, &cfg.proxy_url);
        if let Ok(mut guard) = self.http_pool.write() {
            *guard = next;
        }
    }

    fn emit(&self, event_type: &str, data: Value) {
        let msg = json!({ "type": event_type, "data": data }).to_string();
        let _ = self.ws_tx.send(msg);
    }

    fn set_state_and_emit(&self, state: &str, message: &str) {
        let payload = {
            let Ok(mut s) = self.session.lock() else {
                return;
            };
            s.state = state.to_string();
            json!({
                "state": s.state,
                "room_id": s.room_id,
                "engine": s.engine_cfg.engine,
                "quality": s.quality,
                "message": message,
            })
        };
        self.emit("player.state", payload);
    }

    fn handle_incoming_danmaku(self: &Arc<Self>, nick: String, text: String, ass_bgr: String, web_rgb: String) {
        let dm_cfg = match self.session.lock() {
            Ok(s) => s.danmaku_cfg.clone(),
            Err(_) => return,
        };
        if !dm_cfg.block_keywords.is_empty() {
            let low = text.to_lowercase();
            for kw in &dm_cfg.block_keywords {
                let k = kw.trim().to_lowercase();
                if !k.is_empty() && low.contains(&k) {
                    return;
                }
            }
        }
        if dm_cfg.enabled {
            if let Some(ipc) = self.mpv.ipc() {
                let text_c = text.clone();
                let bgr_c = ass_bgr.clone();
                tokio::task::spawn_blocking(move || {
                    let _ = ipc.send_danmaku(&text_c, &bgr_c);
                });
            }
        }

        let id = self.dm_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let user = if nick.is_empty() {
            "观众".to_string()
        } else {
            nick
        };
        self.emit(
            "danmaku.message",
            json!({
                "id": id,
                "user": user,
                "text": text,
                "color": web_rgb,
                "ts": ts,
            }),
        );
    }

    fn stop_all(&self, emit_idle: bool) {
        let (dm_tx, mon_tx, relay_tok) = {
            let Ok(mut s) = self.session.lock() else {
                return;
            };
            let dm = s.dm_stop_tx.take();
            let mon = s.monitor_stop_tx.take();
            let tok = s.relay_token.take();
            s.relay_session = None;
            s.recording_path = None;
            s.room_id.clear();
            (dm, mon, tok)
        };
        if let Some(tx) = dm_tx {
            let _ = tx.send(true);
        }
        if let Some(tx) = mon_tx {
            let _ = tx.send(true);
        }
        self.mpv.stop();
        self.relay.close_session(relay_tok.as_deref());
        if emit_idle {
            self.set_state_and_emit("idle", "");
        }
    }

    fn start_danmaku_task(
        self: &Arc<Self>,
        platform: String,
        room_id: String,
        presenter_uid: Option<i64>,
    ) {
        let (stop_tx, stop_rx) = watch::channel(false);
        if let Ok(mut s) = self.session.lock() {
            if let Some(prev) = s.dm_stop_tx.replace(stop_tx) {
                let _ = prev.send(true);
            }
        }
        let ctx = Arc::clone(self);
        let client = self.http();
        let bili_cookie = self.store.get_config().bilibili_cookie;
        tokio::spawn(async move {
            let ctx_dm = Arc::clone(&ctx);
            let ctx_st = Arc::clone(&ctx);
            match platform.as_str() {
                "douyu" => {
                    douyu::run_danmaku_loop(
                        room_id,
                        stop_rx,
                        move |nick, text, bgr, rgb| {
                            ctx_dm.handle_incoming_danmaku(nick, text, bgr, rgb);
                        },
                        move |msg| {
                            ctx_st.emit("danmaku.status", json!({ "message": msg }));
                        },
                    )
                    .await;
                }
                "bilibili" => {
                    bilibili::run_danmaku_loop(
                        client,
                        room_id,
                        bili_cookie,
                        stop_rx,
                        move |nick, text, bgr, rgb| {
                            ctx_dm.handle_incoming_danmaku(nick, text, bgr, rgb);
                        },
                        move |msg| {
                            ctx_st.emit("danmaku.status", json!({ "message": msg }));
                        },
                    )
                    .await;
                }
                _ => {
                    huya::run_danmaku_loop(
                        client,
                        room_id,
                        presenter_uid,
                        stop_rx,
                        move |nick, text, bgr, rgb| {
                            ctx_dm.handle_incoming_danmaku(nick, text, bgr, rgb);
                        },
                        move |msg| {
                            ctx_st.emit("danmaku.status", json!({ "message": msg }));
                        },
                    )
                    .await;
                }
            }
        });
    }

    fn start_monitor_task(self: &Arc<Self>) {
        let (stop_tx, stop_rx) = watch::channel(false);
        if let Ok(mut s) = self.session.lock() {
            if let Some(prev) = s.monitor_stop_tx.replace(stop_tx) {
                let _ = prev.send(true);
            }
        }
        let ctx = Arc::clone(self);
        std::thread::spawn(move || {
            let mut last_tel = Instant::now() - Duration::from_secs(2);
            let mut prev_sample: Option<(Instant, i64, String, String, bool)> = None;
            let mut smooth_drop_rate: Option<f64> = None;

            while !*stop_rx.borrow() {
                if ctx.mpv.is_running() {
                    for act in ctx.mpv.poll_shortcuts() {
                        ctx.emit("player.shortcut", json!({ "action": act }));
                    }
                    if last_tel.elapsed() >= Duration::from_secs(1) {
                        let now = Instant::now();
                        last_tel = now;
                        if let Some(raw) = ctx.mpv.read_telemetry() {
                            let need_playing = ctx
                                .session
                                .lock()
                                .map(|s| {
                                    raw.out_fps > 1.0
                                        && matches!(
                                            s.state.as_str(),
                                            "starting" | "compiling_trt" | "resolving"
                                        )
                                })
                                .unwrap_or(false);
                            if need_playing {
                                ctx.set_state_and_emit("playing", "");
                            }

                            let tel = if let Ok(s) = ctx.session.lock() {
                                let active_backend = ctx.mpv.active_backend();
                                let vsr_stacked = ctx.mpv.vsr_stacked();
                                let engine_name = s.engine_cfg.engine.clone();
                                let total_drops =
                                    raw.dropped_frames.max(0) + raw.decoder_dropped.max(0);

                                // 计算真实有效输出帧率：扣除每秒渲染/解码丢帧，避免算力不足卡顿时仍虚标 120fps
                                let drop_rate = if raw.paused || raw.out_fps <= 1.0 {
                                    prev_sample = None;
                                    smooth_drop_rate = None;
                                    0.0
                                } else if let Some((
                                    prev_t,
                                    prev_drops,
                                    ref prev_eng,
                                    ref prev_be,
                                    prev_vsr,
                                )) = prev_sample
                                {
                                    let dt = now.duration_since(prev_t).as_secs_f64();
                                    let same_pipe = *prev_eng == engine_name
                                        && *prev_be == active_backend
                                        && prev_vsr == vsr_stacked;
                                    if same_pipe && total_drops >= prev_drops && dt >= 0.4 {
                                        let inst = (total_drops - prev_drops) as f64 / dt;
                                        let blended = match smooth_drop_rate {
                                            Some(prev_r) => prev_r * 0.35 + inst * 0.65,
                                            None => inst,
                                        };
                                        smooth_drop_rate = Some(blended);
                                        // 过滤 1.5fps 以内的偶发单帧波动，保持稳态 120.0fps 不乱抖
                                        if blended <= 1.5 && inst <= 1.5 {
                                            0.0
                                        } else {
                                            blended
                                        }
                                    } else {
                                        smooth_drop_rate = None;
                                        0.0
                                    }
                                } else {
                                    0.0
                                };
                                if !raw.paused && raw.out_fps > 1.0 {
                                    prev_sample = Some((
                                        now,
                                        total_drops,
                                        engine_name.clone(),
                                        active_backend.clone(),
                                        vsr_stacked,
                                    ));
                                }

                                let effective_out_fps = if raw.out_fps > 1.0 {
                                    ((raw.out_fps - drop_rate).clamp(0.0, raw.out_fps) * 10.0)
                                        .round()
                                        / 10.0
                                } else {
                                    raw.out_fps
                                };

                                // 校正 FLV 容器头虚标 60fps 的 30fps 实拍/户外流：
                                // 高刷屏下 2x 补帧管线正常工作（输出 yuv420p 或已叠加 VSR）且滤镜标称输出为 ~60fps 时，
                                // 说明真实源帧率为 ~30fps（已被 2x 补帧到 60fps），校正显示为 30→60fps 而非误导性的 60→60fps。
                                let is_2x_interp = matches!(
                                    engine_name.as_str(),
                                    "drba" | "drba_lite" | "rife" | "mvt" | "svp"
                                ) && active_backend != "none";
                                let vs_confirmed =
                                    raw.out_pixel_format.eq_ignore_ascii_case("yuv420p")
                                        || vsr_stacked;
                                let display_src_fps = if is_2x_interp
                                    && vs_confirmed
                                    && (raw.display_fps > 75.0 || raw.display_fps == 0.0)
                                    && raw.height >= 240
                                    && raw.src_fps >= 48.0
                                    && raw.out_fps >= 42.0
                                    && raw.out_fps <= 72.0
                                {
                                    ((raw.out_fps / 2.0) * 10.0).round() / 10.0
                                } else {
                                    raw.src_fps
                                };

                                let bitrate = s
                                    .relay_session
                                    .as_ref()
                                    .map(|r| r.get_bitrate_mbps())
                                    .unwrap_or(0.0);
                                let mut line_name = String::new();
                                let mut quality_label = s.quality.clone();
                                if let Some(ref info) = s.current_room_info {
                                    'outer: for line in &info.stream_lines {
                                        for q in &line.qualities {
                                            if q.code == s.quality {
                                                line_name = line.name.clone();
                                                quality_label = q.label.clone();
                                                break 'outer;
                                            }
                                        }
                                    }
                                }
                                Some(PlayerTelemetry {
                                    state: s.state.clone(),
                                    platform: s.platform.clone(),
                                    room_id: s.room_id.clone(),
                                    engine: engine_name,
                                    gpu_backend: active_backend,
                                    vsr_stacked,
                                    quality: s.quality.clone(),
                                    line_name,
                                    quality_label,
                                    src_fps: display_src_fps,
                                    out_fps: effective_out_fps,
                                    display_fps: raw.display_fps,
                                    width: raw.width,
                                    height: raw.height,
                                    bitrate_mbps: bitrate,
                                    dropped_frames: raw.dropped_frames,
                                    decoder_dropped: raw.decoder_dropped,
                                    cache_sec: raw.cache_sec,
                                    avsync_ms: raw.avsync_ms,
                                    video_codec: raw.video_codec,
                                    pixel_format: raw.pixel_format,
                                    hwdec: raw.hwdec,
                                    colormatrix: raw.colormatrix,
                                    audio_info: raw.audio_info,
                                    volume: raw.volume,
                                    muted: raw.muted,
                                    paused: raw.paused,
                                })
                            } else {
                                None
                            };

                            if let Some(t) = tel {
                                if let Ok(val) = serde_json::to_value(t) {
                                    ctx.emit("player.telemetry", val);
                                }
                            }
                        }
                    }
                } else {
                    prev_sample = None;
                    smooth_drop_rate = None;
                }
                std::thread::sleep(Duration::from_millis(110));
            }
        });
    }

    fn start_mpv_from_session(&self, relay_url: &str) -> Result<(), String> {
        let (mpv_path, room_id, hwnd, eng, vis, dm) = {
            let s = self
                .session
                .lock()
                .map_err(|_| "内部状态锁定失败".to_string())?;
            (
                PathBuf::from(self.store.get_config().mpv_path),
                s.room_id.clone(),
                s.hwnd,
                s.engine_cfg.clone(),
                s.visual_cfg.clone(),
                s.danmaku_cfg.clone(),
            )
        };

        // 实时探测本机主显卡 + 显示器刷新率 + 当前 MPV 插件矩阵，自动路由 TensorRT / DirectML / Vulkan / MVTools / SVP / RTX VSR
        let gpus = hardware::enumerate_gpus();
        let primary_gpu = hardware::pick_primary_gpu(&gpus);
        let gpu_tier = primary_gpu
            .as_ref()
            .map(|g| g.tier.as_str())
            .unwrap_or("igpu");
        let display_hz = hardware::detect_display_refresh_hz();
        let runtime = hardware::probe_runtime_capabilities(&mpv_path);
        let (mut resolved_backend, gpu_dev_id) = hardware::resolve_effective_backend(
            primary_gpu.as_ref(),
            &runtime,
            &eng.engine,
            &eng.gpu_backend,
            eng.gpu_device_id,
        );

        let supports_rtx_vsr = primary_gpu
            .as_ref()
            .map(|g| g.supports_rtx_vsr)
            .unwrap_or(false);

        // 非 RTX 显卡误选 RTX VSR 时安全回退为原画直出，防止 MPV 启动失败
        if eng.engine == "vsr" && !supports_rtx_vsr {
            resolved_backend = "none".to_string();
        }

        if matches!(
            eng.engine.as_str(),
            "drba" | "drba_lite" | "rife" | "mvt" | "svp"
        ) && resolved_backend != "none"
        {
            let stack_suffix = if eng.vsr_stack && supports_rtx_vsr {
                " + RTX VSR 超分"
            } else {
                ""
            };
            let base_msg = match resolved_backend.as_str() {
                "trt" if runtime.trt_cache_count == 0 => {
                    "正在启动 TensorRT 补帧引擎（首次运行需编译显卡专属缓存）"
                }
                "trt" => "正在启动 NVIDIA TensorRT 120fps 补帧引擎",
                "dml" => "正在启动 DirectML GPU 跨显卡补帧引擎",
                "vulkan" => "正在启动 Vulkan GPU 补帧引擎",
                "svp" => "正在启动 SVPflow 光流补帧引擎",
                "mvt" => "正在启动 MVTools 通用光流补帧引擎",
                _ => "正在启动 MPV 播放核心",
            };
            let status_msg = format!("{base_msg}{stack_suffix}...");
            self.set_state_and_emit("compiling_trt", &status_msg);
        } else {
            self.set_state_and_emit("starting", "正在启动 MPV 播放核心...");
        }

        if let Err(err) = self.mpv.start(
            &mpv_path,
            &self.store.assets,
            relay_url,
            &room_id,
            hwnd,
            &eng,
            &resolved_backend,
            gpu_dev_id,
            gpu_tier,
            display_hz,
            supports_rtx_vsr,
            &vis,
            &dm,
        ) {
            self.set_state_and_emit("error", &err);
            return Err(err);
        }
        Ok(())
    }
}

pub struct EmbeddedBackendState {
    pub info: BackendInfo,
    ctx: Arc<EngineContext>,
}

impl EmbeddedBackendState {
    pub fn start() -> Self {
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("绑定 127.0.0.1 临时端口失败");
        std_listener
            .set_nonblocking(true)
            .expect("设置非阻塞监听器失败");
        let port = std_listener.local_addr().map(|a| a.port()).unwrap_or(18765);
        let token = Uuid::new_v4().simple().to_string();

        let store = LocalStore::new();
        let init_cfg = store.get_config();
        let (ws_tx, _) = broadcast::channel::<String>(512);

        let init_pool = HttpClientPool::from_proxy(&init_cfg.proxy_mode, &init_cfg.proxy_url);
        let ctx = Arc::new(EngineContext {
            port,
            token: token.clone(),
            http_pool: RwLock::new(init_pool),
            store,
            relay: StreamRelayHub::new(),
            mpv: MpvController::new(),
            installer: Arc::new(InstallerManager::new()),
            updater: Arc::new(UpdateManager::new()),
            ws_tx,
            dm_seq: AtomicU64::new(0),
            session: Mutex::new(SessionRuntime {
                state: "idle".to_string(),
                room_id: String::new(),
                platform: "huya".to_string(),
                quality: "best".to_string(),
                hwnd: 0,
                current_room_info: None,
                relay_token: None,
                relay_session: None,
                engine_cfg: init_cfg.engine,
                visual_cfg: init_cfg.visual,
                danmaku_cfg: init_cfg.danmaku,
                dm_stop_tx: None,
                monitor_stop_tx: None,
                recording_path: None,
            }),
        });

        let server_ctx = Arc::clone(&ctx);
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("创建 Rust 异步引擎运行时失败");
            rt.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(std_listener)
                    .expect("转换 Tokio TcpListener 失败");
                let router = build_router(server_ctx);
                let _ = axum::serve(
                    listener,
                    router.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await;
            });
        });

        Self {
            info: BackendInfo {
                base_url: format!("http://127.0.0.1:{port}"),
                ws_url: format!("ws://127.0.0.1:{port}/ws/events?token={token}"),
                token,
                port,
            },
            ctx,
        }
    }

    pub fn shutdown(&self) {
        self.ctx.stop_all(false);
        self.ctx.relay.shutdown_all();
        self.ctx.mpv.shutdown_force();
    }
}

#[tauri::command]
pub fn get_backend_info(state: tauri::State<'_, EmbeddedBackendState>) -> BackendInfo {
    state.info.clone()
}

// ---------- Axum 路由与中间件 ----------

fn json_err(status: StatusCode, detail: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": detail.into() }))).into_response()
}

async fn auth_middleware(
    State(ctx): State<Arc<EngineContext>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let method = req.method();
    if method == axum::http::Method::OPTIONS
        || path == "/api/health"
        || path == "/ws/events"
        || path.starts_with("/stream/")
    {
        return next.run(req).await;
    }

    if !ctx.token.is_empty() {
        let expected = format!("Bearer {}", ctx.token);
        let auth = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if auth != expected {
            return json_err(StatusCode::UNAUTHORIZED, "Unauthorized");
        }
    }
    next.run(req).await
}

fn build_router(ctx: Arc<EngineContext>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/api/health", get(api_health))
        .route("/api/config", get(api_get_config).put(api_put_config))
        .route("/api/network/test-proxy", post(api_test_proxy))
        .route("/api/env/doctor", get(api_doctor))
        .route("/api/setup/scan", get(api_setup_scan))
        .route("/api/setup/releases", get(api_setup_releases))
        .route("/api/setup/disk-space", get(api_setup_disk_space))
        .route("/api/setup/status", get(api_setup_status))
        .route("/api/setup/install", post(api_setup_install))
        .route("/api/setup/cancel", post(api_setup_cancel))
        .route("/api/setup/link", post(api_setup_link))
        .route("/api/update/check", get(api_update_check))
        .route("/api/update/download", post(api_update_download))
        .route("/api/update/status", get(api_update_status))
        .route("/api/update/cancel", post(api_update_cancel))
        .route("/api/update/install", post(api_update_install))
        .route("/api/auth/bilibili/status", get(api_bili_auth_status))
        .route("/api/auth/bilibili/qr", get(api_bili_qr_generate))
        .route("/api/auth/bilibili/poll", get(api_bili_qr_poll))
        .route("/api/auth/bilibili/logout", post(api_bili_logout))
        .route("/api/rooms/:platform/:room_id", get(api_get_room_info))
        .route("/api/discover/categories", get(api_discover_categories))
        .route("/api/discover/rooms", get(api_discover_rooms))
        .route("/api/search", get(api_search_rooms))
        .route("/api/recording/default-dir", get(api_recording_default_dir))
        .route("/api/favorites", get(api_list_favorites).post(api_add_favorite))
        .route(
            "/api/favorites/:platform/:room_id",
            delete(api_delete_favorite),
        )
        .route("/api/player/status", get(api_player_status))
        .route("/api/player/start", post(api_player_start))
        .route("/api/player/stop", post(api_player_stop))
        .route("/api/player/record", post(api_player_toggle_record))
        .route("/api/player/engine", post(api_player_reload_engine))
        .route("/api/player/danmaku", patch(api_patch_danmaku))
        .route("/api/player/danmaku/clear", post(api_clear_danmaku))
        .route("/api/player/danmaku/local", post(api_send_local_danmaku))
        .route("/api/player/visual", patch(api_patch_visual))
        .route("/stream/:file", get(stream_relay_handler))
        .route("/ws/events", get(ws_events_handler))
        .layer(middleware::from_fn_with_state(Arc::clone(&ctx), auth_middleware))
        .layer(cors)
        .with_state(ctx)
}

async fn api_health(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "version": updater::CURRENT_PC_VERSION,
        "engine": "rust-native",
        "relay_port": ctx.port,
    }))
}

#[derive(Deserialize)]
struct InstallUpdateRequest {
    file_path: String,
}

async fn api_update_check(State(ctx): State<Arc<EngineContext>>) -> Response {
    let http = ctx.http();
    match updater::check_latest_pc_update(&http, updater::CURRENT_PC_VERSION).await {
        Ok(info) => Json(info).into_response(),
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

async fn api_update_download(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<StartUpdateDownloadRequest>,
) -> Response {
    let http = ctx.http();
    match ctx.updater.start_download(http, req) {
        Ok(prog) => Json(prog).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_update_status(State(ctx): State<Arc<EngineContext>>) -> Json<updater::UpdateDownloadProgress> {
    Json(ctx.updater.get_progress())
}

async fn api_update_cancel(State(ctx): State<Arc<EngineContext>>) -> Json<updater::UpdateDownloadProgress> {
    ctx.updater.cancel();
    Json(ctx.updater.get_progress())
}

async fn api_update_install(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<InstallUpdateRequest>,
) -> Response {
    match ctx.updater.launch_installer(&req.file_path) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_get_config(State(ctx): State<Arc<EngineContext>>) -> Json<AppConfig> {
    Json(ctx.store.get_config())
}

async fn api_put_config(
    State(ctx): State<Arc<EngineContext>>,
    Json(cfg): Json<AppConfig>,
) -> Json<AppConfig> {
    let prev = ctx.store.get_config();
    let saved = ctx.store.save_config(cfg);
    if prev.proxy_mode != saved.proxy_mode || prev.proxy_url != saved.proxy_url {
        ctx.reload_http_clients(&saved);
    }
    let dm = saved.danmaku.clone();
    if let Ok(mut s) = ctx.session.lock() {
        s.danmaku_cfg = dm.clone();
    }
    let ctx_c = Arc::clone(&ctx);
    tokio::task::spawn_blocking(move || {
        ctx_c.mpv.apply_danmaku_config(&dm);
    });
    Json(saved)
}

#[derive(Deserialize)]
struct ProxyTestRequest {
    proxy_mode: String,
    #[serde(default)]
    proxy_url: String,
}

async fn api_test_proxy(Json(req): Json<ProxyTestRequest>) -> Response {
    let mode = req.proxy_mode.trim().to_lowercase();
    let raw_url = req.proxy_url.trim().to_string();
    if mode == "custom" {
        let norm = huya::normalize_proxy_url(&raw_url);
        if norm.is_empty() {
            return json_err(StatusCode::BAD_REQUEST, "请先填写代理服务器地址（如 http://127.0.0.1:7890）");
        }
        if let Err(e) = reqwest::Proxy::all(&norm) {
            return json_err(StatusCode::BAD_REQUEST, format!("代理地址格式无效: {e}"));
        }
    }

    let test_client = huya::build_http_client_with_proxy(&mode, &raw_url);
    let t0 = Instant::now();
    let res = test_client
        .get("https://api.live.bilibili.com/room/v1/Room/get_info?room_id=6")
        .header("Referer", "https://live.bilibili.com/")
        .timeout(Duration::from_secs(7))
        .send()
        .await;

    match res {
        Ok(r) if r.status().is_success() => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            let mode_label = match mode.as_str() {
                "system" => "跟随系统代理",
                "custom" => "自定义代理",
                _ => "强制直连",
            };
            Json(json!({
                "ok": true,
                "latency_ms": latency_ms,
                "message": format!("{mode_label}连接正常（延迟 {latency_ms} ms）"),
            }))
            .into_response()
        }
        Ok(r) => json_err(
            StatusCode::BAD_GATEWAY,
            format!("测试节点返回异常状态 HTTP {}", r.status()),
        ),
        Err(e) => json_err(
            StatusCode::BAD_GATEWAY,
            format!("网络连通测试失败，请检查代理端口或模式：{e}"),
        ),
    }
}

async fn api_doctor(State(ctx): State<Arc<EngineContext>>) -> Response {
    let cfg = ctx.store.get_config();
    let mpv_path = cfg.mpv_path;
    let pref_be = cfg.engine.gpu_backend;
    match tokio::task::spawn_blocking(move || doctor::run_environment_doctor(&mpv_path, &pref_be))
        .await
    {
        Ok(report) => Json(report).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("体检异常: {e}")),
    }
}

async fn api_setup_scan(State(ctx): State<Arc<EngineContext>>) -> Response {
    let cfg = ctx.store.get_config();
    let mpv_path = cfg.mpv_path;
    let pref_be = cfg.engine.gpu_backend;
    let completed = cfg.setup_completed;
    match tokio::task::spawn_blocking(move || {
        installer::build_scan_response(&mpv_path, &pref_be, completed)
    })
    .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("扫描失败: {e}")),
    }
}

async fn api_setup_releases(State(ctx): State<Arc<EngineContext>>) -> Response {
    let http = ctx.http();
    let manifest = installer::fetch_release_manifest(&http).await;
    Json(manifest).into_response()
}

#[derive(Deserialize)]
struct DiskSpaceQuery {
    path: String,
}

async fn api_setup_disk_space(Query(q): Query<DiskSpaceQuery>) -> Json<Value> {
    let p = PathBuf::from(q.path.trim());
    let free_mb = hardware::get_free_disk_space_mb(&p).unwrap_or(0);
    Json(json!({
        "path": q.path,
        "free_mb": free_mb,
    }))
}

async fn api_setup_status(State(ctx): State<Arc<EngineContext>>) -> Json<installer::InstallProgress> {
    Json(ctx.installer.snapshot())
}

async fn api_setup_cancel(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let cancelled = ctx.installer.cancel();
    Json(json!({ "ok": true, "cancelled": cancelled }))
}

async fn api_setup_link(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<LinkMpvRequest>,
) -> Response {
    let raw = PathBuf::from(req.mpv_path.trim());
    let resolved_exe = if raw.is_dir() {
        installer::locate_mpv_in_dir(&raw)
    } else if raw.is_file() {
        Some(raw)
    } else {
        None
    };

    let Some(mpv_exe) = resolved_exe else {
        return json_err(
            StatusCode::BAD_REQUEST,
            format!("未在所选路径找到有效的 mpv.exe: {}", req.mpv_path),
        );
    };

    let mpv_str = mpv_exe.display().to_string();
    let pref_be = ctx.store.get_config().engine.gpu_backend;
    let mpv_str_clone = mpv_str.clone();
    let doc = match tokio::task::spawn_blocking(move || {
        doctor::run_environment_doctor(&mpv_str_clone, &pref_be)
    })
    .await
    {
        Ok(r) => r,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, format!("校验失败: {e}")),
    };

    let mut cfg = ctx.store.get_config();
    cfg.mpv_path = mpv_str;
    cfg.setup_completed = true;
    if req.apply_recommended_engine {
        cfg.engine.engine = doc.recommended_engine.clone();
        cfg.engine.gpu_backend = "auto".to_string();
    }
    let saved = ctx.store.save_config(cfg);
    Json(json!({
        "ok": true,
        "config": saved,
        "doctor": doc,
    }))
    .into_response()
}

async fn api_setup_install(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<InstallRequest>,
) -> Response {
    if ctx.installer.is_busy() {
        return json_err(StatusCode::CONFLICT, "已有引擎安装任务正在进行中");
    }

    let cancel_rx = ctx.installer.begin_cancel_channel();
    let ctx_bg = Arc::clone(&ctx);
    let mgr = Arc::clone(&ctx.installer);
    let dl_http = ctx.stream_http();
    let apply_rec = req.apply_recommended_engine;
    let pack_id = req.pack_id.clone();

    tokio::spawn(async move {
        let ctx_emit = Arc::clone(&ctx_bg);
        let emit_fn = move |evt: &str, data: Value| {
            ctx_emit.emit(evt, data);
        };

        let result = installer::run_install_pipeline(
            Arc::clone(&mgr),
            dl_http,
            req,
            cancel_rx,
            emit_fn,
        )
        .await;

        mgr.finish_cancel_channel();

        match result {
            Ok(mpv_exe) => {
                let mpv_str = mpv_exe.display().to_string();
                let mpv_for_doc = mpv_str.clone();
                let doc_opt = tokio::task::spawn_blocking(move || {
                    doctor::run_environment_doctor(&mpv_for_doc, "auto")
                })
                .await
                .ok();

                let mut cfg = ctx_bg.store.get_config();
                cfg.mpv_path = mpv_str;
                cfg.setup_completed = true;
                if pack_id == "no_vs" {
                    // 用户明确选择「不安装补帧（纯净聚合直播版）」时，默认切为原画直出，不强开补帧或 VSR
                    cfg.engine.engine = "none".to_string();
                    cfg.engine.gpu_backend = "auto".to_string();
                } else if apply_rec {
                    if let Some(ref doc) = doc_opt {
                        cfg.engine.engine = doc.recommended_engine.clone();
                        cfg.engine.gpu_backend = "auto".to_string();
                    }
                }
                let saved = ctx_bg.store.save_config(cfg);
                ctx_bg.emit(
                    "setup.completed",
                    json!({
                        "config": saved,
                        "doctor": doc_opt,
                    }),
                );
            }
            Err(err) => {
                let ctx_err = Arc::clone(&ctx_bg);
                installer::emit_install_error(
                    &mgr,
                    &move |evt, data| ctx_err.emit(evt, data),
                    err,
                );
            }
        }
    });

    Json(json!({ "ok": true, "started": true })).into_response()
}

#[derive(Deserialize)]
struct RoomInfoQuery {
    #[serde(default)]
    qualities: bool,
}

async fn api_bili_auth_status(State(ctx): State<Arc<EngineContext>>) -> Json<bilibili::BiliLoginUser> {
    let cookie = ctx.store.get_config().bilibili_cookie;
    let http = ctx.http();
    Json(bilibili::fetch_login_user(&http, &cookie).await)
}

async fn api_bili_qr_generate(State(ctx): State<Arc<EngineContext>>) -> Response {
    let http = ctx.http();
    match bilibili::generate_qr_login(&http).await {
        Ok(qr) => Json(qr).into_response(),
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

#[derive(Deserialize)]
struct BiliQrPollQuery {
    qrcode_key: String,
}

async fn api_bili_qr_poll(
    State(ctx): State<Arc<EngineContext>>,
    Query(q): Query<BiliQrPollQuery>,
) -> Response {
    let http = ctx.http();
    match bilibili::poll_qr_login(&http, &q.qrcode_key).await {
        Ok(res) => {
            if let Some(ref cookie) = res.cookie {
                let mut cfg = ctx.store.get_config();
                cfg.bilibili_cookie = cookie.clone();
                ctx.store.save_config(cfg);
            }
            Json(res).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

async fn api_bili_logout(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let mut cfg = ctx.store.get_config();
    cfg.bilibili_cookie.clear();
    ctx.store.save_config(cfg);
    Json(json!({ "ok": true }))
}

async fn api_get_room_info(
    State(ctx): State<Arc<EngineContext>>,
    AxumPath((platform, room_id)): AxumPath<(String, String)>,
    Query(q): Query<RoomInfoQuery>,
) -> Response {
    let cfg = ctx.store.get_config();
    let http = ctx.http();
    let res = match platform.as_str() {
        "huya" => huya::fetch_room_info(&http, &room_id, q.qualities).await,
        "douyu" => {
            douyu::fetch_room_info(&http, &room_id, &cfg.douyu_cookie, q.qualities).await
        }
        "bilibili" => {
            bilibili::fetch_room_info(&http, &room_id, &cfg.bilibili_cookie, q.qualities).await
        }
        _ => return json_err(StatusCode::BAD_REQUEST, format!("暂不支持平台: {platform}")),
    };
    match res {
        Ok(info) => Json(info).into_response(),
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

fn default_platform_query() -> String {
    "huya".to_string()
}

#[derive(Deserialize)]
struct CategoriesQuery {
    #[serde(default = "default_platform_query")]
    platform: String,
    #[serde(default)]
    force: bool,
}

async fn api_discover_categories(
    State(ctx): State<Arc<EngineContext>>,
    Query(q): Query<CategoriesQuery>,
) -> Response {
    let http = ctx.http();
    let groups = match q.platform.as_str() {
        "douyu" => douyu::fetch_categories(&http, q.force).await,
        "bilibili" => bilibili::fetch_categories(&http, q.force).await,
        _ => huya::fetch_categories(&http, q.force).await,
    };
    Json(groups).into_response()
}

#[derive(Deserialize)]
struct DiscoverRoomsQuery {
    #[serde(default = "default_platform_query")]
    platform: String,
    #[serde(default)]
    category_id: String,
    #[serde(default)]
    game_id: i64,
    #[serde(default = "default_page")]
    page: u32,
    #[serde(default)]
    force: bool,
}

fn default_page() -> u32 {
    1
}

async fn api_discover_rooms(
    State(ctx): State<Arc<EngineContext>>,
    Query(q): Query<DiscoverRoomsQuery>,
) -> Response {
    let http = ctx.http();
    let res = match q.platform.as_str() {
        "douyu" => {
            let cid = if !q.category_id.is_empty() {
                q.category_id.as_str()
            } else {
                "0"
            };
            douyu::fetch_discover_rooms(&http, cid, q.page, q.force).await
        }
        "bilibili" => {
            let cid = if !q.category_id.is_empty() {
                q.category_id.as_str()
            } else {
                "0:0"
            };
            bilibili::fetch_discover_rooms(&http, cid, q.page, q.force).await
        }
        _ => {
            let gid = if !q.category_id.is_empty() {
                q.category_id.parse::<i64>().unwrap_or(q.game_id)
            } else {
                q.game_id
            };
            huya::fetch_discover_rooms(&http, gid, q.page, q.force).await
        }
    };
    match res {
        Ok(page) => Json(page).into_response(),
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

#[derive(Deserialize)]
struct FavoritesQuery {
    #[serde(default)]
    refresh: bool,
}

async fn api_list_favorites(
    State(ctx): State<Arc<EngineContext>>,
    Query(q): Query<FavoritesQuery>,
) -> Response {
    let favs = ctx.store.list_favorites();
    if !q.refresh {
        return Json(favs).into_response();
    }

    let cfg = ctx.store.get_config();
    let bili_cookie = cfg.bilibili_cookie;
    let douyu_cookie = cfg.douyu_cookie;
    // 并发刷新所有平台收藏房间开播状态
    let futs = favs.into_iter().map(|mut fav| {
        let ctx_c = Arc::clone(&ctx);
        let bc = bili_cookie.clone();
        let dc = douyu_cookie.clone();
        async move {
            let http = ctx_c.http();
            let res = match fav.platform.as_str() {
                "douyu" => douyu::fetch_room_info(&http, &fav.room_id, &dc, false).await,
                "bilibili" => {
                    bilibili::fetch_room_info(&http, &fav.room_id, &bc, false).await
                }
                _ => huya::fetch_room_info(&http, &fav.room_id, false).await,
            };
            if let Ok(info) = res {
                if !info.streamer.is_empty() && fav.streamer != info.streamer {
                    fav.streamer = info.streamer.clone();
                    fav.avatar = info.avatar.clone();
                    ctx_c.store.upsert_favorite(fav.clone());
                }
                fav.live_info = Some(info);
            }
            fav
        }
    });
    let enriched: Vec<FavoriteRoom> = futures_util::future::join_all(futs).await;
    Json(enriched).into_response()
}

async fn api_add_favorite(
    State(ctx): State<Arc<EngineContext>>,
    Json(mut fav): Json<FavoriteRoom>,
) -> Response {
    let (platform, room_id) = detect_platform_and_room(&fav.platform, &fav.room_id);
    if !matches!(platform.as_str(), "huya" | "douyu" | "bilibili") {
        return json_err(
            StatusCode::BAD_REQUEST,
            format!("暂不支持平台: {platform}"),
        );
    }
    fav.platform = platform;
    fav.room_id = room_id;
    let list = ctx.store.upsert_favorite(fav);
    Json(list).into_response()
}

async fn api_delete_favorite(
    State(ctx): State<Arc<EngineContext>>,
    AxumPath((platform, room_id)): AxumPath<(String, String)>,
) -> Response {
    let list = ctx.store.remove_favorite(&platform, &room_id);
    Json(list).into_response()
}

async fn api_player_status(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let Ok(s) = ctx.session.lock() else {
        return Json(json!({ "state": "idle" }));
    };
    let (title, streamer, qualities, stream_lines) = match &s.current_room_info {
        Some(info) => (
            info.title.clone(),
            info.streamer.clone(),
            info.qualities.clone(),
            info.stream_lines.clone(),
        ),
        None => (String::new(), String::new(), Vec::new(), Vec::new()),
    };
    Json(json!({
        "state": s.state,
        "platform": s.platform,
        "room_id": s.room_id,
        "title": title,
        "streamer": streamer,
        "selected_quality": s.quality,
        "qualities": qualities,
        "stream_lines": stream_lines,
        "engine": s.engine_cfg,
    }))
}

async fn api_player_start(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<PlayerStartRequest>,
) -> Response {
    let (platform, room_id) = detect_platform_and_room(&req.platform, &req.room_id);
    if !matches!(platform.as_str(), "huya" | "douyu" | "bilibili") {
        return json_err(
            StatusCode::BAD_REQUEST,
            format!("暂不支持平台: {platform}"),
        );
    }

    let ctx_stop = Arc::clone(&ctx);
    let _ = tokio::task::spawn_blocking(move || ctx_stop.stop_all(false)).await;

    let app_cfg = ctx.store.get_config();
    let bili_cookie = app_cfg.bilibili_cookie.clone();
    let douyu_cookie = app_cfg.douyu_cookie.clone();
    let mut engine_cfg = req.engine.unwrap_or(app_cfg.engine);
    let mut visual_cfg = req.visual.unwrap_or(app_cfg.visual);
    let mut danmaku_cfg = req.danmaku.unwrap_or(app_cfg.danmaku);
    engine_cfg.sanitize();
    visual_cfg.sanitize();
    danmaku_cfg.sanitize();

    if let Ok(mut s) = ctx.session.lock() {
        s.platform = platform.clone();
        s.room_id = room_id.clone();
        s.hwnd = req.hwnd;
        s.engine_cfg = engine_cfg.clone();
        s.visual_cfg = visual_cfg;
        s.danmaku_cfg = danmaku_cfg;
    }
    ctx.set_state_and_emit(
        "resolving",
        &format!("正在解析{}房间 {room_id} 直播流...", platform_label(&platform)),
    );

    let http = ctx.http();
    let probe_http = ctx.relaxed_stream_http();
    let resolved = match resolve_platform_stream(
        &http,
        &probe_http,
        &platform,
        &room_id,
        &req.quality,
        &bili_cookie,
        &douyu_cookie,
    )
    .await
    {
            Ok(r) => r,
            Err(err) => {
                ctx.set_state_and_emit("offline", &err);
                return json_err(StatusCode::NOT_FOUND, err);
            }
        };

    let (tok, relay_url, relay_sess) = ctx.relay.register(resolved.upstream, ctx.port);
    let presenter_uid = resolved.info.presenter_uid;
    let real_room_id = resolved.info.room_id.clone();
    let chosen_q = resolved.chosen_quality.clone();
    let room_info = resolved.info.clone();

    if let Ok(mut s) = ctx.session.lock() {
        s.room_id = real_room_id.clone();
        s.quality = chosen_q.clone();
        s.current_room_info = Some(room_info.clone());
        s.relay_token = Some(tok);
        s.relay_session = Some(relay_sess);
    }

    let ctx_mpv = Arc::clone(&ctx);
    let relay_url_c = relay_url.clone();
    let mpv_res = tokio::task::spawn_blocking(move || ctx_mpv.start_mpv_from_session(&relay_url_c))
        .await
        .map_err(|e| format!("启动任务失败: {e}"))
        .and_then(|r| r);

    if let Err(err) = mpv_res {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, err);
    }

    ctx.start_danmaku_task(platform, real_room_id, presenter_uid);
    ctx.start_monitor_task();

    let warning = resolved.warning.clone();

    Json(json!({
        "room": room_info,
        "selected_quality": chosen_q,
        "engine": engine_cfg,
        "warning": warning,
    }))
    .into_response()
}

async fn api_player_stop(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let ctx_c = Arc::clone(&ctx);
    let _ = tokio::task::spawn_blocking(move || ctx_c.stop_all(true)).await;
    ctx.emit("player.recording", json!({ "recording": false, "path": "" }));
    Json(json!({ "ok": true }))
}

fn default_recording_dir() -> PathBuf {
    let (default_engine_dir, _) = hardware::suggest_default_install_dir();
    PathBuf::from(&default_engine_dir)
        .ancestors()
        .last()
        .map(|root| root.join("VeloRecordings"))
        .unwrap_or_else(|| PathBuf::from(r"D:\VeloRecordings"))
}

fn resolve_recording_dir(configured: &str) -> PathBuf {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        PathBuf::from(trimmed)
    } else {
        default_recording_dir()
    }
}

async fn api_recording_default_dir(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let cfg = ctx.store.get_config();
    let default_dir = default_recording_dir();
    let effective_dir = resolve_recording_dir(&cfg.record_dir);
    Json(json!({
        "default_dir": default_dir.display().to_string(),
        "effective_dir": effective_dir.display().to_string(),
    }))
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default = "default_search_platform")]
    platform: String,
}

fn default_search_platform() -> String {
    "all".to_string()
}

async fn api_search_rooms(
    State(ctx): State<Arc<EngineContext>>,
    Query(q): Query<SearchQuery>,
) -> Response {
    let kw = q.q.trim().to_string();
    if kw.is_empty() {
        return Json(json!({ "keyword": "", "platform": q.platform, "results": [] }))
            .into_response();
    }
    let http = ctx.http();
    let bili_cookie = ctx.store.get_config().bilibili_cookie;
    let plat = q.platform.trim().to_lowercase();

    let mut results: Vec<models::SearchRoomResult> = match plat.as_str() {
        "huya" => huya::search_rooms(&http, &kw).await.unwrap_or_default(),
        "douyu" => douyu::search_rooms(&http, &kw).await.unwrap_or_default(),
        "bilibili" => bilibili::search_rooms(&http, &kw, &bili_cookie)
            .await
            .unwrap_or_default(),
        _ => {
            let (h, d, b) = tokio::join!(
                huya::search_rooms(&http, &kw),
                douyu::search_rooms(&http, &kw),
                bilibili::search_rooms(&http, &kw, &bili_cookie),
            );
            let mut merged = Vec::new();
            if let Ok(mut v) = h {
                merged.append(&mut v);
            }
            if let Ok(mut v) = d {
                merged.append(&mut v);
            }
            if let Ok(mut v) = b {
                merged.append(&mut v);
            }
            merged
        }
    };

    // 在播优先 + 按热度排序，同时优先把主播名精确/前缀包含关键词的结果排在最前
    let kw_low = kw.to_lowercase();
    results.sort_by(|a, b| {
        let a_exact = a.streamer.to_lowercase().contains(&kw_low);
        let b_exact = b.streamer.to_lowercase().contains(&kw_low);
        b.is_live
            .cmp(&a.is_live)
            .then_with(|| b_exact.cmp(&a_exact))
            .then_with(|| b.viewer_count.cmp(&a.viewer_count))
    });
    results.truncate(36);

    Json(json!({
        "keyword": kw,
        "platform": plat,
        "results": results,
    }))
    .into_response()
}

fn format_local_timestamp() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = unsafe { GetLocalTime() };
        return format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
    }
    #[cfg(not(windows))]
    {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        format!("{ts}")
    }
}

fn build_recording_file_path(
    configured_dir: &str,
    platform: &str,
    streamer: &str,
    room_id: &str,
) -> Result<PathBuf, String> {
    let rec_dir = resolve_recording_dir(configured_dir);
    std::fs::create_dir_all(&rec_dir)
        .map_err(|e| format!("创建录屏目录 {} 失败: {e}", rec_dir.display()))?;

    let clean_name: String = streamer
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(24)
        .collect();
    let safe_streamer = if clean_name.trim().is_empty() {
        room_id.to_string()
    } else {
        clean_name.trim().to_string()
    };
    let ts = format_local_timestamp();
    let fname = format!(
        "{}_{}_{}_{}.flv",
        platform_label(platform),
        safe_streamer,
        room_id,
        ts
    );
    Ok(rec_dir.join(fname))
}

async fn api_player_toggle_record(State(ctx): State<Arc<EngineContext>>) -> Response {
    let ipc_opt = ctx.mpv.ipc();

    let (relay_sess, active_path, platform, room_id, streamer) = {
        let Ok(s) = ctx.session.lock() else {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, "内部状态锁定失败");
        };
        let st = s
            .current_room_info
            .as_ref()
            .map(|i| i.streamer.clone())
            .unwrap_or_default();
        (
            s.relay_session.clone(),
            s.recording_path.clone(),
            s.platform.clone(),
            s.room_id.clone(),
            st,
        )
    };

    let Some(relay_sess) = relay_sess else {
        return json_err(StatusCode::BAD_REQUEST, "当前没有正在播放的直播流");
    };

    if active_path.is_some() || relay_sess.active_recording_path().is_some() {
        let stopped = relay_sess.stop_recording();
        if let Ok(mut s) = ctx.session.lock() {
            s.recording_path = None;
        }
        let (final_path, file_size, media_tags) = match stopped {
            Some((p, sz, tags)) => (p.display().to_string(), sz, tags),
            None => (active_path.unwrap_or_default(), 0, 0),
        };
        let fname = PathBuf::from(&final_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&final_path)
            .to_string();
        if let Some(ipc) = ipc_opt {
            let msg = format!("录屏已保存：{fname}");
            tokio::task::spawn_blocking(move || {
                let _ = ipc.show_osd_text(&msg, 3200);
            });
        }
        ctx.emit(
            "player.recording",
            json!({
                "recording": false,
                "path": final_path,
                "size_bytes": file_size,
                "media_tags": media_tags,
            }),
        );
        return Json(json!({
            "ok": true,
            "recording": false,
            "path": final_path,
            "size_bytes": file_size,
            "media_tags": media_tags,
        }))
        .into_response();
    }

    let configured_dir = ctx.store.get_config().record_dir;
    let rec_path = match build_recording_file_path(&configured_dir, &platform, &streamer, &room_id)
    {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    if let Err(err) = relay_sess.start_recording(&rec_path) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, err);
    }

    let path_str = rec_path.display().to_string();
    let fname = rec_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&path_str)
        .to_string();
    if let Some(ipc) = ipc_opt {
        let msg = format!("● 正在无损录屏：{fname}");
        tokio::task::spawn_blocking(move || {
            let _ = ipc.show_osd_text(&msg, 2800);
        });
    }

    if let Ok(mut s) = ctx.session.lock() {
        s.recording_path = Some(path_str.clone());
    }
    ctx.emit(
        "player.recording",
        json!({ "recording": true, "path": path_str }),
    );
    Json(json!({
        "ok": true,
        "recording": true,
        "path": path_str,
    }))
    .into_response()
}

async fn api_player_reload_engine(
    State(ctx): State<Arc<EngineContext>>,
    Json(mut req): Json<PlayerReloadEngineRequest>,
) -> Response {
    req.engine.sanitize();

    let (platform, room_id, target_quality, prev_relay) = {
        let Ok(mut s) = ctx.session.lock() else {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, "内部状态锁定失败");
        };
        if s.room_id.is_empty() {
            return json_err(StatusCode::BAD_REQUEST, "当前没有正在播放的直播间");
        }
        s.engine_cfg = req.engine.clone();
        if let Some(ref q) = req.quality {
            if !q.is_empty() {
                s.quality = q.clone();
            }
        }
        if let Some(h) = req.hwnd {
            if h > 0 {
                s.hwnd = h;
            }
        }
        let prev = s.relay_token.take();
        s.relay_session = None;
        (s.platform.clone(), s.room_id.clone(), s.quality.clone(), prev)
    };

    let mut cfg = ctx.store.get_config();
    let bili_cookie = cfg.bilibili_cookie.clone();
    let douyu_cookie = cfg.douyu_cookie.clone();
    cfg.engine = req.engine.clone();
    ctx.store.save_config(cfg);

    ctx.set_state_and_emit("resolving", "正在切换引擎并重载画面...");

    let ctx_stop = Arc::clone(&ctx);
    let _ = tokio::task::spawn_blocking(move || {
        ctx_stop.mpv.stop();
        ctx_stop.relay.close_session(prev_relay.as_deref());
    })
    .await;

    let http = ctx.http();
    let probe_http = ctx.relaxed_stream_http();
    let resolved = match resolve_platform_stream(
        &http,
        &probe_http,
        &platform,
        &room_id,
        &target_quality,
        &bili_cookie,
        &douyu_cookie,
    )
    .await
    {
        Ok(r) => r,
        Err(err) => {
            ctx.set_state_and_emit("error", &err);
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, err);
        }
    };

    let (tok, relay_url, relay_sess) = ctx.relay.register(resolved.upstream, ctx.port);
    let chosen_q = resolved.chosen_quality.clone();
    if let Ok(mut s) = ctx.session.lock() {
        s.quality = chosen_q.clone();
        s.relay_token = Some(tok);
        s.relay_session = Some(relay_sess);
        if let Some(ref mut info) = s.current_room_info {
            info.qualities = resolved.qualities.clone();
            info.stream_lines = resolved.stream_lines.clone();
        }
    }

    let ctx_mpv = Arc::clone(&ctx);
    let relay_url_c = relay_url.clone();
    let mpv_res = tokio::task::spawn_blocking(move || ctx_mpv.start_mpv_from_session(&relay_url_c))
        .await
        .map_err(|e| format!("重载任务失败: {e}"))
        .and_then(|r| r);

    if let Err(err) = mpv_res {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, err);
    }

    Json(json!({
        "selected_quality": chosen_q,
        "qualities": resolved.qualities,
        "stream_lines": resolved.stream_lines,
        "engine": req.engine,
    }))
    .into_response()
}

async fn api_patch_danmaku(
    State(ctx): State<Arc<EngineContext>>,
    Json(mut cfg): Json<DanmakuConfig>,
) -> Json<DanmakuConfig> {
    cfg.sanitize();
    if let Ok(mut s) = ctx.session.lock() {
        s.danmaku_cfg = cfg.clone();
    }
    let mut app_cfg = ctx.store.get_config();
    app_cfg.danmaku = cfg.clone();
    ctx.store.save_config(app_cfg);

    let ctx_c = Arc::clone(&ctx);
    let cfg_c = cfg.clone();
    tokio::task::spawn_blocking(move || {
        ctx_c.mpv.apply_danmaku_config(&cfg_c);
    });
    Json(cfg)
}

#[derive(Deserialize)]
struct LocalDanmakuReq {
    text: String,
}

async fn api_send_local_danmaku(
    State(ctx): State<Arc<EngineContext>>,
    Json(req): Json<LocalDanmakuReq>,
) -> Json<Value> {
    let clean = req.text.trim().chars().take(100).collect::<String>();
    if !clean.is_empty() {
        // 同步注入 MPV 120Hz ASS 弹幕层与右侧聊天列表（本地上屏显示）
        ctx.handle_incoming_danmaku(
            "我".to_string(),
            clean,
            "4B9AE5".to_string(),
            "#C4622D".to_string(),
        );
    }
    Json(json!({ "ok": true }))
}

async fn api_clear_danmaku(State(ctx): State<Arc<EngineContext>>) -> Json<Value> {
    let ctx_c = Arc::clone(&ctx);
    tokio::task::spawn_blocking(move || {
        if let Some(ipc) = ctx_c.mpv.ipc() {
            ipc.clear_danmaku();
        }
    });
    Json(json!({ "ok": true }))
}

async fn api_patch_visual(
    State(ctx): State<Arc<EngineContext>>,
    Json(patch): Json<PlayerVisualPatch>,
) -> Json<VisualConfig> {
    let ctx_c = Arc::clone(&ctx);
    let patch_c = patch.clone();
    tokio::task::spawn_blocking(move || {
        ctx_c.mpv.apply_visual_patch(&patch_c);
    });

    let mut app_cfg = ctx.store.get_config();
    let v = &mut app_cfg.visual;
    if let Some(val) = patch.volume {
        v.volume = val.clamp(0, 100);
    }
    if let Some(val) = patch.muted {
        v.muted = val;
    }
    if let Some(val) = patch.saturation {
        v.saturation = val.clamp(-50, 50);
    }
    if let Some(val) = patch.contrast {
        v.contrast = val.clamp(-50, 50);
    }
    if let Some(val) = patch.brightness {
        v.brightness = val.clamp(-50, 50);
    }
    if let Some(val) = patch.rcas_sharpness {
        v.rcas_sharpness = val.clamp(0.0, 1.0);
    }
    if let Some(val) = patch.qcom_strength {
        v.qcom_strength = val.clamp(0.0, 10.0);
    }
    if let Some(ref val) = patch.aspect_mode {
        v.aspect_mode = val.clone();
    }
    v.sanitize();
    let saved_vis = v.clone();
    ctx.store.save_config(app_cfg);

    if let Ok(mut s) = ctx.session.lock() {
        s.visual_cfg = saved_vis.clone();
    }
    Json(saved_vis)
}

// ---------- 本地零拷贝 FLV 流中继处理 ----------

async fn stream_relay_handler(
    State(ctx): State<Arc<EngineContext>>,
    AxumPath(file): AxumPath<String>,
) -> Response {
    let Some(token) = file.strip_suffix(".flv") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(sess) = ctx.relay.get(token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if sess.is_closed() {
        return StatusCode::GONE.into_response();
    }

    let client = if sess.upstream.relaxed_tls {
        ctx.relaxed_stream_http()
    } else {
        ctx.stream_http()
    };
    let mut req_builder = client
        .get(&sess.upstream.url)
        .header("Referer", &sess.upstream.referer);
    if let Some(ref origin) = sess.upstream.origin {
        req_builder = req_builder.header("Origin", origin);
    }
    if let Some(ref cookie) = sess.upstream.cookie {
        req_builder = req_builder.header("Cookie", cookie);
    }

    let pname = platform_label(&sess.upstream.platform);
    let resp = match req_builder.send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            ctx.set_state_and_emit("error", &format!("{pname} CDN 返回异常状态 {}", r.status()));
            return StatusCode::BAD_GATEWAY.into_response();
        }
        Err(e) => {
            ctx.set_state_and_emit("error", &format!("连接{pname}直播流失败: {e}"));
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };

    let mut upstream = resp.bytes_stream();
    let mut cancel_rx = sess.subscribe_cancel();
    let sess_c = Arc::clone(&sess);

    let body_stream = async_stream_body(move |tx| async move {
        loop {
            tokio::select! {
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() {
                        break;
                    }
                }
                chunk = upstream.next() => {
                    match chunk {
                        Some(Ok(bytes)) => {
                            if !bytes.is_empty() {
                                sess_c.record_chunk(&bytes);
                                if tx.send(Ok::<bytes::Bytes, std::io::Error>(bytes)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        _ => break,
                    }
                }
            }
        }
    });

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static("video/x-flv"));
    headers.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    (StatusCode::OK, headers, body_stream).into_response()
}

fn async_stream_body<F, Fut>(producer: F) -> Body
where
    F: FnOnce(tokio::sync::mpsc::Sender<Result<bytes::Bytes, std::io::Error>>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<bytes::Bytes, std::io::Error>>(32);
    tokio::spawn(producer(tx));
    let stream = futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx));
    Body::from_stream(stream)
}

// ---------- WebSocket 事件广播 ----------

async fn ws_events_handler(
    State(ctx): State<Arc<EngineContext>>,
    Query(params): Query<HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    if !ctx.token.is_empty() {
        let tok = params.get("token").map(|s| s.as_str()).unwrap_or("");
        if tok != ctx.token {
            return StatusCode::UNAUTHORIZED.into_response();
        }
    }
    ws.on_upgrade(move |socket| handle_ws(socket, ctx))
}

async fn handle_ws(mut socket: WebSocket, ctx: Arc<EngineContext>) {
    let mut rx = ctx.ws_tx.subscribe();
    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(text) => {
                        if socket.send(WsMsg::Text(text)).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(WsMsg::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod multi_platform_tests {
    use super::*;

    #[tokio::test]
    async fn live_verify_douyu_and_bilibili_pipelines() {
        let http = huya::build_http_client();
        let stream_cli = huya::build_stream_client();
        let relaxed_cli = huya::build_relaxed_stream_client();

        // 1. Douyu categories + discover + stream + FLV check
        let dy_cats = douyu::fetch_categories(&http, true).await;
        assert!(dy_cats.len() >= 2, "douyu categories should load");
        let dy_page = douyu::fetch_discover_rooms(&http, "0", 1, true)
            .await
            .expect("douyu discover should succeed");
        assert!(!dy_page.rooms.is_empty(), "douyu discover rooms non-empty");
        let dy_rid = &dy_page.rooms[0].room_id;
        let dy_res = douyu::resolve_stream(&http, dy_rid, "best", "")
            .await
            .expect("douyu resolve_stream should succeed");
        // Verify expired/invalid Douyu Cookie automatically falls back to guest playback with warning
        let dy_fallback = douyu::resolve_stream(
            &http,
            dy_rid,
            "best",
            "dy_did=10000000000000000000000000001501; acf_auth=expired_dummy_token; acf_uid=123456",
        )
        .await
        .expect("douyu expired cookie should auto-fallback to guest playback");
        assert!(
            !dy_fallback.chosen_url.is_empty(),
            "fallback stream URL should be non-empty"
        );
        println!(
            "DOUYU EXPIRED COOKIE FALLBACK VERIFIED: rid={} warning={:?}",
            dy_rid, dy_fallback.warning
        );
        // Verify Douyu short/offline room 6657 no longer fails with JSON decode error
        let dy_short = douyu::fetch_room_info(&http, "6657", "", false)
            .await
            .expect("douyu short room 6657 should resolve cleanly");
        println!(
            "DOUYU SHORT 6657 VERIFIED: rid={} live={} title={}",
            dy_short.room_id, dy_short.is_live, dy_short.title
        );
        assert!(!dy_res.stream_lines.is_empty(), "douyu stream_lines non-empty");
        let mut dy_resp = relaxed_cli
            .get(&dy_res.chosen_url)
            .header("Referer", "https://www.douyu.com/")
            .send()
            .await
            .expect("douyu FLV GET");
        assert!(dy_resp.status().is_success(), "douyu FLV status {}", dy_resp.status());
        let dy_chunk = dy_resp.chunk().await.expect("dy chunk").expect("dy bytes");
        assert!(
            dy_chunk.len() >= 3 && &dy_chunk[..3] == b"FLV",
            "expected Douyu FLV header"
        );
        println!(
            "DOUYU VERIFIED! cats={} rooms={} rid={} lines={:?} top={:?} HTTP {} FLV({}B)",
            dy_cats.len(),
            dy_page.rooms.len(),
            dy_rid,
            dy_res.stream_lines.iter().map(|l| &l.name).collect::<Vec<_>>(),
            dy_res.stream_lines[0].qualities.first().map(|q| &q.label),
            dy_resp.status(),
            dy_chunk.len()
        );

        // 2. Bilibili categories + discover + stream + FLV check
        let bl_cats = bilibili::fetch_categories(&http, true).await;
        assert!(bl_cats.len() >= 2, "bilibili categories should load");
        let bl_page = bilibili::fetch_discover_rooms(&http, "0:0", 1, true)
            .await
            .expect("bilibili discover should succeed");
        assert!(!bl_page.rooms.is_empty(), "bilibili discover rooms non-empty");
        let bl_rid = &bl_page.rooms[0].room_id;
        let bl_res = bilibili::resolve_stream(&http, bl_rid, "best", "")
            .await
            .expect("bilibili resolve_stream should succeed");
        assert!(!bl_res.stream_lines.is_empty(), "bilibili stream_lines non-empty");
        let mut bl_req = stream_cli
            .get(&bl_res.chosen_url)
            .header("Referer", "https://live.bilibili.com/")
            .header("Origin", "https://live.bilibili.com");
        if let Some(ref c) = bl_res.cookie_header {
            bl_req = bl_req.header("Cookie", c);
        }
        let mut bl_resp = bl_req.send().await.expect("bili FLV GET");
        assert!(bl_resp.status().is_success(), "bili FLV status {}", bl_resp.status());
        let bl_chunk = bl_resp.chunk().await.expect("bili chunk").expect("bili bytes");
        assert!(
            bl_chunk.len() >= 3 && &bl_chunk[..3] == b"FLV",
            "expected Bilibili FLV header, got {:?}",
            &bl_chunk[..bl_chunk.len().min(16)]
        );
        println!(
            "BILIBILI VERIFIED! cats={} rooms={} rid={} lines={:?} top={:?} HTTP {} FLV({}B)",
            bl_cats.len(),
            bl_page.rooms.len(),
            bl_rid,
            bl_res.stream_lines.iter().map(|l| &l.name).collect::<Vec<_>>(),
            bl_res.stream_lines[0].qualities.first().map(|q| &q.label),
            bl_resp.status(),
            bl_chunk.len()
        );
    }

    #[tokio::test]
    async fn live_verify_three_platform_search() {
        let http = huya::build_http_client();
        let (h, d, b) = tokio::join!(
            huya::search_rooms(&http, "楚河"),
            douyu::search_rooms(&http, "玩机器"),
            bilibili::search_rooms(&http, "英雄联盟", ""),
        );
        let h_list = h.expect("huya search should succeed");
        let d_list = d.expect("douyu search should succeed");
        let b_list = b.expect("bilibili search should succeed");
        println!(
            "SEARCH VERIFIED! huya={} (top={:?}) douyu={} (top={:?}) bilibili={} (top={:?})",
            h_list.len(),
            h_list.first().map(|r| (&r.room_id, &r.streamer, r.is_live)),
            d_list.len(),
            d_list.first().map(|r| (&r.room_id, &r.streamer, r.is_live)),
            b_list.len(),
            b_list.first().map(|r| (&r.room_id, &r.streamer, r.is_live)),
        );
        assert!(!h_list.is_empty(), "huya search should return results");
        assert!(!d_list.is_empty(), "douyu search should return results");
        assert!(!b_list.is_empty(), "bilibili search should return results");
    }

    #[tokio::test]
    async fn live_verify_flv_recording() {
        let http = huya::build_http_client();
        let probe_http = huya::build_relaxed_stream_client();
        let page = huya::fetch_discover_rooms(&http, 0, 1, true)
            .await
            .expect("huya discover");
        let rid = &page.rooms[0].room_id;
        let resolved = huya::resolve_stream(&http, &probe_http, rid, "best")
            .await
            .expect("huya resolve");

        let sess = RelaySession::new(RelayUpstream::huya(resolved.chosen_url.clone()));
        let tmp_file = std::env::temp_dir().join(format!(
            "velo_test_rec_{}.flv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        ));

        let resp = probe_http
            .get(&resolved.chosen_url)
            .header("Referer", "https://www.huya.com/")
            .send()
            .await
            .expect("stream GET");
        assert!(resp.status().is_success());
        let mut body = resp.bytes_stream();

        // Feed ~1.2s of initial headers & packets before starting recording (simulating mid-stream start!)
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(1200) {
            if let Some(Ok(chunk)) = body.next().await {
                sess.record_chunk(&chunk);
            } else {
                break;
            }
        }

        sess.start_recording(&tmp_file).expect("start_recording");

        // Record for ~3.5s so at least 1 full GOP/keyframe + audio/video frames are written
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_millis(3500) {
            if let Some(Ok(chunk)) = body.next().await {
                sess.record_chunk(&chunk);
            } else {
                break;
            }
        }

        let (saved_path, disk_size, media_tags) = sess
            .stop_recording()
            .expect("stop_recording should return saved file info");
        assert!(saved_path.is_file(), "recorded FLV must be a real file on disk");
        let raw = std::fs::read(&saved_path).expect("read recorded FLV");
        let _ = std::fs::remove_file(&saved_path);

        println!(
            "FLV RECORDING VERIFIED! rid={} file={} size={}B tags={} hdr={:02X?}",
            rid,
            saved_path.display(),
            disk_size,
            media_tags,
            &raw[..raw.len().min(13)]
        );
        assert!(raw.len() > 64 * 1024, "expected > 64KB recorded video, got {}B", raw.len());
        assert_eq!(&raw[0..3], b"FLV", "must start with valid FLV magic");
        assert_eq!(raw[4], 0x05, "must have audio+video flags");
        assert!(media_tags > 10, "must write real audio/video tags, got {}", media_tags);
    }
}
