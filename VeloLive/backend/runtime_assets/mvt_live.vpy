### 流帧 Velo 通用光流补帧脚本（MVTools CPU / SVPflow OpenCL）
### 专为轻薄本核显（Intel UHD / Iris / AMD Vega）与老旧独显打造，零 AI 显存门槛，全平台 2x 流畅倍帧。

import os
import vapoursynth as vs
from vapoursynth import core
import k7sfunc as k7f


def _env_bool(name: str, default: bool) -> bool:
    raw = os.environ.get(name)
    if raw is None:
        return default
    return raw.strip().lower() in {"1", "true", "yes", "on"}


def _env_str(name: str, default: str) -> str:
    raw = os.environ.get(name)
    if raw is None or not raw.strip():
        return default
    return raw.strip().lower()


core.num_threads = k7f.vs_t_dft
clip = video_in

Mode = _env_str("VELO_ENGINE", "mvt")
Enable_Hud_Lock = _env_bool("LIVEFLOW_HUD_LOCK", True)
Recover_Odd_Sharpness = _env_bool("LIVEFLOW_ODD_SHARP", True)

fps_in = container_fps if (isinstance(container_fps, (int, float)) and container_fps > 0) else 60.0

if fps_in <= 15.0 or min(clip.width, clip.height) < 240:
    clip.set_output()
else:
    _is_portrait = clip.height > clip.width
    if _is_portrait:
        clip = core.std.Transpose(clip)

    ret = k7f.FPS_CTRL(clip, fps_in=fps_in, fps_max=65.0, fps_ret=True)
    clip = k7f.FMT_CTRL(clip, h_max=1080, fmt_pix=0)

    def run_interp(src_clip):
        if Mode == "svp" and hasattr(core, "svp1") and hasattr(core, "svp2"):
            return k7f.SVP_LQ(src_clip, fps_in=fps_in, fps_num=2, cpu=0, gpu=0)
        if hasattr(core, "mv"):
            return k7f.MVT_LQ(src_clip, fps_in=fps_in, fps_out=fps_in * 2.0, recal=True, block=True)
        raise vs.Error("未检测到 mvtools 或 svpflow 插件，请在流帧 Velo 设置中切换其他模式")

    can_lock = (
        Enable_Hud_Lock
        and hasattr(core, "akarin")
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
        static_y = core.akarin.Expr([py0, py, ny], "x y - abs 10 <= y z - abs 10 <= and 255 0 ?")

        out_clip = run_interp(clip)
        even = out_clip.std.SelectEvery(cycle=2, offsets=0)
        even_orig = core.std.CopyFrameProps(clip, even)
        interp = out_clip.std.SelectEvery(cycle=2, offsets=1)
        static_uv = core.resize.Bilinear(static_y, width=clip.width >> sub_w, height=clip.height >> sub_h)

        pu = prev.std.ShufflePlanes(1, vs.GRAY)
        nu = nxt.std.ShufflePlanes(1, vs.GRAY)
        pv = prev.std.ShufflePlanes(2, vs.GRAY)
        nv = nxt.std.ShufflePlanes(2, vs.GRAY)

        interp_y = interp.std.ShufflePlanes(0, vs.GRAY)
        if Recover_Odd_Sharpness:
            interp_y = interp_y.std.Convolution(matrix=[0, -1, 0, -1, 24, -1, 0, -1, 0], divisor=20)

        fixed_y = core.akarin.Expr([interp_y, py, ny, static_y], "a 128 > y z + 0.5 * x ?")
        fixed_u = core.akarin.Expr([interp.std.ShufflePlanes(1, vs.GRAY), pu, nu, static_uv], "a 64 > y z + 0.5 * x ?")
        fixed_v = core.akarin.Expr([interp.std.ShufflePlanes(2, vs.GRAY), pv, nv, static_uv], "a 64 > y z + 0.5 * x ?")
        fixed_odd = core.std.CopyFrameProps(
            core.std.ShufflePlanes([fixed_y, fixed_u, fixed_v], [0, 0, 0], vs.YUV),
            interp,
        )
        clip = core.std.Interleave([even_orig, fixed_odd])
    else:
        clip = run_interp(clip)

    if _is_portrait:
        clip = core.std.Transpose(clip)

    clip.set_output()
