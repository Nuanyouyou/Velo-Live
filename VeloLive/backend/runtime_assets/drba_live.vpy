### 流帧 Velo 多显卡自适应 DRBA v2 实时补帧脚本（支持 NVIDIA TensorRT + AMD/Intel/GTX DirectML 混合高画质）
### 支持通过环境变量热配置（零侵入用户本地 mpv_PlayKit）：
###   VELO_GPU_BACKEND            : "auto" | "trt" (NVIDIA TensorRT) | "dml" (AMD/Intel/N卡 DirectML)
###   VELO_GPU_ID                 : 显卡索引（默认 0，双显卡笔记本由 Velo 自动传入原生 DXGI 索引）
###   VELO_GPU_TIER               : "high" | "mid" | "entry" | "igpu"（按显卡档位自适应 DirectML 混合分辨率）
###   VELO_DISPLAY_HZ             : 显示器刷新率（<=75Hz 时 60fps 源自动原画直出省电零卡顿，30fps 仍补帧至 60fps）
###   LIVEFLOW_TURBO              : "1" = 全分辨率 1080p DRBA 清晰倍帧；"2" = DRBA 轻量（TRT 720p 混合奇数帧，吞吐翻倍）
###   LIVEFLOW_HUD_LOCK           : "1" 开启全局静态 HUD/文字原画锁定 / "0" 关闭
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


def _fit_len(c: vs.VideoNode, target_len: int) -> vs.VideoNode:
    if c.num_frames == target_len:
        return c
    if c.num_frames > target_len:
        return c.std.Trim(last=target_len - 1)
    pad = target_len - c.num_frames
    return c + c.std.Trim(first=c.num_frames - 1).std.Loop(pad)


core.num_threads = k7f.vs_t_dft
clip = video_in

Backend = _resolve_backend()
Gpu_Tier = _env_str("VELO_GPU_TIER", "high")
Display_Hz = _env_int("VELO_DISPLAY_HZ", 120)
H_Pre = 1080
Model = 2
Turbo_HighFps = _env_int("LIVEFLOW_TURBO", 1)
Fps_Num = 2
Fps_Den = 1
Sc_Mode = 1
Gpu = max(0, min(2, _env_int("VELO_GPU_ID", 0)))
# 入门独显（如 GTX 1650 4GB）与核显（如 AMD 780M）强制单流 Gpu_T=1：
# 显存占用直接减半避免 4GB 卡爆显存掉帧，同时防止核显并发 DirectML 瞬态拉扯引发驱动复位
Is_Light_Gpu = Gpu_Tier in {"entry", "igpu"}
Gpu_T = 1 if Is_Light_Gpu else 2
Ws_Size = 0
Lk_Fmt = False
Enable_Hud_Lock = _env_bool("LIVEFLOW_HUD_LOCK", True)
Pre_Clean_Crosshair = _env_bool("LIVEFLOW_PRE_CLEAN_CROSSHAIR", True)
Recover_Odd_Sharpness = _env_bool("LIVEFLOW_ODD_SHARP", True)

fps_in = float(container_fps) if (isinstance(container_fps, (int, float)) and container_fps > 0) else 60.0
# 某些 FLV 直播流容器头会虚标 1000fps 时基，规范化为 60fps 避免误触发超帧率中止
if fps_in > 125.0:
    fps_in = 60.0

# 1. 语音连麦厅 / 静态占位低帧低分辨率流 / 已经超过 65fps 的原生高刷流跳过 AI 补帧
# 2. 60Hz/75Hz 显示器观看 50~60fps 直播时自动原画直出；30fps 直播仍正常补帧至 60fps
if (
    fps_in <= 15.0
    or fps_in > 65.0
    or min(clip.width, clip.height) < 240
    or (0 < Display_Hz <= 75 and fps_in >= 48.0)
):
    clip.set_output()
