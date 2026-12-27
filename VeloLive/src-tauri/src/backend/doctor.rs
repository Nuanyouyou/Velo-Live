//! 纯 Rust 多厂商环境体检中心：整合 DXGI 全显卡识别（NVIDIA / AMD / Intel）、显示器刷新率、
//! MPV 核心、VapourSynth 多后端插件矩阵（TensorRT / DirectML / Vulkan / MVTools / SVPflow）与着色器。

use std::path::PathBuf;

use super::hardware::{
    backend_display_label, compute_engine_matrix, detect_display_refresh_hz, enumerate_gpus,
    pick_primary_gpu, probe_runtime_capabilities, query_nvidia_smi, scan_local_mpv_candidates,
};
use super::models::{DoctorCheckItem, DoctorReport};

fn vendor_label(vendor: &str) -> &'static str {
    match vendor {
        "nvidia" => "NVIDIA",
        "amd" => "AMD",
        "intel" => "Intel",
        _ => "通用显卡",
    }
}

pub fn run_environment_doctor(mpv_path_str: &str, preferred_backend: &str) -> DoctorReport {
    let mpv_path = PathBuf::from(mpv_path_str);
    let mut checks: Vec<DoctorCheckItem> = Vec::new();

    // 1. 多厂商 DXGI 显卡与显示器检测
    let gpus = enumerate_gpus();
    let primary = pick_primary_gpu(&gpus);
    let display_hz = detect_display_refresh_hz();

    let driver_version = if gpus.iter().any(|g| g.vendor == "nvidia") {
        query_nvidia_smi().map(|(_, _, drv)| drv).unwrap_or_default()
    } else {
        String::new()
    };

    let (gpu_name, gpu_vendor, gpu_tier, gpu_vram_mb, gpu_index) = match &primary {
        Some(g) => (
            g.name.clone(),
            g.vendor.clone(),
            g.tier.clone(),
            g.vram_mb,
            g.index,
        ),
        None => (
            "未检测到独立或集成显卡".to_string(),
            "other".to_string(),
            "igpu".to_string(),
            0,
            0,
        ),
    };

    if let Some(ref g) = primary {
        let mut detail = format!("{} · {} MiB 显存", g.name, g.vram_mb);
        if !driver_version.is_empty() && g.vendor == "nvidia" {
            detail.push_str(&format!(" · 驱动 {driver_version}"));
        }
        detail.push_str(&format!(" · 屏幕 {display_hz}Hz"));
        let mut hint = match g.vendor.as_str() {
            "nvidia" if g.supports_rtx_vsr && g.tier == "high" => {
                "支持 NVIDIA TensorRT FP16 满血 1080p 120fps 补帧与 RTX VSR 超分。".to_string()
            }
            "nvidia" if g.supports_rtx_vsr => {
                "支持 NVIDIA TensorRT 加速（推荐使用 DRBA 轻量模式保证 120fps 稳帧不掉帧）与 RTX VSR 超分。".to_string()
            }
            "nvidia" if g.tier == "entry" => {
                "该显卡不含 Tensor Core，默认推荐 MVTools 原画 1080p 高精光流补帧（不卡顿且零画质损失）；亦支持 DirectML 混合高画质 DRBA 轻量模式。".to_string()
            }
            "nvidia" => {
                "支持 DirectML 混合全分辨率 DRBA 轻量补帧与 MVTools 原画光流补帧。".to_string()
            }
            "amd" if g.tier == "entry" || g.tier == "igpu" => {
                "默认推荐 MVTools 原画 1080p 高精光流补帧（极低占用不掉帧）；亦支持 DirectML 混合高画质 DRBA 轻量补帧。".to_string()
            }
            "amd" => {
                "已为 AMD 独显启用 DirectML 混合全分辨率 DRBA 轻量补帧（偶数帧 100% 原画，兼顾锐度与 120fps 稳帧）。".to_string()
            }
            "intel" if g.is_discrete && g.tier != "entry" => {
                "已为 Intel Arc 独显启用 DirectML 混合全分辨率 DRBA 轻量补帧。".to_string()
            }
            "intel" => {
                "检测到集成核显或入门卡，默认推荐 MVTools 原画 1080p 高精光流补帧；亦支持 DirectML 混合高画质 DRBA 轻量模式。".to_string()
            }
            _ => "支持通用原画播放与 MVTools 流畅补帧。".to_string(),
        };
        if display_hz <= 75 {
            hint.push_str(&format!(
                " 当前显示器为 {display_hz}Hz：观看 60fps 直播将自动原画直出省电不卡顿，30fps 直播自动补帧至 60fps。"
            ));
        }
        checks.push(DoctorCheckItem {
            id: "gpu".into(),
            name: format!("显卡与显示设备（{}）", vendor_label(&g.vendor)),
            status: "ok".into(),
            detail,
            hint,
        });
    } else {
        checks.push(DoctorCheckItem {
            id: "gpu".into(),
            name: "显卡与显示设备".into(),
            status: "warn".into(),
            detail: gpu_name.clone(),
            hint: "未识别到硬解显卡，建议使用原画直出或 MVTools 轻量补帧。".into(),
        });
    }

    // 2. MPV 核心与多后端 VapourSynth 能力探测
    let runtime = probe_runtime_capabilities(&mpv_path);
    let detected_mpv_candidates = scan_local_mpv_candidates(mpv_path_str);

    if runtime.mpv_found {
        checks.push(DoctorCheckItem {
            id: "mpv".into(),
            name: "MPV 播放核心".into(),
            status: "ok".into(),
            detail: if runtime.mpv_version.is_empty() {
                mpv_path.display().to_string()
            } else {
                runtime.mpv_version.clone()
            },
            hint: String::new(),
        });
    } else {
        checks.push(DoctorCheckItem {
            id: "mpv".into(),
            name: "MPV 播放核心".into(),
            status: "error".into(),
            detail: format!("未找到 {}", mpv_path.display()),
            hint: "点击「引擎安装向导」一键下载适配您显卡的 mpv_PlayKit，或手动关联本地 mpv.exe。".into(),
        });
    }

    // 3. VapourSynth 多后端插件矩阵
    if runtime.has_vapoursynth {
        let mut caps: Vec<&str> = Vec::new();
        if runtime.has_trt {
            caps.push("TensorRT");
        }
        if runtime.has_dml {
            caps.push("DirectML");
        }
        if runtime.has_vulkan_rife {
            caps.push("Vulkan");
        }
        if runtime.has_svp {
            caps.push("SVPflow");
        }
        if runtime.has_mvtools {
            caps.push("MVTools");
        }
        let mut models: Vec<&str> = Vec::new();
        if runtime.has_drba_models {
            models.push("DRBA");
        }
        if runtime.has_rife_models {
            models.push("RIFE");
        }
        let detail = format!(
            "已就绪 · 后端: {} · 模型: {}",
            if caps.is_empty() {
                "基础".to_string()
            } else {
                caps.join(" / ")
            },
            if models.is_empty() {
                "无 AI 模型".to_string()
            } else {
                models.join(" + ")
            }
        );
        let hint = if gpu_vendor == "nvidia" && !runtime.has_trt && runtime.has_dml {
            "当前已可通过 DirectML 直接补帧；如需极致性能与最低占用，可在引擎向导中升级 NVIDIA TensorRT 扩展包。".to_string()
        } else {
            String::new()
        };
        checks.push(DoctorCheckItem {
            id: "vapoursynth".into(),
            name: "VapourSynth 多后端补帧环境".into(),
            status: "ok".into(),
            detail,
            hint,
        });
    } else {
        checks.push(DoctorCheckItem {
            id: "vapoursynth".into(),
            name: "VapourSynth 多后端补帧环境".into(),
            status: "warn".into(),
            detail: "未检测到 VapourSynth / k7sfunc 补帧运行库".into(),
            hint: "当前仅支持原画直出或 RTX VSR；点击「引擎安装向导」即可一键部署适配您显卡的补帧核心。".into(),
        });
    }

    // 4. 加速引擎就绪状态（NVIDIA 显示 TensorRT 缓存；A/I 卡显示 DirectML 即开即用状态）
    let (active_backend, recommended_engine, recommended_pack, available_engines) =
        compute_engine_matrix(primary.as_ref(), &runtime, preferred_backend, display_hz);

    if active_backend == "trt" {
        if runtime.trt_cache_count > 0 {
            checks.push(DoctorCheckItem {
                id: "accel_cache".into(),
                name: "TensorRT 显卡加速缓存".into(),
                status: "ok".into(),
                detail: format!(
                    "已发现 {} 个已编译缓存文件，DRBA/RIFE 启动秒开",
                    runtime.trt_cache_count
                ),
                hint: String::new(),
            });
        } else {
            checks.push(DoctorCheckItem {
                id: "accel_cache".into(),
                name: "TensorRT 显卡加速缓存".into(),
                status: "warn".into(),
                detail: "尚未生成本地 TensorRT 缓存".into(),
                hint: "首次开启 DRBA 或 RIFE 时会自动编译显卡专属缓存（约 30~90 秒），之后即可秒开。".into(),
            });
        }
    } else if active_backend == "dml" {
        checks.push(DoctorCheckItem {
            id: "accel_cache".into(),
            name: "DirectML GPU 推理加速".into(),
            status: "ok".into(),
            detail: "DirectML 无需预编译缓存，DRBA / RIFE 开播即享 GPU 实时补帧".into(),
            hint: String::new(),
        });
    } else if active_backend == "mvt" {
        checks.push(DoctorCheckItem {
            id: "accel_cache".into(),
            name: "MVTools 通用光流引擎".into(),
            status: "ok".into(),
            detail: "已就绪，无需高端显卡即可提供 60→120fps / 30→60fps 流畅补帧".into(),
            hint: String::new(),
        });
    }

    // 5. 画质着色器检测
    if runtime.has_qcom_shader {
        checks.push(DoctorCheckItem {
            id: "shaders".into(),
            name: "画质增强着色器 (QCOM + RCAS)".into(),
            status: "ok".into(),
            detail: "已检测到 QCOM_SGEDS_ms_RT.glsl，并已内置流帧 Velo FidelityFX RCAS".into(),
            hint: String::new(),
        });
    } else {
        checks.push(DoctorCheckItem {
            id: "shaders".into(),
            name: "画质增强着色器 (FidelityFX RCAS)".into(),
            status: "ok".into(),
            detail: "已启用流帧 Velo 内置 FidelityFX RCAS 电竞锐化（全显卡通用）".into(),
            hint: String::new(),
        });
    }

    let active_backend_label = backend_display_label(&active_backend).to_string();

    DoctorReport {
        gpu_name,
        gpu_vendor,
        gpu_tier,
        gpu_vram_mb,
        gpu_index,
        driver_version,
        display_hz,
        gpus,
        mpv_path: mpv_path.display().to_string(),
        mpv_found: runtime.mpv_found,
        runtime,
        active_backend,
        active_backend_label,
        recommended_engine,
        recommended_pack,
        available_engines,
        detected_mpv_candidates,
        checks,
    }
}
