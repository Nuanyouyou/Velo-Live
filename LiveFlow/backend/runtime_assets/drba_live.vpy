### 流帧 Velo 多显卡自适应 DRBA v2 实时补帧脚本（支持 NVIDIA TensorRT + AMD/Intel DirectML）
### 支持通过环境变量热配置（零侵入用户本地 mpv_PlayKit）：
###   VELO_GPU_BACKEND            : "auto" | "trt" (NVIDIA TensorRT) | "dml" (AMD/Intel/N卡 DirectML)
###   VELO_GPU_ID                 : 显卡索引（默认 0，双显卡笔记本由 Velo 自动传入独显 DXGI 索引）
###   LIVEFLOW_TURBO              : "1" = 全分辨率 scale=1.0 光流；"2" = scale=0.5 轻量模式
###   LIVEFLOW_HUD_LOCK           : "1" 开启 CS 准星与静态 HUD 防抖锁 / "0" 关闭
###   LIVEFLOW_PRE_CLEAN_CROSSHAIR: "1" 补帧前预擦除中心 96x96 准星消除残影 / "0" 关闭
###   LIVEFLOW_ODD_SHARP          : "1" 奇数插值帧锐度补偿 / "0" 关闭

import os
import subprocess
import vapoursynth as vs
from vapoursynth import core
import k7sfunc as k7f

# 防止首次编译 TensorRT 缓存时弹出 trtexec.exe 黑色控制台窗口
if os.name == "nt":
    _orig_popen = subprocess.Popen

    class _SilentPopen(_orig_popen):
        def __init__(self, *args, **kwargs):
            kwargs["creationflags"] = kwargs.get("creationflags", 0) | 0x08000000
            super().__init__(*args, **kwargs)

    subprocess.Popen = _SilentPopen


def _env_bool(name: str, default: bool) -> bool:
    raw = os.environ.get(name)
    if raw is None:
        return default
    return raw.strip().lower() in {"1", "true", "yes", "on"}


def _env_int(name: str, default: int) -> int:
    raw = os.environ.get(name)
    if raw is None:
        return default
    try:
        return int(raw.strip())
    except ValueError:
        return default


def _env_str(name: str, default: str) -> str:
    raw = os.environ.get(name)
    if raw is None or not raw.strip():
        return default
    return raw.strip().lower()


def _resolve_backend() -> str:
    req = _env_str("VELO_GPU_BACKEND", "auto")
    has_trt = hasattr(core, "trt")
    has_ort = hasattr(core, "ort")
    if req == "trt" and has_trt:
        return "trt"
    if req == "dml" and has_ort:
        return "dml"
    if has_trt:
        return "trt"
    if has_ort:
        return "dml"
    raise vs.Error("未检测到 TensorRT (vstrt) 或 DirectML (vsort) 插件，请通过流帧 Velo 引擎向导补齐组件")


core.num_threads = k7f.vs_t_dft
clip = video_in

Backend = _resolve_backend()
H_Pre = 1080
Model = 2
Turbo_HighFps = _env_int("LIVEFLOW_TURBO", 1)
Fps_Num = 2
Fps_Den = 1
Sc_Mode = 1
Gpu = max(0, min(2, _env_int("VELO_GPU_ID", 0)))
Gpu_T = 2
Ws_Size = 0
Lk_Fmt = False
Enable_Hud_Lock = _env_bool("LIVEFLOW_HUD_LOCK", True)
Pre_Clean_Crosshair = _env_bool("LIVEFLOW_PRE_CLEAN_CROSSHAIR", True)
Recover_Odd_Sharpness = _env_bool("LIVEFLOW_ODD_SHARP", True)

fps_in = container_fps if (isinstance(container_fps, (int, float)) and container_fps > 0) else 60.0

# 语音连麦厅 / 静态占位低帧低分辨率流（如 B站聊天室 100x178 或 <=15fps）跳过 AI 补帧，避免徒耗算力与画质二次缩放
if fps_in <= 15.0 or min(clip.width, clip.height) < 240:
    clip.set_output()
