### 流帧 Velo 多显卡自适应 RIFE v4.6 / v4.26 实时补帧脚本（支持 TensorRT / DirectML 混合高画质 / Vulkan）

import fractions
import math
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
Model = 46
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


def _resolve_best_rife_model(backend: str) -> int:
    """TensorRT 下优先选用边缘更锐利的 RIFE v4.26；DirectML 下优先轻量高速的 RIFE v4.6 以保证实时帧率。"""
    if backend != "trt":
        return 46
    try:
        if hasattr(core, "trt"):
            plg_dir = os.path.dirname(core.trt.Version()["path"]).decode("utf-8", errors="ignore")
            for sub in ("rife_v2", "rife"):
                if os.path.exists(os.path.join(plg_dir, "models", sub, "rife_v4.26.onnx")):
                    return 426
    except Exception:
        pass
    return 46


Model = _resolve_best_rife_model(Backend)

fps_in = container_fps if (isinstance(container_fps, (int, float)) and container_fps > 0) else 60.0

if (
    fps_in <= 15.0
    or min(clip.width, clip.height) < 240
    or (0 < Display_Hz <= 75 and fps_in >= 48.0)
):
    clip.set_output()
else:
    _is_portrait = clip.height > clip.width
    if _is_portrait:
        clip = core.std.Transpose(clip)

    ret = k7f.FPS_CTRL(clip, fps_in=fps_in, fps_max=65.0, fps_ret=True)
    clip = k7f.FMT_CTRL(clip, h_max=H_Pre, fmt_pix=1 if Lk_Fmt else 0)

    # TensorRT 模式统一规整到 1920x1080 复用静态 .engine 缓存；DirectML / Vulkan 采用混合全分辨率原画偶数帧方案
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

    _dml_ai_h = 1080
    if Backend in {"dml", "vulkan"}:
        if fps_in > 35:
            if Gpu_Tier == "high":
                _dml_ai_h = 540
            elif Gpu_Tier == "mid":
                _dml_ai_h = 480
            else:
                _dml_ai_h = 432
            Sc_Mode = 0
        else:
            _dml_ai_h = 720 if Gpu_Tier in {"high", "mid"} else 540

    _use_dml_hybrid = (
        Backend in {"dml", "vulkan"}
        and Fps_Num == 2
        and Fps_Den == 1
        and clip.height > _dml_ai_h
    )

    def run_rife(src_clip):
        if Backend == "trt":
            from k7sfunc._external import vsmlrt
            if fps_in > 35:
                w_in, h_in = src_clip.width, src_clip.height
                colorlv = getattr(src_clip.get_frame(0).props, "_ColorRange", 0)
                fmt_in = src_clip.format.id

                tile_size = 64
                w_tmp = math.ceil(w_in / tile_size) * tile_size - w_in
                h_tmp = math.ceil(h_in / tile_size) * tile_size - h_in

                cut0 = SCENE_DETECT(input=src_clip, sc_mode=Sc_Mode)
                cut1 = core.resize.Bilinear(clip=cut0, format=vs.RGBH, matrix_in_s="709")
                if w_tmp + h_tmp > 0:
                    cut1 = core.std.AddBorders(clip=cut1, right=w_tmp, bottom=h_tmp)

                fin = vsmlrt.RIFE(
                    clip=cut1,
                    multi=fractions.Fraction(Fps_Num, Fps_Den),
                    scale=0.5,
                    model=Model,
                    ensemble=False,
                    _implementation=1,
                    video_player=True,
                    backend=vsmlrt.BackendV2.TRT(
                        num_streams=Gpu_T,
                        int8=False,
                        fp16=True,
                        output_format=1,
                        workspace=None if Ws_Size < 128 else Ws_Size,
                        use_cuda_graph=True,
                        use_cublas=False,
                        use_cudnn=False,
                        static_shape=True,
                        min_shapes=[0, 0],
                        opt_shapes=None,
                        max_shapes=None,
                        device_id=Gpu,
                        short_path=True,
                    ),
                )

                if w_tmp + h_tmp > 0:
                    fin = core.std.Crop(clip=fin, right=w_tmp, bottom=h_tmp)

                return core.resize.Bilinear(
                    clip=fin,
                    format=fmt_in,
                    matrix_s="709",
                    range=1 if colorlv == 0 else None,
                )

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

    if can_lock or _use_dml_hybrid:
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
            # 全局统一、无区域特化的严格静态检测（阈值 3 + 3x3 形态学开运算去噪）
            raw_static_y = core.akarin.Expr([py0, py, ny], "x y - abs 3 <= y z - abs 3 <= and 255 0 ?")
            static_y = raw_static_y.std.Minimum().std.Maximum()
            static_y_soft = static_y.std.BoxBlur(hradius=1, vradius=1, hpasses=1, vpasses=1)

        if _use_dml_hybrid:
            _ai_h = (_dml_ai_h // 2) * 2
            _ai_w = max(320, (int(round(clip.width * (_ai_h / clip.height))) // 8) * 8)
            rife_in = core.resize.Bilinear(clip, width=_ai_w, height=_ai_h)
            rife_out = run_rife(rife_in)
            even = rife_out.std.SelectEvery(cycle=2, offsets=0)
            odd_raw = rife_out.std.SelectEvery(cycle=2, offsets=1)
            interp = core.resize.Bilinear(odd_raw, width=clip.width, height=clip.height)
            interp = core.std.CopyFrameProps(interp, odd_raw)
        else:
            if can_lock and Pre_Clean_Crosshair and not _is_portrait:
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
                rife_in = core.std.StackVertical([top_part, mid_row, bot_part])
            else:
                rife_in = clip

            rife_out = run_rife(rife_in)
            even = rife_out.std.SelectEvery(cycle=2, offsets=0)
            interp = rife_out.std.SelectEvery(cycle=2, offsets=1)

        even_orig = core.std.CopyFrameProps(_fit_len(clip, even.num_frames), even)

        if can_lock:
            odd_len = interp.num_frames
            static_uv_soft = core.resize.Bilinear(static_y_soft, width=clip.width >> sub_w, height=clip.height >> sub_h)
            py_o = _fit_len(py, odd_len)
            pu_o = _fit_len(prev.std.ShufflePlanes(1, vs.GRAY), odd_len)
            pv_o = _fit_len(prev.std.ShufflePlanes(2, vs.GRAY), odd_len)
            sy_o = _fit_len(static_y_soft, odd_len)
            suv_o = _fit_len(static_uv_soft, odd_len)

            interp_y = interp.std.ShufflePlanes(0, vs.GRAY)
            if Recover_Odd_Sharpness:
                interp_y = interp_y.std.Convolution(matrix=[0, -1, 0, -1, 28, -1, 0, -1, 0], divisor=24)

            fixed_y = core.akarin.Expr([interp_y, py_o, sy_o], "z 255 / y * 1 z 255 / - x * +")
            fixed_u = core.akarin.Expr([interp.std.ShufflePlanes(1, vs.GRAY), pu_o, suv_o], "z 255 / y * 1 z 255 / - x * +")
            fixed_v = core.akarin.Expr([interp.std.ShufflePlanes(2, vs.GRAY), pv_o, suv_o], "z 255 / y * 1 z 255 / - x * +")
            fixed_odd = core.std.CopyFrameProps(
                core.std.ShufflePlanes([fixed_y, fixed_u, fixed_v], [0, 0, 0], vs.YUV),
                interp,
            )
            clip = core.std.Interleave([even_orig, fixed_odd])
        else:
            clip = core.std.Interleave([even_orig, interp])
    else:
        clip = run_rife(clip)

    if _pad_l or _pad_r or _pad_t or _pad_b:
        clip = core.std.Crop(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)

    if _is_portrait:
        clip = core.std.Transpose(clip)

    clip.set_output()
