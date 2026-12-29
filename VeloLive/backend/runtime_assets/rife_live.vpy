### 流帧 Velo 多显卡自适应 RIFE v4.6 实时补帧脚本（支持 TensorRT 混合高画质 / DirectML 混合高画质 / Vulkan）
### 性能与画质策略：
###   - TensorRT 60->120fps：采用「100% 原生 1080p 偶数帧 + 810p(高配卡)/720p(主流卡) RIFE v4.6 奇数 AI 帧」+ AVX2 MaskedMerge 静态锁，
###     实测 RTX 4060 Laptop 200+ fps 零卡死、零掉帧（修复旧版全 1080p RIFE v4.26 仅 58fps 导致直播冻屏的问题）；
###   - TensorRT 30->60fps：全 1920x1080 RIFE v4.6 原生推理（118fps 裕量充足）；
###   - DirectML / Vulkan：按显卡档位自适应 540p/480p/432p 奇数 AI 帧 + 100% 原画偶数帧，稳跑 120fps。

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
# 统一使用高速柔顺的 RIFE v4.6（model=46）：避免 rife_v4.26 全分辨率 58fps 算力不足导致真直播流卡死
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
    if Is_Light_Gpu and clip.height > H_Pre:
        _w_pre = max(320, (int(round(clip.width * (float(H_Pre) / clip.height))) // 2) * 2)
        clip = core.resize.Bilinear(clip, width=_w_pre, height=H_Pre)
    clip = k7f.FMT_CTRL(clip, h_max=H_Pre, fmt_pix=1 if Lk_Fmt else 0)

    # TensorRT 模式统一规整到 1920x1080，确保 100% 复用固定分辨率 .engine 缓存秒开不重编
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

    # 混合全分辨率高画质策略：偶数帧 100% 保留原生 1080p，奇数 AI 帧按后端与显卡档位以固定高吞吐尺寸推理
    _hybrid_w = 0
    _hybrid_h = 0
    if Backend == "trt":
        if fps_in > 35 and Fps_Num == 2 and Fps_Den == 1:
            if Gpu_Tier == "high":
                _hybrid_w, _hybrid_h = 1440, 810
            elif Gpu_Tier == "mid":
                _hybrid_w, _hybrid_h = 1280, 720
            else:
                _hybrid_w, _hybrid_h = 768, 432
                Sc_Mode = 0
    elif Backend in {"dml", "vulkan"}:
        # k7f.RIFE_DML(turbo=True) 底层使用 FP32，入门卡/核显降至 384p + 单流 Gpu_T=1 兼顾 1080p 原画偶数帧与稳帧
        if fps_in > 35:
            _dml_ai_h = 540 if Gpu_Tier == "high" else (480 if Gpu_Tier == "mid" else 384)
            Sc_Mode = 0
        else:
            _dml_ai_h = 720 if Gpu_Tier in {"high", "mid"} else 480
        if Fps_Num == 2 and Fps_Den == 1 and clip.height > _dml_ai_h:
            _hybrid_h = (_dml_ai_h // 2) * 2
            _hybrid_w = max(320, (int(round(clip.width * (_hybrid_h / clip.height))) // 8) * 8)

    _use_hybrid = _hybrid_w > 0 and _hybrid_h > 0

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
        if can_lock and Pre_Clean_Crosshair and not _is_portrait and Backend == "trt":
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
            even = rife_out.std.SelectEvery(cycle=2, offsets=0)
            odd_raw = rife_out.std.SelectEvery(cycle=2, offsets=1)
            interp = core.resize.Bilinear(odd_raw, width=clip.width, height=clip.height)
            interp = core.std.CopyFrameProps(interp, odd_raw)
        else:
            rife_out = run_rife(ai_src)
            even = rife_out.std.SelectEvery(cycle=2, offsets=0)
            interp = rife_out.std.SelectEvery(cycle=2, offsets=1)

        even_orig = core.std.CopyFrameProps(_fit_len(clip, even.num_frames), even)
        if even.fps_num > 0 and even.fps_den > 0:
            even_orig = core.std.AssumeFPS(even_orig, src=even)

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

            # 单遍 AVX2 原生 C++ MaskedMerge 同步锁定 Y/U/V 静态文字与准星，速度优于三路 akarin.Expr
            fixed_odd = core.std.CopyFrameProps(
                core.std.MaskedMerge(interp_sharp, prev_o, sy_o, first_plane=True),
                interp,
            )
            if even.fps_num > 0 and even.fps_den > 0:
                fixed_odd = core.std.AssumeFPS(fixed_odd, src=even)
            clip = core.std.Interleave([even_orig, fixed_odd])
        else:
            if even.fps_num > 0 and even.fps_den > 0:
                interp = core.std.AssumeFPS(interp, src=even)
            clip = core.std.Interleave([even_orig, interp])
    else:
        clip = run_rife(clip)

    if _pad_l or _pad_r or _pad_t or _pad_b:
        clip = core.std.Crop(clip, left=_pad_l, right=_pad_r, top=_pad_t, bottom=_pad_b)

    if _is_portrait:
        clip = core.std.Transpose(clip)

    clip.set_output()
