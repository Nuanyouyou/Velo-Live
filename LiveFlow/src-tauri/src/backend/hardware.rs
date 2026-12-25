//! 多厂商显卡（NVIDIA / AMD / Intel）DXGI 原生探测 + 显示器刷新率 + MPV/VapourSynth 能力矩阵 + 磁盘空间检测。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::models::{EngineAvailability, GpuAdapterInfo, RuntimeCapabilities};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_INTEL: u32 = 0x8086;
const VENDOR_MICROSOFT: u32 = 0x1414;

pub fn run_silent(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

pub fn vendor_from_id(vendor_id: u32, name: &str) -> &'static str {
    match vendor_id {
        VENDOR_NVIDIA => "nvidia",
        VENDOR_AMD => "amd",
        VENDOR_INTEL => "intel",
        _ => {
            let low = name.to_lowercase();
            if low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx") {
                "nvidia"
            } else if low.contains("amd") || low.contains("radeon") {
                "amd"
            } else if low.contains("intel") || low.contains("arc") || low.contains("iris") || low.contains("uhd") {
                "intel"
            } else {
                "other"
            }
        }
    }
}

pub fn classify_gpu(
    index: u32,
    name: String,
    vendor_id: u32,
    device_id: u32,
    vram_mb: i64,
    shared_mem_mb: i64,
) -> GpuAdapterInfo {
    let vendor = vendor_from_id(vendor_id, &name).to_string();
    let low = name.to_lowercase();

    let is_igpu_name = low.contains("uhd graphics")
        || low.contains("hd graphics")
        || low.contains("iris")
        || low.contains("radeon(tm) graphics")
        || low.contains("radeon graphics")
        || low.contains("vega") && vram_mb < 3072
        || low.contains("780m")
        || low.contains("680m")
        || low.contains("890m")
        || (vendor == "intel" && !low.contains("arc") && vram_mb < 2048)
        || (vendor == "intel" && low.contains("arc") && vram_mb < 2048);

    let is_discrete = match vendor.as_str() {
        "nvidia" => !is_igpu_name,
        "amd" => !is_igpu_name && (vram_mb >= 2048 || low.contains("rx ") || low.contains("pro ")),
        "intel" => !is_igpu_name && low.contains("arc") && vram_mb >= 3500,
        _ => vram_mb >= 2048 && !is_igpu_name,
    };

    let supports_rtx_vsr = vendor == "nvidia"
        && (low.contains("rtx")
            || low.contains("ada")
            || low.contains("blackwell")
            || low.contains("quadro rtx"));

    let supports_cuda_trt = vendor == "nvidia" && vram_mb >= 3500;
    let supports_directml = matches!(vendor.as_str(), "nvidia" | "amd" | "intel")
        && (vram_mb >= 512 || shared_mem_mb >= 2048);

    let tier = match vendor.as_str() {
        "nvidia" => {
            if (supports_rtx_vsr && vram_mb >= 5500) || vram_mb >= 7500 {
                "high"
            } else if vram_mb >= 3500 {
                "mid"
            } else {
                "entry"
            }
        }
        "amd" => {
            let is_rdna2_plus = low.contains("rx 6")
                || low.contains("rx 7")
                || low.contains("rx 8")
                || low.contains("rx 9");
            if is_discrete && (vram_mb >= 5500 || is_rdna2_plus) {
                "high"
            } else if is_discrete && vram_mb >= 3500 {
                "mid"
            } else if is_igpu_name {
                "igpu"
            } else {
                "entry"
            }
        }
        "intel" => {
            if is_discrete && vram_mb >= 5500 {
                "high"
            } else if is_discrete && vram_mb >= 3500 {
                "mid"
            } else {
                "igpu"
            }
        }
        _ => {
            if vram_mb >= 5500 {
                "mid"
            } else {
                "igpu"
            }
        }
    }
    .to_string();

    GpuAdapterInfo {
        index,
        name,
        vendor,
        vendor_id,
        device_id,
        vram_mb,
        shared_mem_mb,
        is_discrete,
        tier,
        supports_cuda_trt,
        supports_rtx_vsr,
        supports_directml,
    }
}