else:
    # 竖屏高清直播（如 1080x1920 / 720x1280）：先转置为横屏（1920x1080）再进入管线，
    # 既完整保留原生 1080p 竖屏清晰度（不再被压成 606x1080），又 100% 复用 1920x1080 TensorRT 缓存。
    _is_portrait = clip.height > clip.width
    if _is_portrait:
        clip = core.std.Transpose(clip)

    ret = k7f.FPS_CTRL(clip, fps_in=fps_in, fps_max=65.0, fps_ret=True)
    clip = k7f.FMT_CTRL(clip, h_max=H_Pre, fmt_pix=1 if Lk_Fmt else 0)

    # TensorRT 模式将任意分辨率统一规整到 1920x1080，确保 100% 复用已编译 .engine 缓存秒开不黑屏；
    # DirectML 模式无需预编译静态形状，保持原始清晰度（如 720p 直接按 720p 推理，AMD/Intel 提速 2 倍+）。
    _pad_l = _pad_r = _pad_t = _pad_b = 0
    if Backend == "trt" and (clip.width != 1920 or clip.height != 1080):
        _scale = min(1920.0 / clip.width, 1080.0 / clip.height)
        _tw = max(320, min(1920, (int(round(clip.width * _scale)) // 2) * 2))
        _th = max(240, min(1080, (int(round(clip.height * _scale)) // 2) * 2))
        if abs(_tw - 1920) <= 4 and abs(_th - 1080) <= 4:
            _tw, _th = 1920, 1080
        clip = core.resize.Spline36(clip, width=_tw, height=_th)
        if _tw < 1920 or _th < 1080:
            _pad_l = ((1920 - _tw) // 4) * 2
            _pad_r = 1920 - _tw - _pad_l
            _pad_t = ((1080 - _th) // 4) * 2
            _pad_b = 1080 - _th - _pad_t
            clip = core.std.AddBorders(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)

    turbo_mode = Turbo_HighFps if fps_in > 35 else 1

    def _resolve_available_turbo(backend: str, requested_turbo: int) -> int:
        """自动核验本地 models/drba/ 实际存在的 ONNX 模型文件，避免标准版(仅含 scale_ap_fp16)请求 turbo=1 时报错。"""
        try:
            if backend == "dml":
                plg_dir = os.path.dirname(core.ort.Version()["path"]).decode("utf-8", errors="ignore")
                suffix = "_fp16.onnx"
            else:
                plg_dir = os.path.dirname(core.trt.Version()["path"]).decode("utf-8", errors="ignore")
                suffix = ".onnx"
            mdl_dir = os.path.join(plg_dir, "models", "drba")
            prefix = "distilDRBA_v2_lite" if Model == 2 else "distilDRBA_v1"
            has_t1 = os.path.exists(os.path.join(mdl_dir, f"{prefix}_ap{suffix}"))
            has_t2 = os.path.exists(os.path.join(mdl_dir, f"{prefix}_scale_ap{suffix}"))
            if requested_turbo == 1 and not has_t1 and has_t2:
                return 2
            if requested_turbo == 2 and not has_t2 and has_t1:
                return 1
        except Exception:
            pass
        return requested_turbo

    turbo_mode = _resolve_available_turbo(Backend, turbo_mode)

    def run_drba(src_clip):
        if Backend == "trt":
            return k7f.DRBA_NV(
                src_clip,
                model=Model,
                int8_qnt=False,
                turbo=turbo_mode,
                fps_in=fps_in,
                fps_num=Fps_Num,
                fps_den=Fps_Den,
                sc_mode=Sc_Mode,
                gpu=Gpu,
                gpu_t=Gpu_T,
                ws_size=Ws_Size,
            )
        return k7f.DRBA_DML(
            src_clip,
            model=Model,
            turbo=turbo_mode,
            fps_in=fps_in,
            fps_num=Fps_Num,
            fps_den=Fps_Den,
            sc_mode=Sc_Mode,
            gpu=Gpu,
            gpu_t=Gpu_T,
        )

    can_lock = (
        Enable_Hud_Lock
        and hasattr(core, "akarin")
        and Fps_Num == 2
        and Fps_Den == 1
        and clip.format.color_family == vs.YUV
        and clip.format.bits_per_sample == 8
        and clip.width >= 320
        and clip.height >= 240
    )

    if can_lock:
        n_frames = clip.num_frames
        prev = clip
        prev0 = clip.std.DuplicateFrames(frames=0).std.Trim(last=n_frames - 1)
        nxt = clip.std.DuplicateFrames(frames=n_frames - 1).std.Trim(first=1)
        sub_w = clip.format.subsampling_w
        sub_h = clip.format.subsampling_h

        py0 = prev0.std.ShufflePlanes(0, vs.GRAY)
        py = prev.std.ShufflePlanes(0, vs.GRAY)
        ny = nxt.std.ShufflePlanes(0, vs.GRAY)

        # 全局统一、无区域特化的严格静态检测（连续 3 帧亮度差 <= 3 + 3x3 形态学开运算去孤立噪点）：
        # 绝不对顶部/底部做区域划分，零接缝、不影响任何直播布局，且避免把移动低对比度纹理误判为静态
        raw_static_y = core.akarin.Expr([py0, py, ny], "x y - abs 3 <= y z - abs 3 <= and 255 0 ?")
        static_y = raw_static_y.std.Minimum().std.Maximum()
        static_y_soft = static_y.std.BoxBlur(hradius=1, vradius=1, hpasses=1, vpasses=1)

        if Pre_Clean_Crosshair and not _is_portrait:
            cw, ch = 96, 96
            cx = ((clip.width - cw) // 2 // 2) * 2
            cy = ((clip.height - ch) // 2 // 2) * 2

            center_src = clip.std.Crop(left=cx, top=cy, right=clip.width - cx - cw, bottom=clip.height - cy - ch)
            center_static_y = raw_static_y.std.Crop(left=cx, top=cy, right=clip.width - cx - cw, bottom=clip.height - cy - ch)
            center_ch_mask = center_static_y.std.Maximum().std.Maximum()
            center_ch_mask_uv = core.resize.Bilinear(center_ch_mask, width=cw >> sub_w, height=ch >> sub_h)

            center_bg = center_src.std.BoxBlur(hradius=6, vradius=6, hpasses=2, vpasses=2)
            center_clean_y = core.akarin.Expr(
                [center_src.std.ShufflePlanes(0, vs.GRAY), center_bg.std.ShufflePlanes(0, vs.GRAY), center_ch_mask],
                "z 128 > x y - abs 12 > and y x ?",
            )
            center_clean_u = core.akarin.Expr(
                [center_src.std.ShufflePlanes(1, vs.GRAY), center_bg.std.ShufflePlanes(1, vs.GRAY), center_ch_mask_uv],
                "z 64 > y x ?",
            )
            center_clean_v = core.akarin.Expr(
                [center_src.std.ShufflePlanes(2, vs.GRAY), center_bg.std.ShufflePlanes(2, vs.GRAY), center_ch_mask_uv],
                "z 64 > y x ?",
            )
            center_clean = core.std.ShufflePlanes([center_clean_y, center_clean_u, center_clean_v], [0, 0, 0], vs.YUV)

            top_part = clip.std.Crop(bottom=clip.height - cy)
            bot_part = clip.std.Crop(top=cy + ch)
            mid_band = clip.std.Crop(top=cy, bottom=clip.height - cy - ch)
            mid_row = core.std.StackHorizontal([
                mid_band.std.Crop(right=clip.width - cx),
                center_clean,
                mid_band.std.Crop(left=cx + cw),
            ])
            drba_in = core.std.StackVertical([top_part, mid_row, bot_part])
        else:
            drba_in = clip

        drba_out = run_drba(drba_in)

        even = drba_out.std.SelectEvery(cycle=2, offsets=0)
        even_orig = core.std.CopyFrameProps(clip, even)
        interp = drba_out.std.SelectEvery(cycle=2, offsets=1)
        static_uv_soft = core.resize.Bilinear(static_y_soft, width=clip.width >> sub_w, height=clip.height >> sub_h)

        pu = prev.std.ShufflePlanes(1, vs.GRAY)
        pv = prev.std.ShufflePlanes(2, vs.GRAY)

        interp_y = interp.std.ShufflePlanes(0, vs.GRAY)
        if Recover_Odd_Sharpness:
            interp_y = interp_y.std.Convolution(matrix=[0, -1, 0, -1, 28, -1, 0, -1, 0], divisor=24)

        # 静态区直接锁定至清晰原帧 prev（彻底摒弃 0.5*(prev+next) 双帧糊影），经由羽化掩码平滑过渡
        fixed_y = core.akarin.Expr([interp_y, py, static_y_soft], "z 255 / y * 1 z 255 / - x * +")
        fixed_u = core.akarin.Expr([interp.std.ShufflePlanes(1, vs.GRAY), pu, static_uv_soft], "z 255 / y * 1 z 255 / - x * +")
        fixed_v = core.akarin.Expr([interp.std.ShufflePlanes(2, vs.GRAY), pv, static_uv_soft], "z 255 / y * 1 z 255 / - x * +")
        fixed_odd = core.std.CopyFrameProps(
            core.std.ShufflePlanes([fixed_y, fixed_u, fixed_v], [0, 0, 0], vs.YUV),
            interp,
        )

        clip = core.std.Interleave([even_orig, fixed_odd])
    else:
        clip = run_drba(clip)

    if _pad_l or _pad_r or _pad_t or _pad_b:
        clip = core.std.Crop(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)

    if _is_portrait:
        clip = core.std.Transpose(clip)

    clip.set_output()