else:
    # 竖屏高清直播先转置为横屏进入管线，保留原生 1080p 清晰度并 100% 复用 1920x1080 TRT 缓存；
    # 偶数原画帧直接保留竖屏原帧，仅对 60fps 奇数插值帧做单次转置，将竖屏 CPU 转置开销直接减半！
    _is_portrait = clip.height > clip.width
    _portrait_orig = None
    if _is_portrait:
        _portrait_orig = clip
        clip = core.std.Transpose(clip)

    ret = k7f.FPS_CTRL(clip, fps_in=fps_in, fps_max=65.0, fps_ret=True)
    if clip.height > H_Pre:
        # 1440p 原画流在入门主机上用高速 Bilinear 降至 1080p，避免 FMT_CTRL Bicubic 抢占 CPU
        if Is_Light_Gpu:
            _w_pre = max(320, (int(round(clip.width * (float(H_Pre) / clip.height))) // 2) * 2)
            clip = core.resize.Bilinear(clip, width=_w_pre, height=H_Pre)
            if _portrait_orig is not None:
                _portrait_orig = core.resize.Bilinear(_portrait_orig, width=H_Pre, height=_w_pre)
        else:
            clip = k7f.FMT_CTRL(clip, h_max=H_Pre, fmt_pix=1 if Lk_Fmt else 0)
            if _portrait_orig is not None:
                _portrait_orig = core.std.Transpose(clip)
    else:
        clip = k7f.FMT_CTRL(clip, h_max=H_Pre, fmt_pix=1 if Lk_Fmt else 0)
        if _portrait_orig is not None and _portrait_orig.format.id != clip.format.id:
            _portrait_orig = core.std.Transpose(clip)

    _pad_l = _pad_r = _pad_t = _pad_b = 0
    _raw_landscape = clip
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

    # 混合全分辨率高画质策略：
    # - 高/中端 RTX TensorRT：DRBA 2× (turbo=1) 全分辨率 1080p，DRBA 轻量 (turbo=2) 1080p 原画偶数帧 + 720p AI 奇数帧
    # - 入门卡（如 GTX 1650 手动选 TRT）：1080p 原画偶数帧 + 540p(清晰)/384p(轻量) AI 奇数帧，单流 Gpu_T=1
    # - DirectML：
    #   * 入门卡/核显（GTX 1650/RX 6400/780M）采用 128px 瓦片整除零浪费尺寸：
    #     - DRBA 轻量：640x384（恰好 5x3 个 128px 瓦片，相比 768x432->768x512 减少 37.5% 无效算力！）
    #     - DRBA 2×：768x384（恰好 6x3 个 128px 瓦片）
    #   * 中/高配 DirectML（RX 6600+/7800XT/Arc A770/GTX 1660+）：540p/720p/810p 混合管线
    _hybrid_w = 0
    _hybrid_h = 0
    if Backend == "trt":
        if fps_in > 35 and Fps_Num == 2 and Fps_Den == 1:
            if Is_Light_Gpu:
                _hybrid_w, _hybrid_h = (640, 384) if Turbo_HighFps == 2 else (960, 540)
            elif Turbo_HighFps == 2:
                _hybrid_w, _hybrid_h = 1280, 720
    elif Backend == "dml":
        if fps_in > 35:
            if Gpu_Tier == "high":
                _dml_ai_h = 720 if Turbo_HighFps == 2 else 810
            elif Gpu_Tier == "mid":
                _dml_ai_h = 512 if Turbo_HighFps == 2 else 640
            else:
                # 128px 瓦片零填充对齐（DRBA scale_ap tile_size=128）：384=3*128，640=5*128，768=6*128
                if Fps_Num == 2 and Fps_Den == 1 and clip.height > 384:
                    _hybrid_h = 384
                    _hybrid_w = 640 if Turbo_HighFps == 2 else 768
                _dml_ai_h = 0
        else:
            if Gpu_Tier in {"high", "mid"}:
                _dml_ai_h = 720 if Turbo_HighFps == 2 else 1080
            else:
                _dml_ai_h = 512 if Turbo_HighFps == 2 else 640
        if _hybrid_h == 0 and _dml_ai_h > 0 and Fps_Num == 2 and Fps_Den == 1 and clip.height > _dml_ai_h:
            _hybrid_h = (_dml_ai_h // 2) * 2
            _hybrid_w = max(320, (int(round(clip.width * (_hybrid_h / clip.height))) // 8) * 8)

    _use_hybrid = _hybrid_w > 0 and _hybrid_h > 0

    if (Backend == "dml" or Is_Light_Gpu) and fps_in > 35:
        Sc_Mode = 0
        turbo_mode = 2
    else:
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

    if can_lock or _use_hybrid:
        n_frames = clip.num_frames
        prev = clip
        sub_w = clip.format.subsampling_w
        sub_h = clip.format.subsampling_h

        if can_lock:
            prev0 = clip.std.DuplicateFrames(frames=0).std.Trim(last=n_frames - 1)
            nxt = clip.std.DuplicateFrames(frames=n_frames - 1).std.Trim(first=1)
            py0 = prev0.std.ShufflePlanes(0, vs.GRAY)
            py = prev.std.ShufflePlanes(0, vs.GRAY)
            ny = nxt.std.ShufflePlanes(0, vs.GRAY)

            # 全局统一、无区域特化的严格静态检测（连续 3 帧亮度差 <= 3 + 3x3 形态学开运算去噪 + 羽化）
            raw_static_y = core.akarin.Expr([py0, py, ny], "x y - abs 3 <= y z - abs 3 <= and 255 0 ?")
            static_y_soft = raw_static_y.std.Minimum().std.Maximum().std.BoxBlur(hradius=1, vradius=1, hpasses=1, vpasses=1)

        ai_src = clip
        if can_lock and Pre_Clean_Crosshair and not _is_portrait and Backend == "trt":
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
            ai_src = core.std.StackVertical([top_part, mid_row, bot_part])

        if _use_hybrid:
            drba_in = core.resize.Bilinear(ai_src, width=_hybrid_w, height=_hybrid_h)
            drba_out = run_drba(drba_in)
            even_meta = drba_out.std.SelectEvery(cycle=2, offsets=0)
            odd_raw = drba_out.std.SelectEvery(cycle=2, offsets=1)
            interp = core.resize.Bilinear(odd_raw, width=clip.width, height=clip.height)
            interp = core.std.CopyFrameProps(interp, odd_raw)
        else:
            drba_out = run_drba(ai_src)
            even_meta = drba_out.std.SelectEvery(cycle=2, offsets=0)
            interp = drba_out.std.SelectEvery(cycle=2, offsets=1)

        # 零像素浪费：直接使用原画 clip 作为偶数帧（不触发对 even_meta 的 YUV->RGBH->YUV 冗余求值），仅继承其帧率元数据
        even_orig = _fit_len(clip, even_meta.num_frames)
        if even_meta.fps_num > 0 and even_meta.fps_den > 0:
            even_orig = core.std.AssumeFPS(even_orig, src=even_meta)

        if can_lock:
            odd_len = interp.num_frames
            prev_o = _fit_len(prev, odd_len)
            sy_o = _fit_len(static_y_soft, odd_len)

            if Recover_Odd_Sharpness and not Is_Light_Gpu:
                interp_y = interp.std.ShufflePlanes(0, vs.GRAY).std.Convolution(
                    matrix=[0, -1, 0, -1, 28, -1, 0, -1, 0], divisor=24
                )
                interp_sharp = core.std.ShufflePlanes([interp_y, interp], [0, 1, 2], vs.YUV)
            else:
                interp_sharp = interp

            # 单遍 AVX2 原生 C++ MaskedMerge 同步锁定 Y/U/V 静态区至清晰原帧 prev（100% 原始分辨率锐度）
            odd_final = core.std.CopyFrameProps(
                core.std.MaskedMerge(interp_sharp, prev_o, sy_o, first_plane=True),
                interp,
            )
        else:
            odd_final = interp

        if _pad_l or _pad_r or _pad_t or _pad_b:
            odd_final = core.std.Crop(odd_final, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)
            even_orig = _fit_len(_raw_landscape, even_meta.num_frames)
            if even_orig.width != odd_final.width or even_orig.height != odd_final.height:
                even_orig = core.std.Crop(_fit_len(clip, even_meta.num_frames), left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)

        if _is_portrait:
            # 竖屏零冗余转置：偶数帧直接用原生竖屏帧，仅转置 60fps 奇数插值帧，CPU 转置开销减半
            odd_final = core.std.Transpose(odd_final)
            if _portrait_orig is not None and _portrait_orig.width == odd_final.width and _portrait_orig.height == odd_final.height:
                even_orig = _fit_len(_portrait_orig, even_meta.num_frames)
            else:
                even_orig = core.std.Transpose(even_orig)

        if even_meta.fps_num > 0 and even_meta.fps_den > 0:
            even_orig = core.std.AssumeFPS(even_orig, src=even_meta)
            odd_final = core.std.AssumeFPS(odd_final, src=even_meta)

        clip = core.std.Interleave([even_orig, odd_final])
    else:
        clip = run_drba(clip)
        if _pad_l or _pad_r or _pad_t or _pad_b:
            clip = core.std.Crop(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)
        if _is_portrait:
            clip = core.std.Transpose(clip)

    clip.set_output()
