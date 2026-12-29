//! 纯 Rust MPV 嵌入式进程控制器 + Windows Named Pipe 短连接 JSON IPC + 内核 Job Object 守护。
//! 绝不修改用户本地 D:\mpv_PlayKit\ 内任何文件，所有脚本与着色器均通过命令行临时注入。

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::models::{DanmakuConfig, EngineConfig, PlayerVisualPatch, VisualConfig};
use super::store::RuntimeAssets;

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub struct JobGuard(isize);

#[cfg(windows)]
impl JobGuard {
    pub fn create_kill_on_close() -> Option<Self> {
        use core::ffi::c_void;
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok.is_err() {
                let _ = windows::Win32::Foundation::CloseHandle(job);
                return None;
            }
            Some(Self(job.0 as isize))
        }
    }

    pub fn assign_child(&self, child: &Child) {
        use core::ffi::c_void;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        unsafe {
            let job = HANDLE(self.0 as *mut c_void);
            let proc_handle = HANDLE(child.as_raw_handle() as *mut c_void);
            let _ = AssignProcessToJobObject(job, proc_handle);
        }
    }

    pub fn terminate_all(&self) {
        use core::ffi::c_void;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::TerminateJobObject;
        unsafe {
            let job = HANDLE(self.0 as *mut c_void);
            let _ = TerminateJobObject(job, 0);
        }
    }
}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        use core::ffi::c_void;
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut c_void));
        }
    }
}

#[derive(Clone)]
pub struct MpvIpcClient {
    pipe_path: String,
    io_lock: Arc<Mutex<()>>,
}

