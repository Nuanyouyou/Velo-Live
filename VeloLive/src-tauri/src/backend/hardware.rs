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

pub fn classify_gpu_with_dxgi(
    index: u32,
    dxgi_index: u32,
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
        || (low.contains("vega") && vram_mb < 3072)
        || low.contains("890m")
        || low.contains("880m")
        || low.contains("780m")
        || low.contains("760m")
        || low.contains("680m")
        || low.contains("660m")
        || (vendor == "intel" && !low.contains("arc") && vram_mb < 2048)
        || (vendor == "intel" && low.contains("arc") && vram_mb < 3500);

    let is_discrete = match vendor.as_str() {
        "nvidia" => !is_igpu_name,
        "amd" => !is_igpu_name && (vram_mb >= 2048 || low.contains("rx ") || low.contains("pro ")),
        "intel" => !is_igpu_name && low.contains("arc") && vram_mb >= 3500,
        _ => vram_mb >= 2048 && !is_igpu_name,
    };

    // Tensor Core / RTX VSR 能力（严格限定 RTX 20/30/40/50 & 专业 RTX Ada/Blackwell，排除无 Tensor Core 的 GTX 16/10 系列）
    let supports_rtx_vsr = vendor == "nvidia"
        && (low.contains("rtx")
            || low.contains("ada")
            || low.contains("blackwell")
            || low.contains("quadro rtx"));

    // 保留对已安装 vs_nv 的 GTX 显卡运行时兼容（vram >= 3500），但安装向导推荐包严格以 supports_rtx_vsr 为准
    let supports_cuda_trt = vendor == "nvidia" && vram_mb >= 3500;
    let supports_directml = matches!(vendor.as_str(), "nvidia" | "amd" | "intel")
        && (vram_mb >= 512 || shared_mem_mb >= 2048);

    let tier = match vendor.as_str() {
        "nvidia" => {
            if supports_rtx_vsr {
                // 入门/中端 RTX（2050/2060/3050/4050 或 6GB 移动版 3060）归入 mid（推荐 TensorRT DRBA 轻量稳帧）；
                // RTX 3060 12G / 3060 Ti / 3070+ / 4060+ / 50xx / 2070+（显存 >= 7400 MiB）归入 high（满血 TensorRT DRBA）
                let is_mid_rtx_model = low.contains("2050")
                    || low.contains("2060")
                    || low.contains("3050")
                    || low.contains("4050")
                    || (low.contains("3060") && low.contains("laptop") && vram_mb < 7400);
                if !is_mid_rtx_model && vram_mb >= 7400 {
                    "high"
                } else if vram_mb >= 3500 {
                    "mid"
                } else {
                    "entry"
                }
            } else {
                // 非 RTX 显卡（GTX 1650 / 1650 Ti / 1660 / 1060 / 1070 / 1080 / MX / GT）无 Tensor Core：
                // GTX 1650 / 1050 / 1060 3G / MX / GT 等入门卡严格归入 entry，避免 DirectML 强开 1080p AI 补帧导致严重卡顿
                let is_entry_gtx = low.contains("1650")
                    || low.contains("1630")
                    || low.contains("1050")
                    || low.contains("1030")
                    || low.contains("mx")
                    || low.contains("gt ")
                    || low.contains("960")
                    || low.contains("950")
                    || low.contains("750");
                if !is_entry_gtx && vram_mb >= 5500 {
                    "mid"
                } else {
                    "entry"
                }
            }
        }
        "amd" => {
            if is_igpu_name || !is_discrete {
                "igpu"
            } else {
                let is_entry_rx = low.contains("6400")
                    || low.contains("6500")
                    || low.contains("5500")
                    || low.contains("5300")
                    || low.contains("rx 590")
                    || low.contains("rx 580")
                    || low.contains("rx 570")
                    || low.contains("rx 560")
                    || low.contains("rx 480")
                    || low.contains("rx 470");
                let is_high_rx = low.contains("6700")
                    || low.contains("6750")
                    || low.contains("6800")
                    || low.contains("6900")
                    || low.contains("6950")
                    || low.contains("7700")
                    || low.contains("7800")
                    || low.contains("7900")
                    || low.contains("9070");
                if !is_entry_rx && (is_high_rx || vram_mb >= 11000) {
                    "high"
                } else if !is_entry_rx && vram_mb >= 5500 {
                    "mid"
                } else {
                    "entry"
                }
            }
        }
        "intel" => {
            if !is_discrete || is_igpu_name {
                "igpu"
            } else {
                let is_entry_arc = low.contains("a380")
                    || low.contains("a370")
                    || low.contains("a350")
                    || low.contains("a310");
                if !is_entry_arc && vram_mb >= 7400 {
                    "high"
                } else if !is_entry_arc && vram_mb >= 5500 {
                    "mid"
                } else {
                    "entry"
                }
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
        dxgi_index,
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

pub fn classify_gpu(
    index: u32,
    name: String,
    vendor_id: u32,
    device_id: u32,
    vram_mb: i64,
    shared_mem_mb: i64,
) -> GpuAdapterInfo {
    classify_gpu_with_dxgi(index, index, name, vendor_id, device_id, vram_mb, shared_mem_mb)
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
                                list.push(classify_gpu_with_dxgi(
                                    hw_idx,
                                    idx,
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
    let dxgi_index = primary_gpu
        .map(|g| {
            // 优先使用 Windows 原生 DXGI 适配器索引（与 ORT_DML 枚举严格一致）；
            // k7sfunc 限制 gpu in 0..=2，若本机存在大量虚拟显卡导致原生 idx > 2，则安全回退过滤索引
            if g.dxgi_index <= 2 {
                g.dxgi_index
            } else {
                g.index.min(2)
            }
        })
        .unwrap_or(0);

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
            // 仅真正具备 Tensor Core 的 NVIDIA RTX 显卡（supports_rtx_vsr）默认优先走 TensorRT；
            // 无 Tensor Core 的 GTX 1650/1660/10xx 即使安装了 vs_nv 包也自动优先走免编译低显存 DirectML，
            // 避免长时间 trtexec 编译卡死与 4GB 显存溢出（用户仍可在设置中手动指定 TensorRT）
            let prefers_trt = gpu_vendor == "nvidia"
                && primary_gpu.map(|g| g.supports_rtx_vsr).unwrap_or(false)
                && can_trt;
            if prefers_trt {
                "trt"
            } else if can_dml {
                "dml"
            } else if gpu_vendor == "nvidia" && can_trt {
                "trt"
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
    display_hz: u32,
) -> (String, String, String, Vec<EngineAvailability>) {
    let gpu_vendor = primary_gpu.map(|g| g.vendor.as_str()).unwrap_or("other");
    let gpu_tier = primary_gpu.map(|g| g.tier.as_str()).unwrap_or("igpu");
    let gpu_vram = primary_gpu.map(|g| g.vram_mb).unwrap_or(0);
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

    // 多档位实机压测校准后的默认补帧推荐：
    // 1. 高端 RTX (Tensor Core + >=8G) + TensorRT → 满血全分辨率 DRBA 120（实测 168+ fps）
    // 2. 中端 RTX (RTX 2060/3050/4050/3060L) + TensorRT → DRBA 轻量（TensorRT turbo=2）
    // 3. 高/中端 DirectML 独显（AMD RX 6600+/7600+/7800XT、Intel Arc A580/A770、GTX 1660/1070/1080）→ DRBA 轻量
    //    （采用「全分辨率原画偶数帧 + 810p/720p AI 奇数帧」混合管线，兼顾原画锐度与 145~210fps 稳帧）
    // 4. 入门独显（GTX 1650/1050Ti/RX 6400/6500XT/Arc A380）与集成核显 → 升级版 MVTools 高精光流（全分辨率原画 1080p 430+fps，零 GPU 过载）
    //    同时仍保留「540p 混合全分辨率 DRBA 轻量」供低配卡用户按需手动体验（核显 780M 实测 161fps）
    // 5. 若显示器刷新率 <= 75Hz，脚本会自动对 60fps 直播原画直出省电零卡顿，仅对 30fps 直播补帧至 60fps
    let _ = display_hz;
    let recommended_engine = if drba_ok && drba_be == "trt" && gpu_tier == "high" && supports_vsr {
        "drba"
    } else if drba_ok && drba_be == "trt" && supports_vsr && gpu_tier == "mid" {
        "drba_lite"
    } else if drba_ok && matches!(gpu_tier, "high" | "mid") {
        "drba_lite"
    } else if mvt_ok && matches!(gpu_tier, "entry" | "igpu") {
        "mvt"
    } else if drba_ok {
        "drba_lite"
    } else if rife_ok && matches!(gpu_tier, "high" | "mid") {
        "rife"
    } else if mvt_ok {
        "mvt"
    } else if vsr_ok {
        "vsr"
    } else {
        "none"
    }
    .to_string();

    // 推荐下载的引擎包（供首次安装向导自动高亮）：
    // - 所有真正具备 Tensor Core 的 NVIDIA RTX 独显（>= 3.8GB 显存）推荐 vs_nv（TensorRT 满血/轻量比 DML 快 2 倍以上）
    // - GTX 1650/1660/10xx、AMD、Intel 独显与核显统一推荐 standard_dml（仅 126MB，内置 DirectML + MVTools，秒装免编译）
    let recommended_pack = if gpu_vendor == "nvidia" && supports_vsr && gpu_vram >= 3800 {
        "vs_nv"
    } else if supports_dml || gpu_tier != "other" {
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

        // AMD + Standard DML 运行库自动路由到 DirectML，默认稳帧推荐 drba_lite（混合全分辨率管线）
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
        let (be, rec_eng, rec_pack, matrix) = compute_engine_matrix(Some(&rx), &rt_dml, "auto", 144);
        assert_eq!(be, "dml");
        assert_eq!(rec_eng, "drba_lite");
        assert_eq!(rec_pack, "standard_dml");
        assert!(!matrix.iter().find(|e| e.id == "vsr").unwrap().available);
        assert!(matrix.iter().find(|e| e.id == "drba").unwrap().available);
        assert!(matrix.iter().find(|e| e.id == "drba_lite").unwrap().recommended);

        // RTX 4060 + TensorRT 运行库默认推荐满血 drba + vs_nv
        let mut rt_trt = rt_dml.clone();
        rt_trt.has_trt = true;
        let (be_nv, rec_nv, pack_nv, _) = compute_engine_matrix(Some(&rtx), &rt_trt, "auto", 180);
        assert_eq!(be_nv, "trt");
        assert_eq!(rec_nv, "drba");
        assert_eq!(pack_nv, "vs_nv");

        // RTX 4050 Laptop (6GB, Tensor Core) 归入 mid，推荐 vs_nv + drba_lite
        let rtx4050 = classify_gpu(
            0,
            "NVIDIA GeForce RTX 4050 Laptop GPU".into(),
            VENDOR_NVIDIA,
            0x28A1,
            5921,
            8000,
        );
        assert_eq!(rtx4050.tier, "mid");
        let (be_4050, rec_4050, pack_4050, _) =
            compute_engine_matrix(Some(&rtx4050), &rt_trt, "auto", 144);
        assert_eq!(be_4050, "trt");
        assert_eq!(rec_4050, "drba_lite");
        assert_eq!(pack_4050, "vs_nv");

        // GTX 1650 (4GB, 无 Tensor Core) 严格归入 entry，推荐 standard_dml + mvt（原画 1080p 流畅补帧，不强开卡顿 AI）
        let gtx1650 = classify_gpu(
            0,
            "NVIDIA GeForce GTX 1650".into(),
            VENDOR_NVIDIA,
            0x1F82,
            3962,
            8000,
        );
        assert_eq!(gtx1650.tier, "entry");
        assert!(!gtx1650.supports_rtx_vsr);
        let (be_1650, rec_1650, pack_1650, matrix_1650) =
            compute_engine_matrix(Some(&gtx1650), &rt_dml, "auto", 144);
        assert_eq!(rec_1650, "mvt");
        assert_eq!(be_1650, "mvt");
        assert_eq!(pack_1650, "standard_dml");
        assert!(matrix_1650.iter().find(|e| e.id == "drba_lite").unwrap().available);

        // 即使 GTX 1650 曾安装过 vs_nv（同时含 TRT 与 DML），自动模式也必须优先走免编译低显存 DirectML 而非强跑无 Tensor Core 的 TensorRT
        let (drba_be_1650_vsnv, _) =
            resolve_effective_backend(Some(&gtx1650), &rt_trt, "drba_lite", "auto", -1);
        assert_eq!(drba_be_1650_vsnv, "dml");
        let (rife_be_1650_vsnv, _) =
            resolve_effective_backend(Some(&gtx1650), &rt_trt, "rife", "auto", -1);
        assert_eq!(rife_be_1650_vsnv, "dml");

        // AMD 入门卡 RX 6500 XT 归入 entry，同样默认推荐 mvt
        let rx6500 = classify_gpu(
            0,
            "AMD Radeon RX 6500 XT".into(),
            VENDOR_AMD,
            0x743F,
            4080,
            8000,
        );
        assert_eq!(rx6500.tier, "entry");
        let (_, rec_6500, _, _) = compute_engine_matrix(Some(&rx6500), &rt_dml, "auto", 144);
        assert_eq!(rec_6500, "mvt");

        // Intel 核显推荐 MVTools 流畅补帧
        let (be_igpu, rec_igpu, _, _) = compute_engine_matrix(Some(&uhd), &rt_dml, "auto", 60);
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
