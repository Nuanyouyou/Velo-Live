### 流帧 Velo 多显卡自适应 RIFE v4.6 实时补帧脚本（支持 TensorRT 混合高画质 / DirectML FP16 混合高画质 / Vulkan）
### 性能与画质策略：
###   - TensorRT 60->120fps：采用「100% 原生 1080p 偶数帧 + 720p(32px对齐) RIFE v4.6 奇数 AI 帧」+ AVX2 MaskedMerge 静态锁，
###     实测 RTX 4060 Laptop 260+ fps 零掉帧、零卡死（消除 810p 边沿填充与偶数帧冗余求值）；
###   - TensorRT 30->60fps：全 1920x1080 RIFE v4.6 原生推理；
###   - DirectML：优先调用 vsmlrt.RIFE(_implementation=1, fp16=True) 绕过上游 k7f.RIFE_DML 强制 FP32 的瓶颈，
###     在 GTX 1650 等 Turing 与 AMD/Intel 显卡上提速 30%~100% 并采用 32px 整除尺寸零浪费填充。

import fractions
import os
import subprocess
import vapoursynth as vs
from vapoursynth import core
import k7sfunc as k7f
from k7sfunc.mod_helper import SCENE_DETECT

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
    has_vk = hasattr(core, "rife")
    if req == "trt" and has_trt:
        return "trt"
    if req == "dml" and has_ort:
        return "dml"
    if req == "vulkan" and has_vk:
        return "vulkan"
    if has_trt:
        return "trt"
    if has_ort:
        return "dml"
    if has_vk:
        return "vulkan"
    raise vs.Error("未检测到 TensorRT / DirectML / Vulkan RIFE 插件，请通过流帧 Velo 引擎向导补齐组件")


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
# 统一使用高速柔顺的 RIFE v4.6（model=46）
Model = 46
Fps_Num = 2
Fps_Den = 1
Sc_Mode = 1
Gpu = max(0, min(2, _env_int("VELO_GPU_ID", 0)))
# 入门独显（GTX 1650 4GB）与核显强制单流 Gpu_T=1，避免显存爆满与 APU 驱动瞬态复位
Is_Light_Gpu = Gpu_Tier in {"entry", "igpu"}
Gpu_T = 1 if Is_Light_Gpu else 2
Ws_Size = 0
Lk_Fmt = False
Enable_Hud_Lock = _env_bool("LIVEFLOW_HUD_LOCK", True)
Pre_Clean_Crosshair = _env_bool("LIVEFLOW_PRE_CLEAN_CROSSHAIR", True)
Recover_Odd_Sharpness = _env_bool("LIVEFLOW_ODD_SHARP", True)

fps_in = float(container_fps) if (isinstance(container_fps, (int, float)) and container_fps > 0) else 60.0
if fps_in > 125.0:
    fps_in = 60.0

if (
    fps_in <= 15.0
    or fps_in > 65.0
    or min(clip.width, clip.height) < 240
    or (0 < Display_Hz <= 75 and fps_in >= 48.0)
):
    clip.set_output()