impl MpvIpcClient {
    pub fn new(pipe_name: &str) -> Self {
        Self {
            pipe_path: format!(r"\\.\pipe\{pipe_name}"),
            io_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn send_command(&self, command: Value) -> Option<Value> {
        let payload = format!("{}\n", json!({ "command": command }));
        let _guard = self.io_lock.lock().ok()?;
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_path)
            .ok()?;
        file.write_all(payload.as_bytes()).ok()?;
        let _ = file.flush();
        let mut reader = BufReader::new(file);
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        if line.is_empty() {
            return None;
        }
        serde_json::from_str::<Value>(&line).ok()
    }

    pub fn get_property(&self, prop: &str) -> Option<Value> {
        let res = self.send_command(json!(["get_property", prop]))?;
        if res.get("error").and_then(|v| v.as_str()) == Some("success") {
            res.get("data").cloned()
        } else {
            None
        }
    }

    pub fn set_property(&self, prop: &str, value: Value) -> bool {
        self.send_command(json!(["set_property", prop, value]))
            .and_then(|r| r.get("error").and_then(|v| v.as_str()).map(|s| s == "success"))
            .unwrap_or(false)
    }

    pub fn send_danmaku(&self, text: &str, ass_bgr: &str) -> bool {
        self.send_command(json!(["script-message", "huya-dm", text, ass_bgr]))
            .and_then(|r| r.get("error").and_then(|v| v.as_str()).map(|s| s == "success"))
            .unwrap_or(false)
    }

    pub fn apply_danmaku_config(&self, cfg: &DanmakuConfig) -> bool {
        let payload = json!({
            "enabled": cfg.enabled,
            "font_size": cfg.font_size,
            "opacity": cfg.opacity,
            "area_ratio": cfg.area_ratio,
            "duration": cfg.duration,
            "max_active": cfg.max_active,
            "bold": cfg.bold,
            "outline": cfg.outline,
            "font_name": cfg.font_name,
        })
        .to_string();
        self.send_command(json!(["script-message", "huya-dm-config", payload]))
            .and_then(|r| r.get("error").and_then(|v| v.as_str()).map(|s| s == "success"))
            .unwrap_or(false)
    }

    pub fn clear_danmaku(&self) -> bool {
        self.send_command(json!(["script-message", "huya-dm-clear"]))
            .and_then(|r| r.get("error").and_then(|v| v.as_str()).map(|s| s == "success"))
            .unwrap_or(false)
    }

    pub fn show_osd_text(&self, text: &str, duration_ms: u32) -> bool {
        self.send_command(json!(["show-text", text, duration_ms]))
            .and_then(|r| r.get("error").and_then(|v| v.as_str()).map(|s| s == "success"))
            .unwrap_or(false)
    }

    pub fn apply_aspect_mode(&self, mode: &str) {
        match mode {
            "fill" => {
                self.set_property("keepaspect", json!(true));
                self.set_property("video-aspect-override", json!(-1));
                self.set_property("panscan", json!(1.0));
            }
            "stretch" => {
                self.set_property("panscan", json!(0.0));
                self.set_property("video-aspect-override", json!(-1));
                self.set_property("keepaspect", json!(false));
            }
            "16:9" => {
                self.set_property("keepaspect", json!(true));
                self.set_property("panscan", json!(0.0));
                self.set_property("video-aspect-override", json!("16:9"));
            }
            "4:3" => {
                self.set_property("keepaspect", json!(true));
                self.set_property("panscan", json!(0.0));
                self.set_property("video-aspect-override", json!("4:3"));
            }
            _ => {
                self.set_property("keepaspect", json!(true));
                self.set_property("panscan", json!(0.0));
                self.set_property("video-aspect-override", json!(-1));
            }
        }
    }

    pub fn apply_visual_patch(&self, patch: &PlayerVisualPatch, use_vsr: bool) {
        if let Some(v) = patch.volume {
            self.set_property("volume", json!(v.clamp(0, 100)));
        }
        if let Some(m) = patch.muted {
            self.set_property("mute", json!(m));
        }
        if let Some(p) = patch.paused {
            self.set_property("pause", json!(p));
        }
        if let Some(s) = patch.saturation {
            self.set_property("saturation", json!(s));
        }
        if let Some(c) = patch.contrast {
            self.set_property("contrast", json!(c));
        }
        if let Some(b) = patch.brightness {
            self.set_property("brightness", json!(b));
        }
        if let Some(ref mode) = patch.aspect_mode {
            self.apply_aspect_mode(mode);
        }
        if !use_vsr {
            if let Some(sharp) = patch.rcas_sharpness {
                let _ = self.send_command(json!([
                    "change-list",
                    "glsl-shader-opts",
                    "append",
                    format!("cs_rcas/SHARPNESS={sharp:.2}")
                ]));
            }
            if let Some(qcom) = patch.qcom_strength {
                let _ = self.send_command(json!([
                    "change-list",
                    "glsl-shader-opts",
                    "append",
                    format!("QCOM_SGEDS_ms_RT/STR={qcom:.1}")
                ]));
            }
        }
    }
}

fn to_posix_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[derive(Default)]
pub struct RawTelemetry {
    pub src_fps: f64,
    pub out_fps: f64,
    pub display_fps: f64,
    pub width: i32,
    pub height: i32,
    pub dropped_frames: i64,
    pub decoder_dropped: i64,
    pub cache_sec: f64,
    pub avsync_ms: f64,
    pub video_codec: String,
    pub pixel_format: String,
    pub out_pixel_format: String,
    pub hwdec: String,
    pub colormatrix: String,
    pub audio_info: String,
    pub volume: i32,
    pub muted: bool,
    pub paused: bool,
}

struct MpvInner {
    proc: Option<Child>,
    ipc: Option<MpvIpcClient>,
    use_vsr: bool,
    vsr_stacked: bool,
    active_backend: String,
    last_dblclick: i64,
    last_esc: i64,
    last_stats: i64,
    last_mini: i64,
    last_winfs: i64,
}

pub struct MpvController {
    inner: Mutex<MpvInner>,
    #[cfg(windows)]
    job: Mutex<Option<JobGuard>>,
}

impl MpvController {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(MpvInner {
                proc: None,
                ipc: None,
                use_vsr: false,
                vsr_stacked: false,
                active_backend: "none".to_string(),
                last_dblclick: 0,
                last_esc: 0,
                last_stats: 0,
                last_mini: 0,
                last_winfs: 0,
            }),
            #[cfg(windows)]
            job: Mutex::new(JobGuard::create_kill_on_close()),
        }
    }

    pub fn ipc(&self) -> Option<MpvIpcClient> {
        self.inner.lock().ok()?.ipc.clone()
    }

    pub fn active_backend(&self) -> String {
        self.inner
            .lock()
            .map(|g| g.active_backend.clone())
            .unwrap_or_else(|_| "none".to_string())
    }

    pub fn vsr_stacked(&self) -> bool {
        self.inner.lock().map(|g| g.vsr_stacked).unwrap_or(false)
    }

    pub fn is_running(&self) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return false;
        };
        if let Some(ref mut child) = guard.proc {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &self,
        mpv_exe: &Path,
        assets: &RuntimeAssets,
        stream_url: &str,
        room_id: &str,
        hwnd: i64,
        engine_cfg: &EngineConfig,
        resolved_backend: &str,
        gpu_device_id: u32,
        gpu_tier: &str,
        display_hz: u32,
        supports_rtx_vsr: bool,
        visual_cfg: &VisualConfig,
        danmaku_cfg: &DanmakuConfig,
    ) -> Result<MpvIpcClient, String> {
        self.stop();
        if !mpv_exe.exists() {
            return Err(format!("未找到 MPV 可执行文件: {}", mpv_exe.display()));
        }

        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            % 100_000;
        let pipe_name = format!("velo_mpv_{}_{}", std::process::id(), ts_ms);

        let mut args: Vec<String> = vec![
            "--cache=yes".into(),
            "--keep-open=no".into(),
            "--idle=no".into(),
            "--force-window=immediate".into(),
            "--osc=no".into(),
            "--osd-bar=no".into(),
            "--osd-level=0".into(),
            "--osd-playing-msg=".into(),
            "--load-scripts=no".into(),
            "--load-stats-overlay=no".into(),
            "--load-console=no".into(),
            "--load-select=no".into(),
            "--load-positioning=no".into(),
            "--input-conf=".into(),
            "--save-position-on-quit=no".into(),
            "--glsl-shaders-clr".into(),
            "--border=no".into(),
            "--auto-window-resize=no".into(),
            "--autofit-smaller=".into(),
            "--hidpi-window-scale=no".into(),
            "--keepaspect-window=no".into(),
            format!("--force-media-title=Velo-{room_id}"),
            format!("--input-ipc-server={pipe_name}"),
            "--volume-max=100".into(),
            format!("--volume={}", visual_cfg.volume.clamp(0, 100)),
        ];

        match visual_cfg.aspect_mode.as_str() {
            "fill" => {
                args.push("--keepaspect=yes".into());
                args.push("--panscan=1.0".into());
                args.push("--video-aspect-override=-1".into());
            }
            "stretch" => {
                args.push("--keepaspect=no".into());
                args.push("--panscan=0.0".into());
                args.push("--video-aspect-override=-1".into());
            }
            "16:9" | "4:3" => {
                args.push("--keepaspect=yes".into());
                args.push("--panscan=0.0".into());
                args.push(format!("--video-aspect-override={}", visual_cfg.aspect_mode));
            }
            _ => {
                args.push("--keepaspect=yes".into());
                args.push("--panscan=0.0".into());
                args.push("--video-aspect-override=-1".into());
            }
        }

        if visual_cfg.muted {
            args.push("--mute=yes".into());
        }
        if hwnd > 0 {
            args.push(format!("--wid={hwnd}"));
        }
        if assets.danmaku_lua.exists() {
            args.push(format!("--scripts-append={}", to_posix_path(&assets.danmaku_lua)));
        }
        if assets.bridge_lua.exists() {
            args.push(format!("--scripts-append={}", to_posix_path(&assets.bridge_lua)));
        }

        let use_vsr = engine_cfg.engine == "vsr" && resolved_backend == "vsr";
        let use_interp = matches!(
            engine_cfg.engine.as_str(),
            "drba" | "drba_lite" | "rife" | "mvt" | "svp"
        ) && resolved_backend != "none";
        let use_vsr_stack = use_interp && engine_cfg.vsr_stack && supports_rtx_vsr;
        let any_vsr = use_vsr || use_vsr_stack;
        let scale_str = format!("{:.7}", engine_cfg.vsr_scale.max(1.1))
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
        let mut vf_chain: Vec<String> = Vec::new();

        if use_interp {
            let script_path = match engine_cfg.engine.as_str() {
                "rife" => &assets.rife_vpy,
                "mvt" | "svp" => &assets.mvt_vpy,
                _ => {
                    // 若 DRBA 自动降级到了 MVTools / SVP，也走通用光流脚本
                    if matches!(resolved_backend, "mvt" | "svp") {
                        &assets.mvt_vpy
                    } else {
                        &assets.drba_vpy
                    }
                }
            };
            let is_light_gpu = matches!(gpu_tier, "entry" | "igpu");
            // 经过实机压测校准的缓冲与并发深度：
            // - 高/中端独显：(10, 8) 充分喂饱双 CUDA 流与高核 CPU，避免 conc=4 导致 DRBA 2×/MVT 2× 管线气泡；
            // - 入门独显/核显 AI 补帧：(10, 4) 配合脚本内单流 Gpu_T=1，既严格锁低显存占用、杜绝 780M 并发拉扯，
            //   又让 CPU 预处理与 GPU 推理形成流水线并留足 83ms 抖动缓冲（彻底消除 conc=2 下的周期性丢帧）；
            // - 入门独显/核显纯 CPU 光流：(10, 6) 零显存压力且充分释放多核吞吐。
            let (vs_buf, vs_conc) = if is_light_gpu {
                if matches!(resolved_backend, "mvt" | "svp") {
                    (10, 6)
                } else {
                    (10, 4)
                }
            } else {
                (10, 8)
            };
            // 采用 mpv_PlayKit 官方推荐的 auto-copy 硬解回拷：由 GPU 专用解码模块解 H.264/HEVC（释放 CPU 给 MVTools 与帧调度，不占用 3D 算力）
            args.push("--hwdec=auto-copy".into());
            args.push("--hwdec-codecs=h264,hevc,vp8,vp9,av1".into());
            args.push("--load-auto-profiles=no".into());
            // 直播流实时推流使用 video-sync=audio（对齐 mpv_PlayKit 官方 [vsync_auto] 针对 >32fps 的最佳实践），
            // 避免非整数倍刷屏率（如 144Hz/165Hz 看 120fps）下 display-resample 强拉直播音频时钟导致周期性掉帧
            args.push("--video-sync=audio".into());
            args.push("--interpolation=no".into());
            vf_chain.push(format!(
                "vapoursynth=file=\"{}\":buffered-frames={vs_buf}:concurrent-frames={vs_conc}",
                to_posix_path(script_path)
            ));
            if use_vsr_stack {
                // 叠加 NVIDIA RTX VSR 超分：必须串联在 VapourSynth 补帧之后，并锁定 gpu-api=d3d11 + format=nv12 防止紫屏
                args.push("--gpu-api=d3d11".into());
                vf_chain.push(format!("d3d11vpp=scale={scale_str}:scaling-mode=nvidia:format=nv12"));
            }
        } else if use_vsr {
            args.push("--hwdec=d3d11va".into());
            args.push("--gpu-api=d3d11".into());
            args.push("--load-auto-profiles=no".into());
            // 必须使用 format=nv12：在 mpv gpu-next / d3d11 下 format=bgra 会导致 D3D11 CreateShaderResourceView 报 0x80070057 并渲染纯紫屏
            vf_chain.push(format!("d3d11vpp=scale={scale_str}:scaling-mode=nvidia:format=nv12"));
            args.push("--glsl-shaders-clr".into());
        } else {
            args.push("--hwdec=auto-safe".into());
            args.push("--load-auto-profiles=no".into());
        }

        if !vf_chain.is_empty() {
            args.push(format!("--vf={}", vf_chain.join(",")));
        }

        if visual_cfg.cs_tune {
            args.push("--target-trc=srgb".into());
            if !any_vsr {
                // 入门独显（GTX 1650/1050Ti/RX 6400 等）与核显在 120fps 补帧输出时改用轻量 bilinear 呈帧（含 dscale）并跳过重型 RCAS 着色器，
                // 释放 20~40% 显卡呈帧压力（避免双显卡 Optimus 核显呈帧瓶颈与 4GB 显存争抢）；高/中端独显保持 spline36 + RCAS
                if use_interp && matches!(gpu_tier, "entry" | "igpu") {
                    args.push("--scale=bilinear".into());
                    args.push("--cscale=bilinear".into());
                    args.push("--dscale=bilinear".into());
                } else {
                    args.push("--scale=spline36".into());
                    args.push("--cscale=spline36".into());
                    args.push(format!(
                        "--glsl-shader-opts-append=QCOM_SGEDS_ms_RT/STR={:.1}",
                        visual_cfg.qcom_strength
                    ));
                    if assets.rcas_glsl.exists() {
                        args.push(format!(
                            "--glsl-shaders-append={}",
                            to_posix_path(&assets.rcas_glsl)
                        ));
                        args.push(format!(
                            "--glsl-shader-opts-append=cs_rcas/SHARPNESS={:.2}",
                            visual_cfg.rcas_sharpness
                        ));
                    }
                }
            }
            args.push("--deband=no".into());
            args.push(format!("--saturation={}", visual_cfg.saturation));
            args.push(format!("--contrast={}", visual_cfg.contrast));
            args.push(format!("--brightness={}", visual_cfg.brightness));
        }

        args.push(stream_url.to_string());

        let dm_init = json!({
            "enabled": danmaku_cfg.enabled,
            "font_size": danmaku_cfg.font_size,
            "opacity": danmaku_cfg.opacity,
            "area_ratio": danmaku_cfg.area_ratio,
            "duration": danmaku_cfg.duration,
            "max_active": danmaku_cfg.max_active,
            "bold": danmaku_cfg.bold,
            "outline": danmaku_cfg.outline,
            "font_name": danmaku_cfg.font_name,
        })
        .to_string();

        let mut cmd = Command::new(mpv_exe);
        cmd.args(&args)
            .env("VELO_GPU_BACKEND", resolved_backend)
            .env("VELO_GPU_ID", gpu_device_id.to_string())
            .env("VELO_GPU_TIER", gpu_tier)
            .env("VELO_DISPLAY_HZ", display_hz.to_string())
            .env(
                "VELO_ENGINE",
                if matches!(resolved_backend, "mvt" | "svp") {
                    resolved_backend
                } else {
                    engine_cfg.engine.as_str()
                },
            )
            .env("LIVEFLOW_TURBO", if engine_cfg.engine == "drba_lite" { "2" } else { "1" })
            .env("LIVEFLOW_HUD_LOCK", if engine_cfg.hud_lock { "1" } else { "0" })
            .env(
                "LIVEFLOW_PRE_CLEAN_CROSSHAIR",
                if engine_cfg.pre_clean_crosshair { "1" } else { "0" },
            )
            .env("LIVEFLOW_ODD_SHARP", if engine_cfg.odd_sharpness { "1" } else { "0" })
            .env("LIVEFLOW_DM_INIT", dm_init)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("启动 MPV 进程失败: {e}"))?;

        #[cfg(windows)]
        if let Ok(guard) = self.job.lock() {
            if let Some(ref jg) = *guard {
                jg.assign_child(&child);
            }
        }

        let ipc = MpvIpcClient::new(&pipe_name);
        if let Ok(mut guard) = self.inner.lock() {
            guard.proc = Some(child);
            guard.ipc = Some(ipc.clone());
            guard.use_vsr = any_vsr;
            guard.vsr_stacked = use_vsr_stack;
            guard.active_backend = resolved_backend.to_string();
            guard.last_dblclick = 0;
            guard.last_esc = 0;
            guard.last_stats = 0;
            guard.last_mini = 0;
            guard.last_winfs = 0;
        }
        Ok(ipc)
    }

    pub fn stop(&self) {
        let (proc_opt, ipc_opt) = match self.inner.lock() {
            Ok(mut guard) => (guard.proc.take(), guard.ipc.take()),
            Err(_) => return,
        };

        if let Some(ipc) = ipc_opt {
            let _ = ipc.send_command(json!(["quit"]));
        }

        if let Some(mut child) = proc_opt {
            let deadline = std::time::Instant::now() + Duration::from_millis(1200);
            while std::time::Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn shutdown_force(&self) {
        self.stop();
        #[cfg(windows)]
        if let Ok(mut guard) = self.job.lock() {
            if let Some(jg) = guard.take() {
                jg.terminate_all();
                drop(jg);
            }
        }
    }

    pub fn apply_danmaku_config(&self, cfg: &DanmakuConfig) {
        if let Some(ipc) = self.ipc() {
            if self.is_running() {
                ipc.apply_danmaku_config(cfg);
            }
        }
    }

    pub fn apply_visual_patch(&self, patch: &PlayerVisualPatch) {
        let (ipc_opt, use_vsr) = match self.inner.lock() {
            Ok(g) => (g.ipc.clone(), g.use_vsr),
            Err(_) => return,
        };
        if let Some(ipc) = ipc_opt {
            if self.is_running() {
                ipc.apply_visual_patch(patch, use_vsr);
            }
        }
    }

    pub fn poll_shortcuts(&self) -> Vec<&'static str> {
        if !self.is_running() {
            return Vec::new();
        }
        let Some(ipc) = self.ipc() else {
            return Vec::new();
        };

        let mut actions = Vec::new();
        let props = [
            ("user-data/liveflow_dblclick", "toggle_fullscreen", 0usize),
            ("user-data/liveflow_esc", "exit_fullscreen", 1usize),
            ("user-data/liveflow_stats", "toggle_stats", 2usize),
            ("user-data/liveflow_mini", "toggle_mini", 3usize),
            ("user-data/liveflow_winfs", "toggle_window_fs", 4usize),
        ];

        for (prop, action, slot) in props {
            if let Some(val) = ipc
                .get_property(prop)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
            {
                if let Ok(mut guard) = self.inner.lock() {
                    let prev = match slot {
                        0 => &mut guard.last_dblclick,
                        1 => &mut guard.last_esc,
                        2 => &mut guard.last_stats,
                        3 => &mut guard.last_mini,
                        _ => &mut guard.last_winfs,
                    };
                    if val > *prev {
                        *prev = val;
                        actions.push(action);
                    }
                }
            }
        }
        actions
    }

    pub fn read_telemetry(&self) -> Option<RawTelemetry> {
        if !self.is_running() {
            return None;
        }
        let ipc = self.ipc()?;

        let get_f = |p: &str| -> f64 {
            ipc.get_property(p)
                .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
                .unwrap_or(0.0)
        };
        let get_i = |p: &str| -> i64 {
            ipc.get_property(p)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .unwrap_or(0)
        };
        let get_s = |p: &str| -> String {
            ipc.get_property(p)
                .and_then(|v| v.as_str().map(|s| s.to_string()))
                .unwrap_or_default()
        };
        let get_b = |p: &str| -> bool {
            ipc.get_property(p)
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        };

        let vol_raw = ipc
            .get_property("volume")
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
            .unwrap_or(100.0)
            .round() as i32;

        let audio_codec = get_s("audio-codec-name").to_uppercase();
        let audio_rate = get_f("audio-params/samplerate");
        let audio_ch = get_i("audio-params/channel-count");
        let mut audio_parts = Vec::new();
        if !audio_codec.is_empty() {
            audio_parts.push(audio_codec);
        }
        if audio_rate > 0.0 {
            let khz = format!("{:.1}kHz", audio_rate / 1000.0).replace(".0kHz", "kHz");
            audio_parts.push(khz);
        }
        if audio_ch > 0 {
            audio_parts.push(format!("{audio_ch}ch"));
        }

        let mut vfmt = get_s("video-format").to_uppercase();
        if vfmt == "H264" {
            vfmt = "H.264".to_string();
        } else if vfmt == "HEVC" {
            vfmt = "H.265 / HEVC".to_string();
        }

        let avsync_ms = (get_f("avsync") * 1000.0 * 10.0).round() / 10.0;
        let cache_sec = (get_f("demuxer-cache-duration") * 10.0).round() / 10.0;

        Some(RawTelemetry {
            src_fps: (get_f("container-fps") * 10.0).round() / 10.0,
            out_fps: (get_f("estimated-vf-fps") * 10.0).round() / 10.0,
            display_fps: (get_f("display-fps") * 10.0).round() / 10.0,
            width: get_i("video-params/w") as i32,
            height: get_i("video-params/h") as i32,
            dropped_frames: get_i("frame-drop-count"),
            decoder_dropped: get_i("decoder-frame-drop-count"),
            cache_sec,
            avsync_ms,
            video_codec: vfmt,
            pixel_format: get_s("video-params/pixelformat"),
            out_pixel_format: get_s("video-out-params/pixelformat"),
            hwdec: get_s("hwdec-current"),
            colormatrix: get_s("video-params/colormatrix"),
            audio_info: audio_parts.join(" · "),
            volume: vol_raw.clamp(0, 100),
            muted: get_b("mute"),
            paused: get_b("pause"),
        })
    }
}