fn is_virtual_display_adapter(name: &str, vendor_id: u32, vram_mb: i64) -> bool {
    if vendor_id == VENDOR_MICROSOFT || vendor_id == 0 {
        return true;
    }
    let low = name.to_lowercase();
    let virtual_keywords = [
        "virtual",
        "basic render",
        "todesk",
        "gameviewer",
        "sudomaker",
        "parsec",
        "spacedesk",
        "indirect display",
        "usb mobile",
        "oray",
        "sunshine",
        "citrix",
        "remote display",
        "mirror driver",
        "iddcx",
        "meta virtual",
        "deskreen",
    ];
    if virtual_keywords.iter().any(|kw| low.contains(kw)) {
        return true;
    }
    // 未知厂商且无独立显存的通常是虚拟显示器驱动
    !matches!(vendor_id, VENDOR_NVIDIA | VENDOR_AMD | VENDOR_INTEL) && vram_mb == 0
}

/// 通过 Windows DXGI 枚举本机全部真实硬件显卡（NVIDIA / AMD / Intel），自动过滤软件渲染器与虚拟显示器驱动。
pub fn enumerate_gpus() -> Vec<GpuAdapterInfo> {
    #[cfg(windows)]
    {
        use std::collections::HashSet;
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
        };

        let mut list = Vec::new();
        let mut seen_luids: HashSet<(u32, i32)> = HashSet::new();
        // Windows 虚拟显示器驱动（ToDesk/GameViewer/IDD）会为同一物理 GPU 生成多个不同 LUID 的克隆节点，
        // 按 (VendorId, DeviceId, SubSysId, vram_mb, name) 去重，保留首个真实物理适配器索引。
        let mut seen_hw_sig: HashSet<(u32, u32, u32, i64, String)> = HashSet::new();
        let mut hw_idx: u32 = 0;
        unsafe {
            if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
                let mut idx: u32 = 0;
                while let Ok(adapter) = factory.EnumAdapters1(idx) {
                    if let Ok(desc) = adapter.GetDesc1() {
                        let is_sw = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0
                            || desc.VendorId == VENDOR_MICROSOFT;
                        if !is_sw {
                            let luid = (desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart);
                            let end = desc
                                .Description
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(desc.Description.len());
                            let name = String::from_utf16_lossy(&desc.Description[..end])
                                .trim()
                                .to_string();
                            let vram_mb = (desc.DedicatedVideoMemory as u64 / (1024 * 1024)) as i64;
                            let shared_mb = (desc.SharedSystemMemory as u64 / (1024 * 1024)) as i64;
                            let hw_sig = (
                                desc.VendorId,
                                desc.DeviceId,
                                desc.SubSysId,
                                vram_mb,
                                name.to_lowercase(),
                            );
                            if !name.is_empty()
                                && !is_virtual_display_adapter(&name, desc.VendorId, vram_mb)
                                && seen_luids.insert(luid)
                                && seen_hw_sig.insert(hw_sig)
                            {
                                list.push(classify_gpu(
                                    hw_idx,
                                    name,
                                    desc.VendorId,
                                    desc.DeviceId,
                                    vram_mb,
                                    shared_mb,
                                ));
                                hw_idx += 1;
                            }
                        }
                    }
                    idx += 1;
                    if idx > 24 {
                        break;
                    }
                }
            }
        }
        if !list.is_empty() {
            return list;
        }
    }

    // 兜底：若 DXGI 未枚举到，回退尝试 nvidia-smi
    if let Some((name, vram, _)) = query_nvidia_smi() {
        return vec![classify_gpu(0, name, VENDOR_NVIDIA, 0, vram, 0)];
    }
    Vec::new()
}

pub fn query_nvidia_smi() -> Option<(String, i64, String)> {
    let out = run_silent(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total,driver_version",
            "--format=csv,noheader,nounits",
        ],
    )?;
    let first_line = out.lines().next()?;
    let parts: Vec<&str> = first_line.split(',').map(|s| s.trim()).collect();
    if parts.len() >= 3 {
        let vram = parts[1].parse::<f64>().unwrap_or(0.0) as i64;
        Some((parts[0].to_string(), vram, parts[2].to_string()))
    } else {
        None
    }
}