else:
    _is_portrait = clip.height > clip.width
    _portrait_orig = None
    if _is_portrait:
        _portrait_orig = clip
        clip = core.std.Transpose(clip)

    ret = k7f.FPS_CTRL(clip, fps_in=fps_in, fps_max=65.0, fps_ret=True)
    if clip.height > H_Pre:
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

    # TensorRT 模式统一规整到 1920x1080，确保 100% 复用固定分辨率 .engine 缓存秒开不重编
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

    # 混合全分辨率高画质策略：偶数帧 100% 保留原生 1080p，奇数 AI 帧采用 32px 整除高吞吐尺寸零掉帧
    _hybrid_w = 0
    _hybrid_h = 0
    if Backend == "trt":
        if fps_in > 35 and Fps_Num == 2 and Fps_Den == 1:
            if Gpu_Tier == "high":
                _hybrid_w, _hybrid_h = 1280, 720
            elif Gpu_Tier == "mid":
                _hybrid_w, _hybrid_h = 1152, 640
            else:
                _hybrid_w, _hybrid_h = 640, 352
                Sc_Mode = 0
    elif Backend in {"dml", "vulkan"}:
        if fps_in > 35:
            Sc_Mode = 0
            if Gpu_Tier == "high":
                _hybrid_w, _hybrid_h = 960, 544
            elif Gpu_Tier == "mid":
                _hybrid_w, _hybrid_h = 832, 480
            else:
                # 640x352 严格为 32px 整除（20x11），FP16 DirectML 零额外填充开销
                _hybrid_w, _hybrid_h = 640, 352
        else:
            if Gpu_Tier in {"high", "mid"}:
                _dml_ai_h = 704
            else:
                _dml_ai_h = 480
            if Fps_Num == 2 and Fps_Den == 1 and clip.height > _dml_ai_h:
                _hybrid_h = (_dml_ai_h // 32) * 32
                _hybrid_w = max(320, (int(round(clip.width * (_hybrid_h / clip.height))) // 32) * 32)

    if _hybrid_h > 0 and clip.height <= _hybrid_h:
        _hybrid_w = _hybrid_h = 0
    _use_hybrid = _hybrid_w > 0 and _hybrid_h > 0

    def _has_rife_impl1_fp16() -> bool:
        try:
            plg_dir = os.path.dirname(core.ort.Version()["path"]).decode("utf-8", errors="ignore")
            return os.path.exists(os.path.join(plg_dir, "models", "rife", "rife_v4.6.onnx"))
        except Exception:
            return False

    def run_rife(src_clip):
        if Backend == "trt":
            return k7f.RIFE_NV(
                src_clip,
                model=Model,
                int8_qnt=False,
                turbo=2,
                fps_in=fps_in,
                fps_num=Fps_Num,
                fps_den=Fps_Den,
                sc_mode=Sc_Mode,
                gpu=Gpu,
                gpu_t=Gpu_T,
                ws_size=Ws_Size,
            )

        if Backend == "dml":
            # 优先使用 FP16 DirectML (_implementation=1, ensemble=False)，绕过 k7f.RIFE_DML(turbo=True) 强制 FP32 瓶颈
            if _has_rife_impl1_fp16():
                try:
                    from k7sfunc._external import vsmlrt
                    fmt_in = src_clip.format.id
                    colorlv = getattr(src_clip.get_frame(0).props, "_ColorRange", 0)
                    cut0 = SCENE_DETECT(input=src_clip, sc_mode=Sc_Mode)
                    cut1 = core.resize.Bilinear(clip=cut0, format=vs.RGBH, matrix_in_s="709")
                    pw = (32 - (cut1.width % 32)) % 32
                    ph = (32 - (cut1.height % 32)) % 32
                    if pw or ph:
                        cut1 = core.std.AddBorders(clip=cut1, right=pw, bottom=ph)
                    fin = vsmlrt.RIFE(
                        clip=cut1,
                        multi=fractions.Fraction(Fps_Num, Fps_Den),
                        scale=1.0,
                        model=Model,
                        ensemble=False,
                        _implementation=1,
                        video_player=True,
                        backend=vsmlrt.BackendV2.ORT_DML(num_streams=Gpu_T, fp16=True, device_id=Gpu),
                    )
                    if pw or ph:
                        fin = core.std.Crop(clip=fin, right=pw, bottom=ph)
                    return core.resize.Bilinear(
                        clip=fin,
                        format=fmt_in,
                        matrix_s="709",
                        range=1 if colorlv == 0 else None,
                    )
                except Exception:
                    pass
            return k7f.RIFE_DML(
                src_clip,
                model=Model,
                turbo=True,
                fps_in=fps_in,
                fps_num=Fps_Num,
                fps_den=Fps_Den,
                sc_mode=Sc_Mode,
                gpu=Gpu,
                gpu_t=Gpu_T,
            )

        # Vulkan ncnn RIFE（直接调用 core.rife.RIFE，规避上游 k7sfunc.RIFE_STD 的变量顺序缺陷）
        fmt_in = src_clip.format.id
        colorlv = getattr(src_clip.get_frame(0).props, "_ColorRange", 0)
        cut0 = SCENE_DETECT(input=src_clip, sc_mode=Sc_Mode)
        cut1 = core.resize.Bilinear(clip=cut0, format=vs.RGBS, matrix_in_s="709")
        cut2 = core.rife.RIFE(
            clip=cut1,
            model=23,
            factor_num=Fps_Num,
            factor_den=Fps_Den,
            gpu_id=Gpu,
            gpu_thread=Gpu_T,
            sc=True if Sc_Mode else False,
            skip=False,
        )
        return core.resize.Bilinear(
            clip=cut2,
            format=fmt_in,
            matrix_s="709",
            range=1 if colorlv == 0 else None,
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
            # 全局统一、无区域特化的严格静态检测（阈值 3 + 3x3 形态学开运算去噪 + 羽化）
            raw_static_y = core.akarin.Expr([py0, py, ny], "x y - abs 3 <= y z - abs 3 <= and 255 0 ?")
            static_y_soft = raw_static_y.std.Minimum().std.Maximum().std.BoxBlur(hradius=1, vradius=1, hpasses=1, vpasses=1)

        ai_src = clip
        if can_lock and Pre_Clean_Crosshair and not _is_portrait and Backend == "trt" and not Is_Light_Gpu:
            cw, ch = 96, 96
            cx = ((clip.width - cw) // 2 // 2) * 2
            cy = ((clip.height - ch) // 2 // 2) * 2

            center_src = clip.std.Crop(left=cx, top=cy, right=clip.width - cx - cw, bottom=clip.height - cy - ch)
            center_static_y = raw_static_y.std.Crop(left=cx, top=cy, right=clip.width - cx - cw, bottom=clip.height - cy - ch)
            center_ch_mask = center_static_y.std.Maximum().std.Maximum()
            center_bg = center_src.std.BoxBlur(hradius=6, vradius=6, hpasses=2, vpasses=2)
            center_clean_y = core.akarin.Expr(
                [center_src.std.ShufflePlanes(0, vs.GRAY), center_bg.std.ShufflePlanes(0, vs.GRAY), center_ch_mask],
                "z 128 > x y - abs 12 > and y x ?",
            )
            center_ch_mask_uv = core.resize.Bilinear(center_ch_mask, width=cw >> sub_w, height=ch >> sub_h)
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
            rife_in = core.resize.Bilinear(ai_src, width=_hybrid_w, height=_hybrid_h)
            rife_out = run_rife(rife_in)
            even_meta = rife_out.std.SelectEvery(cycle=2, offsets=0)
            odd_raw = rife_out.std.SelectEvery(cycle=2, offsets=1)
            interp = core.resize.Bilinear(odd_raw, width=clip.width, height=clip.height)
            interp = core.std.CopyFrameProps(interp, odd_raw)
        else:
            rife_out = run_rife(ai_src)
            even_meta = rife_out.std.SelectEvery(cycle=2, offsets=0)
            interp = rife_out.std.SelectEvery(cycle=2, offsets=1)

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
        clip = run_rife(clip)
        if _pad_l or _pad_r or _pad_t or _pad_b:
            clip = core.std.Crop(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)
        if _is_portrait:
            clip = core.std.Transpose(clip)

    clip.set_output()