/// 综合优先选择独立高性能显卡（双显卡笔记本自动跳过核显，定位 RTX / RX / Arc 独显）。
pub fn pick_primary_gpu(gpus: &[GpuAdapterInfo]) -> Option<GpuAdapterInfo> {
    if gpus.is_empty() {
        return None;
    }
    let score = |g: &GpuAdapterInfo| -> i64 {
        let mut s: i64 = 0;
        if g.is_discrete {
            s += 100_000;
        }
        if g.supports_cuda_trt {
            s += 25_000;
        }
        if g.supports_rtx_vsr {
            s += 15_000;
        }
        s += match g.tier.as_str() {
            "high" => 30_000,
            "mid" => 15_000,
            "entry" => 5_000,
            _ => 0,
        };
        s += g.vram_mb.min(65536);
        s
    };
    gpus.iter()
        .max_by_key(|g| (score(g), std::cmp::Reverse(g.index)))
        .cloned()
}

/// 通过 Win32 GDI 获取主显示器当前刷新率（Hz）。
pub fn detect_display_refresh_hz() -> u32 {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Gdi::{
            EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
        };
        unsafe {
            let mut dm = DEVMODEW::default();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
                && dm.dmDisplayFrequency >= 24
                && dm.dmDisplayFrequency <= 1000
            {
                return dm.dmDisplayFrequency;
            }
        }
    }
    60
}

/// 查询目标路径所在盘符的可用剩余空间（MB）。
pub fn get_free_disk_space_mb(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        // 提取盘符根路径（例如 D:\），即使目标目录尚未创建也能准确读取剩余空间
        let probe: PathBuf = path
            .components()
            .next()
            .map(|c| {
                let mut s = c.as_os_str().to_string_lossy().to_string();
                if !s.ends_with('\\') {
                    s.push('\\');
                }
                PathBuf::from(s)
            })
            .unwrap_or_else(|| PathBuf::from("C:\\"));

        let wide: Vec<u16> = probe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        unsafe {
            if GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free_avail),
                None,
                None,
            )
            .is_ok()
            {
                return Some(free_avail / (1024 * 1024));
            }
        }
    }
    let _ = path;
    None
}

/// 推荐一个尽量不占用 C 盘的默认引擎安装路径（优先 D/E/F 盘中剩余空间充足的盘符）。
pub fn suggest_default_install_dir() -> (String, u64) {
    let mut best: Option<(String, u64)> = None;
    for drive in ["D:\\", "E:\\", "F:\\", "G:\\"] {
        let root = Path::new(drive);
        if root.exists() {
            if let Some(free_mb) = get_free_disk_space_mb(root) {
                if free_mb >= 4096 {
                    let candidate = format!("{drive}VeloEngine\\mpv_PlayKit");
                    if best.as_ref().map(|b| free_mb > b.1).unwrap_or(true) {
                        best = Some((candidate, free_mb));
                    }
                    // 优先 D 盘（空间 >= 6GB 时直接选 D 盘，符合大多数 Windows 用户习惯）
                    if drive == "D:\\" && free_mb >= 6144 {
                        return (format!("{drive}VeloEngine\\mpv_PlayKit"), free_mb);
                    }
                }
            }
        }
    }
    if let Some(hit) = best {
        return hit;
    }
    let fallback = std::env::var("LOCALAPPDATA")
        .map(|d| format!("{d}\\Velo\\mpv_PlayKit"))
        .unwrap_or_else(|_| "C:\\VeloEngine\\mpv_PlayKit".to_string());
    let free = get_free_disk_space_mb(Path::new(&fallback)).unwrap_or(0);
    (fallback, free)
}

/// 自动扫描本机常见位置已存在的 mpv.exe（供首次向导一键关联）。
pub fn scan_local_mpv_candidates(configured_path: &str) -> Vec<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !configured_path.trim().is_empty() {
        candidates.push(PathBuf::from(configured_path.trim()));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("mpv_PlayKit").join("mpv.exe"));
            candidates.push(dir.join("mpv-lazy").join("mpv.exe"));
            candidates.push(dir.join("mpv").join("mpv.exe"));
        }
    }
    for drive in ["D:", "E:", "F:", "C:"] {
        candidates.push(PathBuf::from(format!("{drive}\\mpv_PlayKit\\mpv.exe")));
        candidates.push(PathBuf::from(format!("{drive}\\VeloEngine\\mpv_PlayKit\\mpv.exe")));
        candidates.push(PathBuf::from(format!("{drive}\\VeloEngine\\mpv_PlayKit\\mpv-lazy\\mpv.exe")));
        candidates.push(PathBuf::from(format!("{drive}\\mpv-lazy\\mpv.exe")));
        candidates.push(PathBuf::from(format!("{drive}\\Software\\mpv_PlayKit\\mpv.exe")));
        candidates.push(PathBuf::from(format!("{drive}\\Software\\mpv-lazy\\mpv.exe")));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join("Velo").join("mpv_PlayKit").join("mpv.exe"));
    }

    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in candidates {
        if p.is_file() {
            let norm = p.to_string_lossy().to_string();
            let key = norm.to_lowercase();
            if seen.insert(key) {
                found.push(norm);
            }
        }
    }
    found
}

pub fn find_files_bounded(
    root: &Path,
    max_depth: usize,
    max_hits: usize,
    predicate: &dyn Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut hits = Vec::new();
    if !root.exists() {
        return hits;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if hits.len() >= max_hits {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if predicate(&path) {
                hits.push(path.clone());
                if hits.len() >= max_hits {
                    break;
                }
            }
            if depth < max_depth && path.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    hits
}

pub fn detect_mpv_version(mpv_path: &Path) -> String {
    let Some(s) = mpv_path.to_str() else {
        return String::new();
    };
    run_silent(s, &["--version"])
        .and_then(|out| out.lines().next().map(|l| l.trim().to_string()))
        .unwrap_or_default()
}

/// 深度扫描 mpv_PlayKit 目录内的 VapourSynth 与多后端补帧能力。
pub fn probe_runtime_capabilities(mpv_path: &Path) -> RuntimeCapabilities {
    let mpv_found = mpv_path.is_file();
    if !mpv_found {
        return RuntimeCapabilities::default();
    }
    let mpv_dir = mpv_path.parent().unwrap_or_else(|| Path::new(""));
    let mpv_version = detect_mpv_version(mpv_path);

    let vs_dll = find_files_bounded(mpv_dir, 4, 1, &|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("vapoursynth.dll"))
            .unwrap_or(false)
    });
    let k7_pkg = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("k7sfunc.py")
            || (name.eq_ignore_ascii_case("k7sfunc") && p.is_dir())
    });
    let has_vapoursynth = !vs_dll.is_empty() && !k7_pkg.is_empty();

    let trt_dll = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("vstrt.dll")
    });
    let trt_runtime = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("trtexec.exe") || name.to_lowercase().starts_with("nvinfer_")
    });
    let has_trt = has_vapoursynth && !trt_dll.is_empty() && !trt_runtime.is_empty();

    let ort_dll = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("vsort.dll")
    });
    let dml_dll = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("DirectML.dll")
    });
    let has_dml = has_vapoursynth && !ort_dll.is_empty() && !dml_dll.is_empty();

    let vulkan_rife = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("RIFE.dll") || name.eq_ignore_ascii_case("librife.dll")
    });
    let has_vulkan_rife = has_vapoursynth && !vulkan_rife.is_empty();

    let svp1 = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("svpflow1_vs64.dll")
    });
    let svp2 = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("svpflow2_vs64.dll")
    });
    let has_svp = has_vapoursynth && !svp1.is_empty() && !svp2.is_empty();

    let mvt = find_files_bounded(mpv_dir, 4, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("mvtools.dll") || name.eq_ignore_ascii_case("libmvtools.dll")
    });
    let has_mvtools = has_vapoursynth && !mvt.is_empty();

    let drba_models = find_files_bounded(mpv_dir, 5, 1, &|p| {
        let low = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        low.starts_with("distildrba_v2_lite") && low.ends_with(".onnx")
    });
    let drba_fp16_models = find_files_bounded(mpv_dir, 5, 1, &|p| {
        let low = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        low.starts_with("distildrba_v2_lite") && low.ends_with("_fp16.onnx")
    });
    let rife_models = find_files_bounded(mpv_dir, 5, 1, &|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.eq_ignore_ascii_case("rife_v4.6.onnx")
    });

    let trt_caches = find_files_bounded(mpv_dir, 5, 32, &|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                e.eq_ignore_ascii_case("engine")
                    || e.eq_ignore_ascii_case("trt")
                    || e.eq_ignore_ascii_case("plan")
            })
            .unwrap_or(false)
            && p.metadata().map(|m| m.len() > 1024).unwrap_or(false)
    });

    let qcom = find_files_bounded(mpv_dir, 4, 1, &|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("QCOM_SGEDS_ms_RT.glsl"))
            .unwrap_or(false)
    });

    RuntimeCapabilities {
        mpv_found,
        mpv_version,
        has_vapoursynth,
        has_trt,
        has_dml,
        has_vulkan_rife,
        has_svp,
        has_mvtools,
        has_drba_models: !drba_models.is_empty(),
        has_drba_fp16_models: !drba_fp16_models.is_empty(),
        has_rife_models: !rife_models.is_empty(),
        trt_cache_count: trt_caches.len(),
        has_qcom_shader: !qcom.is_empty(),
    }
}

pub fn backend_display_label(backend: &str) -> &'static str {
    match backend {
        "trt" => "TensorRT GPU",
        "dml" => "DirectML GPU",
        "vulkan" => "Vulkan GPU",
        "svp" => "SVPflow 光流",
        "mvt" => "MVTools CPU",
        "vsr" => "NVIDIA RTX VSR",
        _ => "原画直出",
    }
}

/// 根据本机主显卡 + VapourSynth 插件实际安装情况 + 用户偏好，解析最终生效的补帧后端与显卡索引。
pub fn resolve_effective_backend(
    primary_gpu: Option<&GpuAdapterInfo>,
    runtime: &RuntimeCapabilities,
    engine: &str,
    preferred_backend: &str,
    preferred_device_id: i32,
) -> (String, u32) {
    let gpu_vendor = primary_gpu.map(|g| g.vendor.as_str()).unwrap_or("other");
    let supports_trt = primary_gpu.map(|g| g.supports_cuda_trt).unwrap_or(false);
    let supports_dml = primary_gpu.map(|g| g.supports_directml).unwrap_or(false);
    let dxgi_index = primary_gpu.map(|g| g.index).unwrap_or(0);

    let pick_dev = |backend: &str| -> u32 {
        if preferred_device_id >= 0 {
            return (preferred_device_id as u32).min(2);
        }
        // CUDA/TensorRT 仅枚举 NVIDIA 设备（单 N 卡永远 0）；
        // DirectML / Vulkan 按过滤后的真实硬件显卡索引（限 0..=2 符合 k7sfunc 校验）
        if backend == "trt" {
            0
        } else {
            dxgi_index.min(2)
        }
    };

    match engine {
        "vsr" => return ("vsr".to_string(), 0),
        "none" => return ("none".to_string(), 0),
        "mvt" => return ("mvt".to_string(), 0),
        "svp" => return ("svp".to_string(), 0),
        _ => {}
    }

    // DRBA / DRBA Lite / RIFE 支持多 GPU 后端自动路由
    let is_rife = engine == "rife";
    let can_trt = supports_trt && runtime.has_trt;
    let can_dml = supports_dml
        && runtime.has_dml
        && (is_rife || runtime.has_drba_fp16_models || runtime.has_drba_models);
    let can_vulkan = is_rife && runtime.has_vulkan_rife;

    let chosen = match preferred_backend {
        "trt" if can_trt => "trt",
        "dml" if can_dml => "dml",
        "vulkan" if can_vulkan => "vulkan",
        "mvt" if runtime.has_mvtools => "mvt",
        "svp" if runtime.has_svp => "svp",
        _ => {
            if gpu_vendor == "nvidia" && can_trt {
                "trt"
            } else if can_dml {
                "dml"
            } else if can_vulkan {
                "vulkan"
            } else if runtime.has_svp {
                "svp"
            } else if runtime.has_mvtools {
                "mvt"
            } else {
                "none"
            }
        }
    };

    (chosen.to_string(), pick_dev(chosen))
}

/// 生成各补帧模式在当前硬件与运行环境下的可用性矩阵与推荐标记。
pub fn compute_engine_matrix(
    primary_gpu: Option<&GpuAdapterInfo>,
    runtime: &RuntimeCapabilities,
    preferred_backend: &str,
) -> (String, String, String, Vec<EngineAvailability>) {
    let gpu_vendor = primary_gpu.map(|g| g.vendor.as_str()).unwrap_or("other");
    let gpu_tier = primary_gpu.map(|g| g.tier.as_str()).unwrap_or("igpu");
    let supports_trt = primary_gpu.map(|g| g.supports_cuda_trt).unwrap_or(false);
    let supports_vsr = primary_gpu.map(|g| g.supports_rtx_vsr).unwrap_or(false);
    let supports_dml = primary_gpu.map(|g| g.supports_directml).unwrap_or(false);

    let (drba_be, _) = resolve_effective_backend(primary_gpu, runtime, "drba", preferred_backend, -1);
    let (rife_be, _) = resolve_effective_backend(primary_gpu, runtime, "rife", preferred_backend, -1);

    let drba_ok = runtime.mpv_found
        && runtime.has_vapoursynth
        && matches!(drba_be.as_str(), "trt" | "dml")
        && (drba_be != "dml" || runtime.has_drba_fp16_models || runtime.has_drba_models)
        && runtime.has_drba_models;

    let rife_ok = runtime.mpv_found
        && runtime.has_vapoursynth
        && ((matches!(rife_be.as_str(), "trt" | "dml") && runtime.has_rife_models)
            || rife_be == "vulkan");

    let mvt_ok = runtime.mpv_found && runtime.has_mvtools;
    let svp_ok = runtime.mpv_found && runtime.has_svp;
    let vsr_ok = runtime.mpv_found && supports_vsr;

    // 推荐补帧方案：
    // - TensorRT 满血高阶 N 卡默认推荐全分辨率 DRBA 120；
    // - DirectML（AMD / Intel / 轻量 N 卡）默认推荐 DRBA 轻量（turbo=2，与 mpv_PlayKit 官方 DML 预设一致，保证 1080p60→120fps 稳帧），
    //   同时保留满血 DRBA 120 供高阶独显手动切换。
    let recommended_engine = if drba_ok && drba_be == "trt" && gpu_tier == "high" {
        "drba"
    } else if drba_ok && matches!(gpu_tier, "high" | "mid" | "entry") {
        "drba_lite"
    } else if rife_ok && matches!(gpu_tier, "high" | "mid") {
        "rife"
    } else if mvt_ok && gpu_tier == "igpu" {
        "mvt"
    } else if drba_ok {
        "drba_lite"
    } else if mvt_ok {
        "mvt"
    } else if vsr_ok {
        "vsr"
    } else {
        "none"
    }
    .to_string();

    // 推荐下载的引擎包（供安装向导高亮）
    let recommended_pack = if gpu_vendor == "nvidia" && supports_trt && gpu_tier == "high" {
        "vs_nv"
    } else if supports_dml || gpu_tier != "entry" {
        "standard_dml"
    } else {
        "no_vs"
    }
    .to_string();

    let (active_be, _) =
        resolve_effective_backend(primary_gpu, runtime, &recommended_engine, preferred_backend, -1);

    let missing_vs_reason = if !runtime.mpv_found {
        "请先通过引擎安装向导安装或关联 MPV 核心"
    } else if !runtime.has_vapoursynth {
        "当前 MPV 为无 VapourSynth 精简版，可在安装向导中升级补帧引擎"
    } else {
        "缺少对应的 AI 补帧插件或模型文件"
    };

    let list = vec![
        EngineAvailability {
            id: "drba".into(),
            available: drba_ok,
            recommended: recommended_engine == "drba",
            backend: if drba_ok { drba_be.clone() } else { "none".into() },
            backend_label: if drba_ok {
                backend_display_label(&drba_be).into()
            } else {
                "需补帧运行库".into()
            },
            reason: if drba_ok {
                String::new()
            } else {
                missing_vs_reason.into()
            },
        },
        EngineAvailability {
            id: "drba_lite".into(),
            available: drba_ok,
            recommended: recommended_engine == "drba_lite",
            backend: if drba_ok { drba_be.clone() } else { "none".into() },
            backend_label: if drba_ok {
                backend_display_label(&drba_be).into()
            } else {
                "需补帧运行库".into()
            },
            reason: if drba_ok {
                String::new()
            } else {
                missing_vs_reason.into()
            },
        },
        EngineAvailability {
            id: "rife".into(),
            available: rife_ok,
            recommended: recommended_engine == "rife",
            backend: if rife_ok { rife_be.clone() } else { "none".into() },
            backend_label: if rife_ok {
                backend_display_label(&rife_be).into()
            } else {
                "需补帧运行库".into()
            },
            reason: if rife_ok {
                String::new()
            } else {
                missing_vs_reason.into()
            },
        },
        EngineAvailability {
            id: "mvt".into(),
            available: mvt_ok,
            recommended: recommended_engine == "mvt",
            backend: if mvt_ok { "mvt".into() } else { "none".into() },
            backend_label: "CPU 通用光流".into(),
            reason: if mvt_ok {
                String::new()
            } else {
                "需包含 mvtools.dll 的标准版 mpv_PlayKit".into()
            },
        },
        EngineAvailability {
            id: "svp".into(),
            available: svp_ok,
            recommended: recommended_engine == "svp",
            backend: if svp_ok { "svp".into() } else { "none".into() },
            backend_label: "SVPflow OpenCL".into(),
            reason: if svp_ok {
                String::new()
            } else {
                "未检测到 svpflow 插件（可选高级组件）".into()
            },
        },
        EngineAvailability {
            id: "vsr".into(),
            available: vsr_ok,
            recommended: recommended_engine == "vsr",
            backend: if vsr_ok { "vsr".into() } else { "none".into() },
            backend_label: "RTX 硬件超分".into(),
            reason: if vsr_ok {
                String::new()
            } else if !supports_vsr {
                "仅支持 NVIDIA RTX 20/30/40/50 系列显卡".into()
            } else {
                "未找到 MPV 核心".into()
            },
        },
        EngineAvailability {
            id: "none".into(),
            available: runtime.mpv_found,
            recommended: recommended_engine == "none",
            backend: "none".into(),
            backend_label: "硬件直解".into(),
            reason: if runtime.mpv_found {
                String::new()
            } else {
                "请先安装或关联 MPV 核心".into()
            },
        },
    ];

    (active_be, recommended_engine, recommended_pack, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_nvidia_amd_intel_gpus_accurately() {
        let rtx = classify_gpu(
            0,
            "NVIDIA GeForce RTX 4060 Laptop GPU".into(),
            VENDOR_NVIDIA,
            0x28E0,
            7957,
            8000,
        );
        assert_eq!(rtx.vendor, "nvidia");
        assert_eq!(rtx.tier, "high");
        assert!(rtx.is_discrete);
        assert!(rtx.supports_cuda_trt);
        assert!(rtx.supports_rtx_vsr);

        let rx = classify_gpu(
            0,
            "AMD Radeon RX 7800 XT".into(),
            VENDOR_AMD,
            0x747E,
            16368,
            8000,
        );
        assert_eq!(rx.vendor, "amd");
        assert_eq!(rx.tier, "high");
        assert!(rx.is_discrete);
        assert!(!rx.supports_cuda_trt);
        assert!(!rx.supports_rtx_vsr);
        assert!(rx.supports_directml);

        let arc = classify_gpu(
            0,
            "Intel(R) Arc(TM) A770 Graphics".into(),
            VENDOR_INTEL,
            0x56A0,
            16256,
            8000,
        );
        assert_eq!(arc.vendor, "intel");
        assert_eq!(arc.tier, "high");
        assert!(arc.is_discrete);
        assert!(arc.supports_directml);

        let uhd = classify_gpu(
            1,
            "Intel(R) UHD Graphics".into(),
            VENDOR_INTEL,
            0x46A6,
            128,
            8000,
        );
        assert_eq!(uhd.vendor, "intel");
        assert_eq!(uhd.tier, "igpu");
        assert!(!uhd.is_discrete);

        // 双显卡场景自动选独显
        let picked = pick_primary_gpu(&[uhd.clone(), rx.clone()]).unwrap();
        assert_eq!(picked.vendor, "amd");

        // AMD + Standard DML 运行库自动路由到 DirectML，默认稳帧推荐 drba_lite（turbo=2），满血 drba 同样可用
        let rt_dml = RuntimeCapabilities {
            mpv_found: true,
            mpv_version: "mpv test".into(),
            has_vapoursynth: true,
            has_trt: false,
            has_dml: true,
            has_vulkan_rife: false,
            has_svp: false,
            has_mvtools: true,
            has_drba_models: true,
            has_drba_fp16_models: true,
            has_rife_models: true,
            trt_cache_count: 0,
            has_qcom_shader: true,
        };
        let (be, rec_eng, rec_pack, matrix) = compute_engine_matrix(Some(&rx), &rt_dml, "auto");
        assert_eq!(be, "dml");
        assert_eq!(rec_eng, "drba_lite");
        assert_eq!(rec_pack, "standard_dml");
        assert!(!matrix.iter().find(|e| e.id == "vsr").unwrap().available);
        assert!(matrix.iter().find(|e| e.id == "drba").unwrap().available);
        assert!(matrix.iter().find(|e| e.id == "drba_lite").unwrap().recommended);

        // RTX 4060 + TensorRT 运行库默认推荐满血 drba + vs_nv
        let mut rt_trt = rt_dml.clone();
        rt_trt.has_trt = true;
        let (be_nv, rec_nv, pack_nv, _) = compute_engine_matrix(Some(&rtx), &rt_trt, "auto");
        assert_eq!(be_nv, "trt");
        assert_eq!(rec_nv, "drba");
        assert_eq!(pack_nv, "vs_nv");

        // Intel 核显推荐 MVTools 流畅补帧
        let (be_igpu, rec_igpu, _, _) = compute_engine_matrix(Some(&uhd), &rt_dml, "auto");
        assert_eq!(rec_igpu, "mvt");
        assert_eq!(be_igpu, "mvt");
    }

    #[test]
    fn live_dxgi_detects_local_gpu_and_display() {
        let gpus = enumerate_gpus();
        assert!(!gpus.is_empty(), "DXGI 应至少检测到本机 1 块真实显卡");
        for g in &gpus {
            assert!(
                !g.name.to_lowercase().contains("virtual"),
                "虚拟显示器驱动应被过滤: {}",
                g.name
            );
            println!(
                "[DXGI GPU #{}] {} (vendor={}, {} MiB, discrete={}, tier={})",
                g.index, g.name, g.vendor, g.vram_mb, g.is_discrete, g.tier
            );
        }
        let primary = pick_primary_gpu(&gpus).unwrap();
        let hz = detect_display_refresh_hz();
        println!(
            "[DXGI TEST] 过滤虚拟显示器后共 {} 块真实显卡，主卡: {} ({}, {} MiB, tier={}, idx={}), 显示器 {}Hz",
            gpus.len(),
            primary.name,
            primary.vendor,
            primary.vram_mb,
            primary.tier,
            primary.index,
            hz
        );
        assert!(hz >= 24);
    }
}
