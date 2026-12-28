//! 全屏顺滑切换 + 流畅可缩放小窗播放（含置顶开关与悬停完整控制层）+ 关闭确认弹窗 +
//! OS 级双击视频切换 + 直播间右键画质监控菜单 + 悬浮视频画质监控 HUD + 上下边缘悬停控制条。

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize};

const BOTTOM_HUD_WIDTH: f64 = 1260.0;
const BOTTOM_HUD_HEIGHT_COMPACT: f64 = 66.0;
const BOTTOM_HUD_HEIGHT_EXPANDED: f64 = 554.0;
const TOP_HUD_HEIGHT: f64 = 62.0;
const CTX_MENU_WIDTH: f64 = 244.0;
const CTX_MENU_HEIGHT: f64 = 404.0;
const STATS_HUD_WIDTH: f64 = 320.0;
const STATS_HUD_HEIGHT: f64 = 318.0;
const CLOSE_DIALOG_WIDTH: f64 = 412.0;
const CLOSE_DIALOG_HEIGHT: f64 = 272.0;

// 供 Win32 WndProc 钩子零锁读取：小窗态、窗口全屏态、锁纵横比开关与当前视频真实纵横比
static IN_MINI_ATOMIC: AtomicBool = AtomicBool::new(false);
static IN_WINDOW_FS_ATOMIC: AtomicBool = AtomicBool::new(false);
static MINI_LOCK_ACTIVE: AtomicBool = AtomicBool::new(false);
static MINI_ASPECT_BITS: AtomicU64 = AtomicU64::new(0x3FFC_71C7_1C71_C71C); // 16.0 / 9.0
static DID_SIZE_DURING_LOOP: AtomicBool = AtomicBool::new(false);
static LAST_SIZE_WPARAM: AtomicUsize = AtomicUsize::new(0);
static LAST_LIVE_SIZE_MS: AtomicU64 = AtomicU64::new(0);
static MONO_EPOCH: OnceLock<Instant> = OnceLock::new();
static ORIG_MAIN_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static APP_HANDLE_GLOBAL: OnceLock<AppHandle> = OnceLock::new();

fn mono_now_ms() -> u64 {
    MONO_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[cfg(windows)]
pub fn install_main_aspect_hook(app: &AppHandle) {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetClientRect, SetWindowLongPtrW, GWLP_WNDPROC,
        WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_SIZE, WM_SIZING, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT,
        WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WNDPROC,
    };

    let _ = APP_HANDLE_GLOBAL.set(app.clone());

    unsafe extern "system" fn main_aspect_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_ENTERSIZEMOVE {
            crate::viewport::set_sizing_active(true);
            DID_SIZE_DURING_LOOP.store(false, Ordering::Relaxed);
            LAST_SIZE_WPARAM.store(0, Ordering::Relaxed);
            LAST_LIVE_SIZE_MS.store(0, Ordering::Relaxed);
            if let Some(app_ref) = APP_HANDLE_GLOBAL.get() {
                if let Some(st) = app_ref.try_state::<HudState>() {
                    hide_mini_hud(app_ref, &st);
                    hide_bottom_hud(app_ref, &st);
                    hide_top_hud(app_ref, &st);
                    hide_bar_popover_inner(app_ref, &st);
                }
            }
        } else if msg == WM_SIZE && crate::viewport::is_sizing_active() {
            // 实时自适应 + 零卡顿平衡：
            // 拖拽缩放期间按 ~60fps (16ms) 节流转发 WM_SIZE 给 WebView2，保证内容随边框实时流畅适配，
            // 同时过滤高回报率鼠标（500~1000Hz）的冗余消息风暴；跨进程 MPV 子窗由 viewport 异步节流贴合，
            // 松手 WM_EXITSIZEMOVE 再补发一次最终精准落位。
            DID_SIZE_DURING_LOOP.store(true, Ordering::Relaxed);
            LAST_SIZE_WPARAM.store(wparam.0, Ordering::Relaxed);
            let now = mono_now_ms();
            let prev_ms = LAST_LIVE_SIZE_MS.load(Ordering::Relaxed);
            if now.saturating_sub(prev_ms) >= 16 {
                LAST_LIVE_SIZE_MS.store(now, Ordering::Relaxed);
                let orig = ORIG_MAIN_WNDPROC.load(Ordering::Relaxed);
                let res = if orig != 0 {
                    let prev: WNDPROC = Some(std::mem::transmute(orig));
                    CallWindowProcW(prev, hwnd, msg, wparam, lparam)
                } else {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                };
                if IN_MINI_ATOMIC.load(Ordering::Relaxed)
                    || IN_WINDOW_FS_ATOMIC.load(Ordering::Relaxed)
                {
                    crate::viewport::fit_mini_direct_hwnd(hwnd.0 as isize, false);
                }
                return res;
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        } else if msg == WM_EXITSIZEMOVE {
            crate::viewport::set_sizing_active(false);
            let did_size = DID_SIZE_DURING_LOOP.swap(false, Ordering::Relaxed);
            let orig = ORIG_MAIN_WNDPROC.load(Ordering::Relaxed);
            let res = if orig != 0 {
                let prev: WNDPROC = Some(std::mem::transmute(orig));
                CallWindowProcW(prev, hwnd, msg, wparam, lparam)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            };
            if did_size {
                crate::viewport::reset_bounds_cache();
                let mut rc = RECT::default();
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let w = (rc.right - rc.left).max(0) as usize;
                    let h = (rc.bottom - rc.top).max(0) as usize;
                    let final_lp = LPARAM(((w & 0xFFFF) | ((h & 0xFFFF) << 16)) as isize);
                    let final_wp = WPARAM(LAST_SIZE_WPARAM.load(Ordering::Relaxed));
                    if orig != 0 {
                        let prev: WNDPROC = Some(std::mem::transmute(orig));
                        let _ = CallWindowProcW(prev, hwnd, WM_SIZE, final_wp, final_lp);
                    }
                }
                if IN_MINI_ATOMIC.load(Ordering::Relaxed)
                    || IN_WINDOW_FS_ATOMIC.load(Ordering::Relaxed)
                {
                    crate::viewport::fit_mini_direct_hwnd(hwnd.0 as isize, true);
                } else {
                    // 普通窗口模式由下方 velo://resize-settled 触发最终一次精准 set_viewport_bounds，
                    // 仅向 mpv.exe 投递单次精准尺寸更新，彻底避免松手后双重 ResizeBuffers 导致画面卡死。
                    if let Some(app_ref) = APP_HANDLE_GLOBAL.get() {
                        let _ = app_ref.emit("velo://resize-settled", ());
                    }
                }
            }
            return res;
        } else if msg == WM_SIZING && MINI_LOCK_ACTIVE.load(Ordering::Relaxed) && lparam.0 != 0 {
            let aspect = f64::from_bits(MINI_ASPECT_BITS.load(Ordering::Relaxed)).clamp(0.5, 3.5);
            let rc = &mut *(lparam.0 as *mut RECT);
            let edge = wparam.0 as u32;
            let cur_w = (rc.right - rc.left).max(260) as f64;
            let cur_h = (rc.bottom - rc.top).max(146) as f64;
            match edge {
                WMSZ_LEFT | WMSZ_RIGHT => {
                    let target_h = (cur_w / aspect).round() as i32;
                    let cy = (rc.top + rc.bottom) / 2;
                    rc.top = cy - target_h / 2;
                    rc.bottom = rc.top + target_h;
                }
                WMSZ_TOP | WMSZ_BOTTOM => {
                    let target_w = (cur_h * aspect).round() as i32;
                    let cx = (rc.left + rc.right) / 2;
                    rc.left = cx - target_w / 2;
                    rc.right = rc.left + target_w;
                }
                WMSZ_TOPLEFT | WMSZ_TOPRIGHT => {
                    let target_h = (cur_w / aspect).round() as i32;
                    rc.top = rc.bottom - target_h;
                }
                WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT => {
                    let target_h = (cur_w / aspect).round() as i32;
                    rc.bottom = rc.top + target_h;
                }
                _ => {}
            }
            return LRESULT(1);
        }

        let orig = ORIG_MAIN_WNDPROC.load(Ordering::Relaxed);
        let res = if orig != 0 {
            let prev: WNDPROC = Some(std::mem::transmute(orig));
            CallWindowProcW(prev, hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        };

        // 非拖拽态（如代码触发最大化/还原）下的小窗或窗口全屏同步贴合
        if msg == WM_SIZE
            && (IN_MINI_ATOMIC.load(Ordering::Relaxed)
                || IN_WINDOW_FS_ATOMIC.load(Ordering::Relaxed))
        {
            crate::viewport::fit_mini_direct_hwnd(hwnd.0 as isize, true);
        }

        res
    }

    if ORIG_MAIN_WNDPROC.load(Ordering::SeqCst) != 0 {
        return;
    }
    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(wh) = main_win.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                unsafe {
                    let hwnd = HWND(h.hwnd.get() as *mut c_void);
                    let prev = SetWindowLongPtrW(
                        hwnd,
                        GWLP_WNDPROC,
                        main_aspect_wndproc as *const () as isize,
                    );
                    if prev != 0 {
                        ORIG_MAIN_WNDPROC.store(prev, Ordering::SeqCst);
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn install_main_aspect_hook(_app: &AppHandle) {}

fn current_video_aspect() -> f64 {
    let v = f64::from_bits(MINI_ASPECT_BITS.load(Ordering::Relaxed));
    if v.is_finite() && v >= 0.5 && v <= 3.5 {
        v
    } else {
        16.0 / 9.0
    }
}

fn snap_mini_to_aspect(app: &AppHandle) {
    let Some(main_win) = app.get_webview_window("main") else {
        return;
    };
    let Ok(cur) = main_win.outer_size() else {
        return;
    };
    let aspect = current_video_aspect();
    let w = cur.width.max(260);
    let h = ((w as f64) / aspect).round().max(146.0) as u32;
    if (h as i32 - cur.height as i32).abs() >= 2 {
        let _ = main_win.set_size(PhysicalSize::new(w, h));
    }
    if let Some(vp) = app.try_state::<crate::viewport::ViewportState>() {
        crate::viewport::fit_mini(app, &vp);
    }
}

#[derive(Clone, Copy)]
struct SavedGeometry {
    pos: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    was_maximized: bool,
}

pub struct HudState {
    pub in_fullscreen: Arc<AtomicBool>,
    pub in_window_fs: Arc<AtomicBool>,
    pub in_mini: Arc<AtomicBool>,
    pub mini_pinned: Arc<AtomicBool>,
    pub mini_lock_aspect: Arc<AtomicBool>,
    pub mini_hud_shown: Arc<AtomicBool>,
    pub mini_hud_menu_open: Arc<AtomicBool>,
    pub bottom_shown: Arc<AtomicBool>,
    pub bottom_expanded: Arc<AtomicBool>,
    pub top_shown: Arc<AtomicBool>,
    pub ctx_menu_shown: Arc<AtomicBool>,
    pub bar_pop_shown: Arc<AtomicBool>,
    pub bar_pop_is_volume: Arc<AtomicBool>,
    pub bar_pop_kind: Arc<Mutex<String>>,
    pub bar_pop_trigger_rect: Arc<Mutex<Option<(i32, i32, i32, i32)>>>,
    pub bar_pop_anchor: Arc<Mutex<Option<(i32, i32, f64, f64)>>>,
    pub stats_enabled: Arc<AtomicBool>,
    pub stats_shown: Arc<AtomicBool>,
    pub close_dialog_shown: Arc<AtomicBool>,
    pub auth_dialog_shown: Arc<AtomicBool>,
    pub auth_dialog_payload: Arc<Mutex<String>>,
    watcher_started: AtomicBool,
    saved_geom: Mutex<Option<SavedGeometry>>,
    saved_mini_geom: Mutex<Option<SavedGeometry>>,
    last_mini_size: Mutex<Option<PhysicalSize<u32>>>,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            in_fullscreen: Arc::new(AtomicBool::new(false)),
            in_window_fs: Arc::new(AtomicBool::new(false)),
            in_mini: Arc::new(AtomicBool::new(false)),
            mini_pinned: Arc::new(AtomicBool::new(true)),
            mini_lock_aspect: Arc::new(AtomicBool::new(true)),
            mini_hud_shown: Arc::new(AtomicBool::new(false)),
            mini_hud_menu_open: Arc::new(AtomicBool::new(false)),
            bottom_shown: Arc::new(AtomicBool::new(false)),
            bottom_expanded: Arc::new(AtomicBool::new(false)),
            top_shown: Arc::new(AtomicBool::new(false)),
            ctx_menu_shown: Arc::new(AtomicBool::new(false)),
            bar_pop_shown: Arc::new(AtomicBool::new(false)),
            bar_pop_is_volume: Arc::new(AtomicBool::new(false)),
            bar_pop_kind: Arc::new(Mutex::new("quality".to_string())),
            bar_pop_trigger_rect: Arc::new(Mutex::new(None)),
            bar_pop_anchor: Arc::new(Mutex::new(None)),
            stats_enabled: Arc::new(AtomicBool::new(false)),
            stats_shown: Arc::new(AtomicBool::new(false)),
            close_dialog_shown: Arc::new(AtomicBool::new(false)),
            auth_dialog_shown: Arc::new(AtomicBool::new(false)),
            auth_dialog_payload: Arc::new(Mutex::new("{}".to_string())),
            watcher_started: AtomicBool::new(false),
            saved_geom: Mutex::new(None),
            saved_mini_geom: Mutex::new(None),
            last_mini_size: Mutex::new(None),
        }
    }
}

#[cfg(windows)]
fn bring_topmost(win: &tauri::WebviewWindow) {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };
    if let Ok(wh) = win.window_handle() {
        if let RawWindowHandle::Win32(h) = wh.as_raw() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(h.hwnd.get() as *mut c_void),
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

/// 彻底隐藏 Win32 悬浮窗：直接调用 Win32 ShowWindow(SW_HIDE) 并同步通知 tao，
/// 避免仅用 SetWindowPos(SWP_SHOWWINDOW) 显示后 tao 内部缓存认为窗口仍隐藏而跳过 hide()。
/// 若关闭前悬浮窗本身处于前台，先把焦点交回给它的 Owner（主窗口），防止 Windows 把焦点切到其他软件。
fn hide_overlay_window(win: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        use core::ffi::c_void;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, SetForegroundWindow,
            ShowWindow, GWLP_HWNDPARENT, SW_HIDE,
        };
        if let Ok(wh) = win.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                unsafe {
                    let hwnd = HWND(h.hwnd.get() as *mut c_void);
                    if GetForegroundWindow() == hwnd {
                        let owner_raw = GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT);
                        if owner_raw != 0 {
                            let owner = HWND(owner_raw as *mut c_void);
                            if IsWindowVisible(owner).as_bool() && !IsIconic(owner).as_bool() {
                                let _ = SetForegroundWindow(owner);
                            }
                        }
                    }
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }
    let _ = win.hide();
}

/// 将悬浮层（如视频画质监控 / 登录弹窗）设为 main 的 Win32 Owned 窗口，
/// 按场景控制是否置顶以及是否激活焦点：
/// - 始终携带 `SWP_NOOWNERZORDER`，绝对不触碰或改变主窗口的 Z-order，彻底杜绝弹出监控框时主窗口沉底/最小化；
/// - `activate = false`：使用 SWP_NOACTIVATE / SW_SHOWNOACTIVATE，绝不抢占主窗口/MPV 键盘焦点；
/// - `topmost = false`：不设 WS_EX_TOPMOST，依托 Win32 Owned 关系自然紧贴主窗口之上、其他前台软件之下。
#[cfg(windows)]
fn position_owned_overlay(
    overlay: &tauri::WebviewWindow,
    owner: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    topmost: bool,
    activate: bool,
) {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsChild, IsIconic,
        IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        GWLP_HWNDPARENT, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOOWNERZORDER, SWP_NOZORDER, SWP_SHOWWINDOW, SW_SHOW, SW_SHOWNOACTIVATE,
        WS_EX_TOPMOST,
    };

    let (Ok(owh), Ok(mwh)) = (overlay.window_handle(), owner.window_handle()) else {
        return;
    };
    let (RawWindowHandle::Win32(oh), RawWindowHandle::Win32(mh)) = (owh.as_raw(), mwh.as_raw())
    else {
        return;
    };

    unsafe {
        let overlay_hwnd = HWND(oh.hwnd.get() as *mut c_void);
        let owner_hwnd = HWND(mh.hwnd.get() as *mut c_void);

        // 主窗口已最小化时绝不弹出 Owned 悬浮窗
        if IsIconic(owner_hwnd).as_bool() {
            return;
        }

        // 绑定 Owner 关系，使 Z-order 与最小化行为自动跟随主窗口
        if GetWindowLongPtrW(overlay_hwnd, GWLP_HWNDPARENT) != owner_hwnd.0 as isize {
            let _ = SetWindowLongPtrW(overlay_hwnd, GWLP_HWNDPARENT, owner_hwnd.0 as isize);
        }

        // 强制 SWP_NOOWNERZORDER，确保永远不会反向拖低/沉降主窗口
        let base_flags = if activate {
            SWP_SHOWWINDOW | SWP_NOOWNERZORDER
        } else {
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER
        };

        if topmost {
            let _ = SetWindowPos(overlay_hwnd, HWND_TOPMOST, x, y, w, h, base_flags);
        } else {
            let ex_style = GetWindowLongPtrW(overlay_hwnd, GWL_EXSTYLE) as u32;
            let was_topmost = (ex_style & WS_EX_TOPMOST.0) != 0;

            let fg = GetForegroundWindow();
            let mut fg_pid: u32 = 0;
            if !fg.0.is_null() {
                let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
            }
            let owner_in_fg = fg == owner_hwnd
                || fg == overlay_hwnd
                || fg_pid == std::process::id()
                || (!fg.0.is_null() && IsChild(owner_hwnd, fg).as_bool());

            if was_topmost {
                // 仅当之前是全局置顶（如从全屏/置顶小窗切回）时移除 WS_EX_TOPMOST
                let _ = SetWindowPos(overlay_hwnd, HWND_NOTOPMOST, x, y, w, h, base_flags);
            } else if owner_in_fg || activate {
                // 本软件在前台时直接将悬浮窗提到非置顶层最上方（严格浮于主窗与 MPV 之上，绝不动主窗 Z-order）
                let _ = SetWindowPos(overlay_hwnd, HWND_TOP, x, y, w, h, base_flags);
            } else {
                // 其他软件在前台时不动 Z-order，仅同步几何坐标，避免盖住用户当前工作软件
                let _ = SetWindowPos(overlay_hwnd, None, x, y, w, h, base_flags | SWP_NOZORDER);
            }
        }

        if activate {
            if !IsWindowVisible(overlay_hwnd).as_bool() {
                let _ = ShowWindow(overlay_hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(overlay_hwnd);
        } else if !IsWindowVisible(overlay_hwnd).as_bool() {
            let _ = ShowWindow(overlay_hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

#[cfg(windows)]
fn is_app_or_mpv_foreground(app: &AppHandle) -> bool {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsChild,
    };

    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut fg_pid: u32 = 0;
        let _ = GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_pid == std::process::id() {
            return true;
        }
        // MPV 为跨进程嵌入子窗口，检查前台窗口是否为 main 的子窗口
        if let Some(main_win) = app.get_webview_window("main") {
            if let Ok(wh) = main_win.window_handle() {
                if let RawWindowHandle::Win32(h) = wh.as_raw() {
                    let main_hwnd = HWND(h.hwnd.get() as *mut c_void);
                    if fg == main_hwnd || IsChild(main_hwnd, fg).as_bool() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(not(windows))]
fn is_app_or_mpv_foreground(_app: &AppHandle) -> bool {
    true
}

#[cfg(windows)]
fn is_point_inside_window(win: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    if let Ok(wh) = win.window_handle() {
        if let RawWindowHandle::Win32(h) = wh.as_raw() {
            unsafe {
                let mut rc = RECT::default();
                if GetWindowRect(HWND(h.hwnd.get() as *mut c_void), &mut rc).is_ok() {
                    return x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom;
                }
            }
        }
    }
    false
}

#[cfg(not(windows))]
fn is_point_inside_window(_win: &tauri::WebviewWindow, _x: i32, _y: i32) -> bool {
    false
}

/// 获取上下悬浮 HUD 的锚定屏幕矩形：(left, top, width, height, scale)
/// - OS 全屏态：锚定当前显示器全屏矩形；
/// - 窗口全屏态：精确锚定 main 桌面窗口当前矩形。
fn get_hud_anchor_rect(app: &AppHandle, state: &HudState) -> Option<(i32, i32, i32, i32, f64)> {
    let main_win = app.get_webview_window("main")?;
    let scale = main_win
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);

    if state.in_fullscreen.load(Ordering::SeqCst) {
        let mon = main_win.current_monitor().ok().flatten()?;
        let pos = mon.position();
        let sz = mon.size();
        return Some((pos.x, pos.y, sz.width as i32, sz.height as i32, scale));
    }

    if state.in_window_fs.load(Ordering::SeqCst) {
        let pos = main_win.outer_position().ok()?;
        let sz = main_win.outer_size().ok()?;
        if sz.width > 120 && sz.height > 120 {
            return Some((pos.x, pos.y, sz.width as i32, sz.height as i32, scale));
        }
    }

    None
}

fn layout_bottom_hud(app: &AppHandle, state: &HudState, show: bool) {
    let Some(hud) = app.get_webview_window("hud") else {
        return;
    };
    let expanded = state.bottom_expanded.load(Ordering::SeqCst);
    let logical_h = if expanded {
        BOTTOM_HUD_HEIGHT_EXPANDED
    } else {
        BOTTOM_HUD_HEIGHT_COMPACT
    };

    if let Some((ax, ay, aw, ah, scale)) = get_hud_anchor_rect(app, state) {
        let margin_x = (24.0 * scale) as i32;
        let hud_w = ((BOTTOM_HUD_WIDTH * scale) as i32).min((aw - margin_x).max(320));
        let hud_h = ((logical_h * scale) as i32).min((ah - (56.0 * scale) as i32).max(66));
        let margin_bottom = (14.0 * scale) as i32;
        let x = ax + (aw - hud_w) / 2;
        let y = ay + ah - hud_h - margin_bottom;
        let _ = hud.set_size(PhysicalSize::new(hud_w as u32, hud_h as u32));
        let _ = hud.set_position(PhysicalPosition::new(x, y));
    }
    if show {
        let _ = hud.set_always_on_top(true);
        let _ = hud.show();
        #[cfg(windows)]
        bring_topmost(&hud);
        state.bottom_shown.store(true, Ordering::SeqCst);
    }
}

fn hide_bottom_hud(app: &AppHandle, state: &HudState) {
    state.bottom_expanded.store(false, Ordering::SeqCst);
    if !state.bottom_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(hud) = app.get_webview_window("hud") {
        let _ = hud.hide();
    }
    let _ = app.emit("liveflow://hud-collapsed", ());
}

fn show_top_hud(app: &AppHandle, state: &HudState) {
    let Some(hud) = app.get_webview_window("hud-top") else {
        return;
    };
    if let Some((ax, ay, aw, _ah, scale)) = get_hud_anchor_rect(app, state) {
        let hud_w = aw.max(240) as u32;
        let hud_h = (TOP_HUD_HEIGHT * scale) as u32;
        let _ = hud.set_size(PhysicalSize::new(hud_w, hud_h));
        let _ = hud.set_position(PhysicalPosition::new(ax, ay));
    }
    let _ = hud.set_always_on_top(true);
    let _ = hud.show();
    #[cfg(windows)]
    bring_topmost(&hud);
    state.top_shown.store(true, Ordering::SeqCst);
}

fn hide_top_hud(app: &AppHandle, state: &HudState) {
    if !state.top_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(hud) = app.get_webview_window("hud-top") {
        let _ = hud.hide();
    }
}

pub fn layout_mini_hud(app: &AppHandle, state: &HudState, show: bool) {
    let Some(mini_hud) = app.get_webview_window("mini-hud") else {
        return;
    };
    let Some(main_win) = app.get_webview_window("main") else {
        return;
    };

    // 优先精准对齐视频视口子窗口的真实物理屏幕矩形（完全剔除 Win11 无边框窗口外部隐形缩放边距），
    // 彻底避免小窗悬浮操控层比实际视频画面更大一圈。
    let target_rect = app
        .try_state::<crate::viewport::ViewportState>()
        .and_then(|vp| crate::viewport::get_viewport_screen_rect(&vp))
        .map(|(l, t, r, b)| {
            (
                PhysicalPosition::new(l, t),
                PhysicalSize::new((r - l).max(1) as u32, (b - t).max(1) as u32),
            )
        })
        .or_else(|| {
            match (main_win.inner_position(), main_win.inner_size()) {
                (Ok(pos), Ok(size)) if size.width > 40 && size.height > 40 => Some((pos, size)),
                _ => match (main_win.outer_position(), main_win.outer_size()) {
                    (Ok(pos), Ok(size)) if size.width > 40 && size.height > 40 => Some((pos, size)),
                    _ => None,
                },
            }
        });

    if let Some((pos, size)) = target_rect {
        if size.width > 40 && size.height > 40 {
            let _ = mini_hud.set_size(size);
            let _ = mini_hud.set_position(pos);
        }
    }
    if show {
        let _ = mini_hud.set_always_on_top(true);
        let _ = mini_hud.show();
        #[cfg(windows)]
        bring_topmost(&mini_hud);
        state.mini_hud_shown.store(true, Ordering::SeqCst);
    }
}

pub fn hide_mini_hud(app: &AppHandle, state: &HudState) {
    state.mini_hud_menu_open.store(false, Ordering::SeqCst);
    if !state.mini_hud_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(mini_hud) = app.get_webview_window("mini-hud") {
        let _ = mini_hud.hide();
    }
    let _ = app.emit("velo://mini-hud-collapsed", ());
}

fn show_ctx_menu(app: &AppHandle, state: &HudState, screen_x: i32, screen_y: i32) {
    let Some(menu) = app.get_webview_window("ctx-menu") else {
        return;
    };
    let mut scale = 1.0_f64;
    let mut mon_left = 0_i32;
    let mut mon_top = 0_i32;
    let mut mon_right = 1920_i32;
    let mut mon_bottom = 1080_i32;

    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = main_win.current_monitor() {
            scale = mon.scale_factor();
            mon_left = mon.position().x;
            mon_top = mon.position().y;
            mon_right = mon_left + mon.size().width as i32;
            mon_bottom = mon_top + mon.size().height as i32;
        }
    }

    let menu_w = (CTX_MENU_WIDTH * scale) as i32;
    let menu_h = (CTX_MENU_HEIGHT * scale) as i32;
    let pad = (10.0 * scale) as i32;

    let x = if screen_x + menu_w + pad > mon_right {
        (screen_x - menu_w).max(mon_left + pad)
    } else {
        screen_x.max(mon_left + pad)
    };
    let y = if screen_y + menu_h + pad > mon_bottom {
        (screen_y - menu_h).max(mon_top + pad)
    } else {
        screen_y.max(mon_top + pad)
    };

    let _ = menu.set_size(PhysicalSize::new(menu_w as u32, menu_h as u32));
    let _ = menu.set_position(PhysicalPosition::new(x, y));
    let _ = menu.set_always_on_top(true);
    let _ = menu.show();
    #[cfg(windows)]
    bring_topmost(&menu);
    state.ctx_menu_shown.store(true, Ordering::SeqCst);
    let _ = app.emit("velo://ctx-menu-opened", ());
}

fn hide_ctx_menu(app: &AppHandle, state: &HudState) {
    if !state.ctx_menu_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(menu) = app.get_webview_window("ctx-menu") {
        let _ = menu.hide();
    }
}

fn show_bar_popover_inner(
    app: &AppHandle,
    state: &HudState,
    kind: &str,
    anchor_x: i32,
    anchor_y: i32,
    logical_w: f64,
    logical_h: f64,
    trigger_rect: Option<(i32, i32, i32, i32)>,
) {
    let Some(pop) = app.get_webview_window("bar-popover") else {
        return;
    };
    hide_ctx_menu(app, state);

    let mut scale = 1.0_f64;
    let mut mon_left = 0_i32;
    let mut mon_top = 0_i32;
    let mut mon_right = 1920_i32;
    let mut mon_bottom = 1080_i32;

    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = main_win.current_monitor() {
            scale = mon.scale_factor();
            mon_left = mon.position().x;
            mon_top = mon.position().y;
            mon_right = mon_left + mon.size().width as i32;
            mon_bottom = mon_top + mon.size().height as i32;
        }
    }

    let pop_w = (logical_w * scale).round().max(44.0) as i32;
    let pop_h = (logical_h * scale).round().max(64.0) as i32;
    let pad = (8.0 * scale).round() as i32;
    let gap = (6.0 * scale).round() as i32;

    let open_down = kind.starts_with("search-platform");
    let (x, y) = if open_down {
        // 顶部搜索栏平台下拉：左对齐按钮并向下展开，悬浮在视频画面上方
        let left_anchor = trigger_rect.map(|(l, _, _, _)| l).unwrap_or(anchor_x - pop_w / 2);
        let x = left_anchor.clamp(mon_left + pad, (mon_right - pop_w - pad).max(mon_left + pad));
        let y = (anchor_y + gap).clamp(mon_top + pad, (mon_bottom - pop_h - pad).max(mon_top + pad));
        (x, y)
    } else {
        // 底部播放栏弹层：默认向上展开，水平以触发按钮中心对齐并安全限制在显示器边界内
        let x = (anchor_x - pop_w / 2)
            .clamp(mon_left + pad, (mon_right - pop_w - pad).max(mon_left + pad));
        let y = (anchor_y - pop_h - gap).max(mon_top + pad);
        (x, y)
    };

    let _ = pop.set_size(PhysicalSize::new(pop_w as u32, pop_h as u32));
    let _ = pop.set_position(PhysicalPosition::new(x, y));
    let _ = pop.set_always_on_top(true);
    let _ = pop.show();
    #[cfg(windows)]
    bring_topmost(&pop);

    state.bar_pop_is_volume.store(kind == "volume", Ordering::SeqCst);
    if let Ok(mut k) = state.bar_pop_kind.lock() {
        *k = kind.to_string();
    }
    if let Ok(mut guard) = state.bar_pop_trigger_rect.lock() {
        *guard = trigger_rect;
    }
    if let Ok(mut guard) = state.bar_pop_anchor.lock() {
        *guard = Some((anchor_x, anchor_y, logical_w, logical_h));
    }
    state.bar_pop_shown.store(true, Ordering::SeqCst);
    let _ = app.emit("velo://bar-popover-opened", kind);
}

fn resize_bar_popover_inner(app: &AppHandle, state: &HudState, logical_w: f64, logical_h: f64) {
    if !state.bar_pop_shown.load(Ordering::SeqCst) {
        return;
    }
    let Some(pop) = app.get_webview_window("bar-popover") else {
        return;
    };
    let anchor = state.bar_pop_anchor.lock().ok().and_then(|g| *g);
    let Some((anchor_x, anchor_y, base_w, _base_h)) = anchor else {
        return;
    };

    let mut scale = 1.0_f64;
    let mut mon_left = 0_i32;
    let mut mon_top = 0_i32;
    let mut mon_right = 1920_i32;
    let mut mon_bottom = 1080_i32;

    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = main_win.current_monitor() {
            scale = mon.scale_factor();
            mon_left = mon.position().x;
            mon_top = mon.position().y;
            mon_right = mon_left + mon.size().width as i32;
            mon_bottom = mon_top + mon.size().height as i32;
        }
    }

    let pop_w = (logical_w * scale).round().max(44.0) as i32;
    let pop_h = (logical_h * scale).round().max(64.0) as i32;
    let base_pop_w = (base_w * scale).round().max(44.0) as i32;
    let pad = (8.0 * scale).round() as i32;
    let gap = (6.0 * scale).round() as i32;

    // 核心防闪烁铁律：保持原主选单卡片在屏幕上的绝对像素坐标纹丝不动！
    // - 展开时优先向右延伸（x 保持 base_left 不变，右侧弹出说明卡）；
    // - 若右侧屏幕空间不足，改为向左延伸（x = base_left + base_pop_w - pop_w），并通知前端翻转排列，使主选单卡片依然停在原坐标；
    // - 始终使用单次原子 Win32 SetWindowPos（带 SWP_NOOWNERZORDER | SWP_NOACTIVATE），杜绝分步 resize+move 引起的瞬时跳动与鼠标抖动。
    let base_left = (anchor_x - base_pop_w / 2)
        .clamp(mon_left + pad, (mon_right - base_pop_w - pad).max(mon_left + pad));
    let (x, guide_side) = if pop_w <= base_pop_w + 4 {
        (base_left, "right")
    } else if base_left + pop_w <= mon_right - pad {
        (base_left, "right")
    } else {
        let left_x = (base_left + base_pop_w - pop_w).max(mon_left + pad);
        (left_x, "left")
    };
    let y = (anchor_y - pop_h - gap).clamp(mon_top + pad, (mon_bottom - pop_h - pad).max(mon_top + pad));

    let _ = app.emit("velo://bar-popover-guide-side", guide_side);

    #[cfg(windows)]
    {
        use core::ffi::c_void;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        };
        if let Ok(wh) = pop.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                unsafe {
                    let _ = SetWindowPos(
                        HWND(h.hwnd.get() as *mut c_void),
                        None,
                        x,
                        y,
                        pop_w,
                        pop_h,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
                    );
                }
                return;
            }
        }
    }

    let _ = pop.set_size(PhysicalSize::new(pop_w as u32, pop_h as u32));
    let _ = pop.set_position(PhysicalPosition::new(x, y));
}

fn hide_bar_popover_inner(app: &AppHandle, state: &HudState) {
    state.bar_pop_is_volume.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = state.bar_pop_trigger_rect.lock() {
        *guard = None;
    }
    if !state.bar_pop_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(pop) = app.get_webview_window("bar-popover") {
        let _ = pop.hide();
    }
    let _ = app.emit("velo://bar-popover-closed", ());
}

fn show_close_dialog_inner(app: &AppHandle, state: &HudState) {
    let Some(dlg) = app.get_webview_window("close-dialog") else {
        return;
    };
    hide_ctx_menu(app, state);
    if let Some(main_win) = app.get_webview_window("main") {
        let scale = main_win.scale_factor().unwrap_or(1.0);
        let dlg_w = (CLOSE_DIALOG_WIDTH * scale) as i32;
        let dlg_h = (CLOSE_DIALOG_HEIGHT * scale) as i32;

        let mut x = 200;
        let mut y = 180;
        if let (Ok(pos), Ok(size)) = (main_win.outer_position(), main_win.outer_size()) {
            x = pos.x + (size.width as i32 - dlg_w) / 2;
            y = pos.y + (size.height as i32 - dlg_h) / 2;
        }
        if let Ok(Some(mon)) = main_win.current_monitor() {
            let ml = mon.position().x + 16;
            let mt = mon.position().y + 16;
            let mr = mon.position().x + mon.size().width as i32 - dlg_w - 16;
            let mb = mon.position().y + mon.size().height as i32 - dlg_h - 16;
            x = x.clamp(ml, mr.max(ml));
            y = y.clamp(mt, mb.max(mt));
        }

        let _ = dlg.set_size(PhysicalSize::new(dlg_w as u32, dlg_h as u32));
        let _ = dlg.set_position(PhysicalPosition::new(x, y));
    }
    let _ = dlg.set_always_on_top(true);
    let _ = dlg.show();
    let _ = dlg.set_focus();
    state.close_dialog_shown.store(true, Ordering::SeqCst);
    let _ = app.emit("velo://close-dialog-opened", ());
}

fn hide_close_dialog_inner(app: &AppHandle, state: &HudState) {
    if !state.close_dialog_shown.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(dlg) = app.get_webview_window("close-dialog") {
        let _ = dlg.hide();
    }
}

fn show_auth_dialog_inner(
    app: &AppHandle,
    state: &HudState,
    platform: &str,
    quality_code: &str,
    quality_label: &str,
) {
    let Some(dlg) = app.get_webview_window("auth-dialog") else {
        return;
    };
    hide_ctx_menu(app, state);
    hide_bar_popover_inner(app, state);
    hide_bottom_hud(app, state);
    hide_mini_hud(app, state);

    let payload = serde_json::json!({
        "platform": platform,
        "quality_code": quality_code,
        "quality_label": quality_label,
    })
    .to_string();
    if let Ok(mut guard) = state.auth_dialog_payload.lock() {
        *guard = payload.clone();
    }

    let (logical_w, logical_h) = if platform == "douyu" {
        (536.0_f64, 520.0_f64)
    } else {
        (468.0_f64, 468.0_f64)
    };

    if let Some(main_win) = app.get_webview_window("main") {
        let scale = main_win.scale_factor().unwrap_or(1.0);
        let dlg_w = (logical_w * scale).round() as i32;
        let dlg_h = (logical_h * scale).round() as i32;

        let mut x = 220;
        let mut y = 140;
        if state.in_fullscreen.load(Ordering::SeqCst) {
            if let Ok(Some(mon)) = main_win.current_monitor() {
                x = mon.position().x + (mon.size().width as i32 - dlg_w) / 2;
                y = mon.position().y + (mon.size().height as i32 - dlg_h) / 2;
            }
        } else if let (Ok(pos), Ok(size)) = (main_win.outer_position(), main_win.outer_size()) {
            x = pos.x + (size.width as i32 - dlg_w) / 2;
            y = pos.y + (size.height as i32 - dlg_h) / 2;
        }
        if let Ok(Some(mon)) = main_win.current_monitor() {
            let ml = mon.position().x + 16;
            let mt = mon.position().y + 16;
            let mr = mon.position().x + mon.size().width as i32 - dlg_w - 16;
            let mb = mon.position().y + mon.size().height as i32 - dlg_h - 16;
            x = x.clamp(ml, mr.max(ml));
            y = y.clamp(mt, mb.max(mt));
        }

        // 不设全局置顶（topmost = false），仅通过 Win32 Owner 绑定在主窗口上方：
        // 在软件内浮于视频画面之上；切去浏览器复制 Cookie 时自动沉于浏览器之后
        #[cfg(windows)]
        {
            position_owned_overlay(&dlg, &main_win, x, y, dlg_w, dlg_h, false, true);
        }
        #[cfg(not(windows))]
        {
            let _ = dlg.set_size(PhysicalSize::new(dlg_w as u32, dlg_h as u32));
            let _ = dlg.set_position(PhysicalPosition::new(x, y));
            let _ = dlg.set_always_on_top(false);
            let _ = dlg.show();
            let _ = dlg.set_focus();
        }
    }

    state.auth_dialog_shown.store(true, Ordering::SeqCst);
    let _ = app.emit("velo://auth-dialog-opened", payload);
}

fn hide_auth_dialog_inner(app: &AppHandle, state: &HudState) {
    state.auth_dialog_shown.store(false, Ordering::SeqCst);
    if let Some(dlg) = app.get_webview_window("auth-dialog") {
        hide_overlay_window(&dlg);
    }
    let _ = app.emit("velo://auth-dialog-closed", ());
}

pub fn sync_stats_hud(app: &AppHandle, state: &HudState) {
    let Some(stats_win) = app.get_webview_window("stats-hud") else {
        return;
    };
    if !state.stats_enabled.load(Ordering::SeqCst) {
        state.stats_shown.store(false, Ordering::SeqCst);
        hide_overlay_window(&stats_win);
        return;
    }

    let Some(main_win) = app.get_webview_window("main") else {
        return;
    };
    if main_win.is_minimized().unwrap_or(false) {
        state.stats_shown.store(false, Ordering::SeqCst);
        hide_overlay_window(&stats_win);
        return;
    }

    let in_fs = state.in_fullscreen.load(Ordering::SeqCst);
    let in_pinned_mini =
        state.in_mini.load(Ordering::SeqCst) && state.mini_pinned.load(Ordering::SeqCst);
    // OS 全屏态若用户 Alt-Tab 切到其他软件，立即收起监控面板避免盖住其他应用
    if in_fs && !in_pinned_mini && !is_app_or_mpv_foreground(app) {
        state.stats_shown.store(false, Ordering::SeqCst);
        hide_overlay_window(&stats_win);
        return;
    }

    let vp_rect = app
        .try_state::<crate::viewport::ViewportState>()
        .and_then(|vp| crate::viewport::get_viewport_screen_rect(&vp));

    let Some((vp_left, vp_top, vp_right, vp_bottom)) = vp_rect else {
        state.stats_shown.store(false, Ordering::SeqCst);
        hide_overlay_window(&stats_win);
        return;
    };

    let scale = main_win
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    let hud_w = ((STATS_HUD_WIDTH * scale) as i32).min((vp_right - vp_left - 16).max(220));
    let hud_h = ((STATS_HUD_HEIGHT * scale) as i32).min((vp_bottom - vp_top - 16).max(170));
    let x = vp_left + (14.0 * scale) as i32;
    let y = vp_top + (if in_fs { 54.0 } else { 14.0 } * scale) as i32;

    #[cfg(windows)]
    {
        position_owned_overlay(
            &stats_win,
            &main_win,
            x,
            y,
            hud_w,
            hud_h,
            in_fs || in_pinned_mini,
            false,
        );
    }
    #[cfg(not(windows))]
    {
        let _ = stats_win.set_size(PhysicalSize::new(hud_w as u32, hud_h as u32));
        let _ = stats_win.set_position(PhysicalPosition::new(x, y));
        let _ = stats_win.set_always_on_top(in_fs || in_pinned_mini);
        let _ = stats_win.show();
    }
    state.stats_shown.store(true, Ordering::SeqCst);
}

pub fn apply_mini_mode(
    app: &AppHandle,
    state: &HudState,
    mini: bool,
    always_on_top: bool,
    lock_aspect: bool,
) -> Result<(), String> {
    let Some(main_win) = app.get_webview_window("main") else {
        return Err("主窗口不存在".to_string());
    };

    hide_ctx_menu(app, state);
    hide_bar_popover_inner(app, state);
    hide_close_dialog_inner(app, state);
    hide_auth_dialog_inner(app, state);

    if mini {
        if state.in_mini.load(Ordering::SeqCst) {
            return Ok(());
        }

        // 若当前处于窗口全屏，先退出窗口全屏
        if state.in_window_fs.swap(false, Ordering::SeqCst) {
            IN_WINDOW_FS_ATOMIC.store(false, Ordering::SeqCst);
            hide_bottom_hud(app, state);
            hide_top_hud(app, state);
            let _ = app.emit("velo://window-fs-changed", false);
        }

        // 若当前处于全屏，先无缝退出全屏并继承全屏前的正常窗口几何
        let mut geom_to_save: Option<SavedGeometry> = None;
        if state.in_fullscreen.load(Ordering::SeqCst) {
            hide_bottom_hud(app, state);
            hide_top_hud(app, state);
            let _ = main_win.set_fullscreen(false);
            state.in_fullscreen.store(false, Ordering::SeqCst);
            let _ = app.emit("liveflow://fullscreen-changed", false);
            geom_to_save = state.saved_geom.lock().ok().and_then(|mut g| g.take());
        }

        let geom = geom_to_save.unwrap_or_else(|| SavedGeometry {
            pos: main_win
                .outer_position()
                .unwrap_or(PhysicalPosition::new(100, 80)),
            size: main_win
                .outer_size()
                .unwrap_or(PhysicalSize::new(1240, 740)),
            was_maximized: main_win.is_maximized().unwrap_or(false),
        });
        if let Ok(mut g) = state.saved_mini_geom.lock() {
            *g = Some(geom);
        }

        state.in_mini.store(true, Ordering::SeqCst);
        IN_MINI_ATOMIC.store(true, Ordering::SeqCst);
        state.mini_pinned.store(always_on_top, Ordering::SeqCst);
        state.mini_lock_aspect.store(lock_aspect, Ordering::SeqCst);
        MINI_LOCK_ACTIVE.store(lock_aspect, Ordering::SeqCst);
        let _ = app.emit("velo://mini-changed", true);
        let _ = app.emit("velo://mini-pinned-changed", always_on_top);
        let _ = app.emit("velo://mini-lock-aspect-changed", lock_aspect);

        if geom.was_maximized {
            let _ = main_win.unmaximize();
        }

        let _ = main_win.set_min_size(Some(LogicalSize::new(320.0_f64, 180.0_f64)));

        let scale = main_win.scale_factor().unwrap_or(1.0);
        let aspect = current_video_aspect();
        let mut target_size = state
            .last_mini_size
            .lock()
            .ok()
            .and_then(|s| *s)
            .unwrap_or_else(|| {
                let w = (520.0 * scale).round();
                let h = (w / aspect).round();
                PhysicalSize::new(w as u32, h as u32)
            });

        if lock_aspect {
            let snapped_h = ((target_size.width as f64) / aspect).round().max(160.0) as u32;
            target_size.height = snapped_h;
        }

        let _ = main_win.set_size(target_size);

        if let Ok(Some(mon)) = main_win.current_monitor() {
            let mpos = mon.position();
            let msize = mon.size();
            let margin_r = (28.0 * scale) as i32;
            let margin_b = (68.0 * scale) as i32;
            let x = mpos.x + msize.width as i32 - target_size.width as i32 - margin_r;
            let y = mpos.y + msize.height as i32 - target_size.height as i32 - margin_b;
            let _ = main_win.set_position(PhysicalPosition::new(x.max(mpos.x), y.max(mpos.y)));
        }

        let _ = main_win.set_always_on_top(always_on_top);
        if let Some(vp) = app.try_state::<crate::viewport::ViewportState>() {
            crate::viewport::fit_mini(app, &vp);
        }
        // 延迟补齐一次精确贴合，防止 unmaximize() 后 DWM 晚一帧完成几何生效留下边缘缝隙
        let app_delay = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(70));
            let app_inner = app_delay.clone();
            let _ = app_delay.run_on_main_thread(move || {
                if let Some(st) = app_inner.try_state::<HudState>() {
                    if st.in_mini.load(Ordering::SeqCst) {
                        if let Some(vp) = app_inner.try_state::<crate::viewport::ViewportState>() {
                            crate::viewport::fit_mini(&app_inner, &vp);
                        }
                    }
                }
            });
        });
        sync_stats_hud(app, state);
    } else {
        if !state.in_mini.load(Ordering::SeqCst) {
            return Ok(());
        }
        hide_mini_hud(app, state);
        MINI_LOCK_ACTIVE.store(false, Ordering::SeqCst);
        IN_MINI_ATOMIC.store(false, Ordering::SeqCst);

        if let Ok(cur_sz) = main_win.outer_size() {
            if cur_sz.width >= 260 && cur_sz.height >= 146 {
                if let Ok(mut last) = state.last_mini_size.lock() {
                    *last = Some(cur_sz);
                }
            }
        }

        let _ = main_win.set_always_on_top(false);
        let _ = main_win.set_min_size(Some(LogicalSize::new(860.0_f64, 520.0_f64)));

        let saved = state.saved_mini_geom.lock().ok().and_then(|mut g| g.take());
        if let Some(geom) = saved {
            if geom.was_maximized {
                let _ = main_win.maximize();
            } else {
                let _ = main_win.set_size(geom.size);
                let _ = main_win.set_position(geom.pos);
            }
        }
        state.in_mini.store(false, Ordering::SeqCst);
        let _ = app.emit("velo://mini-changed", false);
        sync_stats_hud(app, state);
    }

    Ok(())
}

pub fn apply_window_fullscreen(
    app: &AppHandle,
    state: &HudState,
    enabled: bool,
) -> Result<(), String> {
    let Some(main_win) = app.get_webview_window("main") else {
        return Err("主窗口不存在".to_string());
    };

    hide_ctx_menu(app, state);
    hide_bar_popover_inner(app, state);
    hide_close_dialog_inner(app, state);
    hide_auth_dialog_inner(app, state);

    if enabled {
        if state.in_window_fs.load(Ordering::SeqCst) {
            return Ok(());
        }
        // 若当前在 OS 全屏或小窗态，先恢复到普通桌面窗口再进入窗口全屏
        if state.in_fullscreen.load(Ordering::SeqCst) {
            let _ = apply_fullscreen(app, state, false);
        }
        if state.in_mini.load(Ordering::SeqCst) {
            let _ = apply_mini_mode(app, state, false, false, false);
        }

        hide_bottom_hud(app, state);
        hide_top_hud(app, state);
        state.in_window_fs.store(true, Ordering::SeqCst);
        IN_WINDOW_FS_ATOMIC.store(true, Ordering::SeqCst);
        let _ = app.emit("velo://window-fs-changed", true);

        if let Some(vp) = app.try_state::<crate::viewport::ViewportState>() {
            crate::viewport::fit_mini(app, &vp);
        }
        let app_delay = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            let app_inner = app_delay.clone();
            let _ = app_delay.run_on_main_thread(move || {
                if let Some(st) = app_inner.try_state::<HudState>() {
                    if st.in_window_fs.load(Ordering::SeqCst) {
                        if let Some(vp) = app_inner.try_state::<crate::viewport::ViewportState>() {
                            crate::viewport::fit_mini(&app_inner, &vp);
                        }
                    }
                }
            });
        });
        sync_stats_hud(app, state);
        let _ = main_win.set_focus();
    } else {
        if !state.in_window_fs.load(Ordering::SeqCst) {
            return Ok(());
        }
        hide_bottom_hud(app, state);
        hide_top_hud(app, state);
        state.in_window_fs.store(false, Ordering::SeqCst);
        IN_WINDOW_FS_ATOMIC.store(false, Ordering::SeqCst);
        let _ = app.emit("velo://window-fs-changed", false);
        sync_stats_hud(app, state);
    }

    Ok(())
}

pub fn apply_fullscreen(app: &AppHandle, state: &HudState, fullscreen: bool) -> Result<(), String> {
    let Some(main_win) = app.get_webview_window("main") else {
        return Err("主窗口不存在".to_string());
    };

    hide_ctx_menu(app, state);
    hide_bar_popover_inner(app, state);
    hide_close_dialog_inner(app, state);
    hide_auth_dialog_inner(app, state);

    if fullscreen {
        if state.in_fullscreen.load(Ordering::SeqCst) {
            return Ok(());
        }

        if state.in_window_fs.swap(false, Ordering::SeqCst) {
            IN_WINDOW_FS_ATOMIC.store(false, Ordering::SeqCst);
            let _ = app.emit("velo://window-fs-changed", false);
        }

        // 若从小窗直接切全屏：先退出小窗状态并保留原始大窗几何，以便退出全屏后恢复大窗
        let mut preserved_geom: Option<SavedGeometry> = None;
        if state.in_mini.load(Ordering::SeqCst) {
            hide_mini_hud(app, state);
            MINI_LOCK_ACTIVE.store(false, Ordering::SeqCst);
            if let Ok(cur_sz) = main_win.outer_size() {
                if cur_sz.width >= 260 && cur_sz.height >= 150 {
                    if let Ok(mut last) = state.last_mini_size.lock() {
                        *last = Some(cur_sz);
                    }
                }
            }
            let _ = main_win.set_always_on_top(false);
            let _ = main_win.set_min_size(Some(LogicalSize::new(860.0_f64, 520.0_f64)));
            state.in_mini.store(false, Ordering::SeqCst);
            IN_MINI_ATOMIC.store(false, Ordering::SeqCst);
            let _ = app.emit("velo://mini-changed", false);
            preserved_geom = state.saved_mini_geom.lock().ok().and_then(|mut g| g.take());
        }

        let geom = preserved_geom.unwrap_or_else(|| SavedGeometry {
            pos: main_win
                .outer_position()
                .unwrap_or(PhysicalPosition::new(100, 80)),
            size: main_win
                .outer_size()
                .unwrap_or(PhysicalSize::new(1240, 740)),
            was_maximized: main_win.is_maximized().unwrap_or(false),
        });
        if let Ok(mut g) = state.saved_geom.lock() {
            *g = Some(geom);
        }

        state.in_fullscreen.store(true, Ordering::SeqCst);
        hide_bottom_hud(app, state);
        hide_top_hud(app, state);
        let _ = app.emit("liveflow://fullscreen-changed", true);

        main_win
            .set_fullscreen(true)
            .map_err(|e| format!("进入全屏失败: {e}"))?;

        if let Some(vp) = app.try_state::<crate::viewport::ViewportState>() {
            crate::viewport::fit_fullscreen(app, &vp);
        }
        sync_stats_hud(app, state);
    } else {
        if !state.in_fullscreen.load(Ordering::SeqCst) {
            return Ok(());
        }
        hide_bottom_hud(app, state);
        hide_top_hud(app, state);

        main_win
            .set_fullscreen(false)
            .map_err(|e| format!("退出全屏失败: {e}"))?;

        let saved = state.saved_geom.lock().ok().and_then(|mut g| g.take());
        if let Some(geom) = saved {
            if geom.was_maximized {
                let _ = main_win.maximize();
            } else {
                let _ = main_win.set_size(geom.size);
                let _ = main_win.set_position(geom.pos);
            }
        }
        state.in_fullscreen.store(false, Ordering::SeqCst);
        let _ = app.emit("liveflow://fullscreen-changed", false);
        sync_stats_hud(app, state);
    }

    Ok(())
}

#[cfg(windows)]
pub fn start_input_watcher(app: &AppHandle, state: &HudState) {
    if state.watcher_started.swap(true, Ordering::SeqCst) {
        return;
    }
    let app_handle = app.clone();
    let in_fs = Arc::clone(&state.in_fullscreen);
    let in_win_fs = Arc::clone(&state.in_window_fs);
    let in_mini = Arc::clone(&state.in_mini);
    let mini_hud_shown = Arc::clone(&state.mini_hud_shown);
    let mini_hud_menu_open = Arc::clone(&state.mini_hud_menu_open);
    let bottom_shown = Arc::clone(&state.bottom_shown);
    let bottom_expanded = Arc::clone(&state.bottom_expanded);
    let top_shown = Arc::clone(&state.top_shown);
    let ctx_shown = Arc::clone(&state.ctx_menu_shown);
    let bar_pop_shown = Arc::clone(&state.bar_pop_shown);
    let bar_pop_is_volume = Arc::clone(&state.bar_pop_is_volume);
    let bar_pop_trigger_rect = Arc::clone(&state.bar_pop_trigger_rect);
    let stats_enabled = Arc::clone(&state.stats_enabled);
    let stats_shown = Arc::clone(&state.stats_shown);
    let close_dlg_shown = Arc::clone(&state.close_dialog_shown);
    let auth_dlg_shown = Arc::clone(&state.auth_dialog_shown);

    std::thread::spawn(move || {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
        };
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut was_fs = false;
        let mut bottom_left_at: Option<Instant> = None;
        let mut top_left_at: Option<Instant> = None;
        let mut mini_left_at: Option<Instant> = None;
        let mut bar_vol_left_at: Option<Instant> = None;
        let mut prev_lbtn = false;
        let mut prev_rbtn = false;
        let mut prev_esc = false;
        let mut last_vp_click: Option<(Instant, i32, i32)> = None;
        let mut last_toggle_at = Instant::now() - Duration::from_secs(2);
        let mut last_stats_anchor: Option<(i32, i32, i32, i32, bool, bool, bool)> = None;
        let mut tick: u32 = 0;

        loop {
            std::thread::sleep(Duration::from_millis(28));
            tick = tick.wrapping_add(1);

            let lbtn_down =
                unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            let rbtn_down =
                unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            let esc_down =
                unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 };

            let mut pt = POINT::default();
            let has_pt = unsafe { GetCursorPos(&mut pt).is_ok() };

            // 关闭询问弹窗显示中：拦截 ESC 关闭弹窗
            if close_dlg_shown.load(Ordering::SeqCst) {
                if esc_down && !prev_esc {
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_close_dialog_inner(&app_clone, &st);
                        }
                    });
                }
                prev_lbtn = lbtn_down;
                prev_rbtn = rbtn_down;
                prev_esc = esc_down;
                continue;
            }

            // 登录 / Cookie 鉴权弹窗显示中：仅在前台为本软件时按 ESC 关闭（切去浏览器按 ESC 不误关）
            if auth_dlg_shown.load(Ordering::SeqCst) {
                if esc_down && !prev_esc && is_app_or_mpv_foreground(&app_handle) {
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_auth_dialog_inner(&app_clone, &st);
                        }
                    });
                }
                prev_lbtn = lbtn_down;
                prev_rbtn = rbtn_down;
                prev_esc = esc_down;
                continue;
            }

            // 0. 右键视频画布 -> 弹出画质监控等上下文菜单（窗口/小窗/全屏通用）
            if !rbtn_down && prev_rbtn && has_pt {
                let on_vp = app_handle
                    .try_state::<crate::viewport::ViewportState>()
                    .map(|vp| crate::viewport::is_point_on_viewport(&vp, pt.x, pt.y))
                    .unwrap_or(false);
                if on_vp {
                    let cx = pt.x;
                    let cy = pt.y;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            show_ctx_menu(&app_clone, &st, cx, cy);
                        }
                    });
                }
            }
            prev_rbtn = rbtn_down;

            // 上下文菜单打开：点击菜单外或按 ESC 立即收起
            let menu_open = ctx_shown.load(Ordering::SeqCst);
            let mut dismissed_menu_on_lbtn = false;
            if menu_open {
                if lbtn_down && !prev_lbtn && has_pt {
                    let inside_menu = app_handle
                        .get_webview_window("ctx-menu")
                        .map(|w| is_point_inside_window(&w, pt.x, pt.y))
                        .unwrap_or(false);
                    if !inside_menu {
                        dismissed_menu_on_lbtn = true;
                        let app_clone = app_handle.clone();
                        let _ = app_handle.run_on_main_thread(move || {
                            if let Some(st) = app_clone.try_state::<HudState>() {
                                hide_ctx_menu(&app_clone, &st);
                            }
                        });
                    }
                } else if esc_down && !prev_esc {
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_ctx_menu(&app_clone, &st);
                        }
                    });
                    prev_esc = esc_down;
                    prev_lbtn = lbtn_down;
                    continue;
                }
            }

            // 底部控制栏向上弹层（线路/画质/补帧/比例/窄窗竖向音量条）自动收起控制
            if bar_pop_shown.load(Ordering::SeqCst) {
                let is_vol = bar_pop_is_volume.load(Ordering::SeqCst);
                let inside_pop = has_pt
                    && app_handle
                        .get_webview_window("bar-popover")
                        .map(|w| is_point_inside_window(&w, pt.x, pt.y))
                        .unwrap_or(false);
                let inside_trigger = has_pt
                    && bar_pop_trigger_rect
                        .lock()
                        .ok()
                        .and_then(|g| *g)
                        .map(|(l, t, r, b)| pt.x >= l - 6 && pt.x <= r + 6 && pt.y >= t - 14 && pt.y <= b + 6)
                        .unwrap_or(false);

                if is_vol {
                    if inside_pop || inside_trigger || lbtn_down {
                        bar_vol_left_at = None;
                    } else {
                        let left_since = bar_vol_left_at.get_or_insert_with(Instant::now);
                        if left_since.elapsed() >= Duration::from_millis(190) {
                            bar_vol_left_at = None;
                            let app_clone = app_handle.clone();
                            let _ = app_handle.run_on_main_thread(move || {
                                if let Some(st) = app_clone.try_state::<HudState>() {
                                    hide_bar_popover_inner(&app_clone, &st);
                                }
                            });
                        }
                    }
                } else {
                    bar_vol_left_at = None;
                    if lbtn_down && !prev_lbtn && has_pt && !inside_pop && !inside_trigger {
                        dismissed_menu_on_lbtn = true;
                        let app_clone = app_handle.clone();
                        let _ = app_handle.run_on_main_thread(move || {
                            if let Some(st) = app_clone.try_state::<HudState>() {
                                hide_bar_popover_inner(&app_clone, &st);
                            }
                        });
                    }
                }

                if esc_down && !prev_esc {
                    bar_vol_left_at = None;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_bar_popover_inner(&app_clone, &st);
                        }
                    });
                    prev_esc = esc_down;
                    prev_lbtn = lbtn_down;
                    continue;
                }
            } else {
                bar_vol_left_at = None;
            }

            // 1. OS 级精确双击视频画布检测（窗口/全屏切换；小窗双击恢复大窗）
            if lbtn_down && !prev_lbtn && !dismissed_menu_on_lbtn && has_pt {
                let on_vp = app_handle
                    .try_state::<crate::viewport::ViewportState>()
                    .map(|vp| crate::viewport::is_point_on_viewport(&vp, pt.x, pt.y))
                    .unwrap_or(false);
                if on_vp {
                    let now = Instant::now();
                    if let Some((prev_t, px, py)) = last_vp_click {
                        let dt = now.duration_since(prev_t);
                        if dt >= Duration::from_millis(35)
                            && dt <= Duration::from_millis(420)
                            && (pt.x - px).abs() <= 10
                            && (pt.y - py).abs() <= 10
                            && last_toggle_at.elapsed() >= Duration::from_millis(350)
                        {
                            last_vp_click = None;
                            last_toggle_at = now;
                            if in_mini.load(Ordering::SeqCst) {
                                let app_clone = app_handle.clone();
                                let _ = app_handle.run_on_main_thread(move || {
                                    if let Some(st) = app_clone.try_state::<HudState>() {
                                        let _ = apply_mini_mode(&app_clone, &st, false, false, false);
                                    }
                                });
                            } else {
                                let target_fs = !in_fs.load(Ordering::SeqCst);
                                let app_clone = app_handle.clone();
                                let _ = app_handle.run_on_main_thread(move || {
                                    if let Some(st) = app_clone.try_state::<HudState>() {
                                        let _ = apply_fullscreen(&app_clone, &st, target_fs);
                                    }
                                });
                            }
                        } else {
                            last_vp_click = Some((now, pt.x, pt.y));
                        }
                    } else {
                        last_vp_click = Some((now, pt.x, pt.y));
                    }
                } else {
                    last_vp_click = None;
                }
            }
            prev_lbtn = lbtn_down;

            // 2. 实时画质监控 HUD 跟随视频视口锚点（拖拽缩放中暂停搬运，释放后立即精准贴合）
            if tick % 3 == 0
                && !crate::viewport::is_sizing_active()
                && (stats_enabled.load(Ordering::SeqCst) || stats_shown.load(Ordering::SeqCst))
            {
                let active_fs = in_fs.load(Ordering::SeqCst);
                let active_fg = is_app_or_mpv_foreground(&app_handle);
                let minimized = app_handle
                    .get_webview_window("main")
                    .and_then(|w| w.is_minimized().ok())
                    .unwrap_or(false);
                let vp_rect = if minimized || !stats_enabled.load(Ordering::SeqCst) {
                    None
                } else {
                    app_handle
                        .try_state::<crate::viewport::ViewportState>()
                        .and_then(|vp| crate::viewport::get_viewport_screen_rect(&vp))
                };
                let next_anchor =
                    vp_rect.map(|(l, t, r, b)| (l, t, r, b, active_fs, active_fg, true));
                if next_anchor != last_stats_anchor {
                    last_stats_anchor = next_anchor;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            sync_stats_hud(&app_clone, &st);
                        }
                    });
                }
            }

            // 3. 小窗悬停控制层（拖拽缩放期间不弹出，释放后光标仍在小窗内才自然浮现）
            if in_mini.load(Ordering::SeqCst) {
                if has_pt && !menu_open && !crate::viewport::is_sizing_active() {
                    let minimized = app_handle
                        .get_webview_window("main")
                        .and_then(|w| w.is_minimized().ok())
                        .unwrap_or(false);
                    let m_shown = mini_hud_shown.load(Ordering::SeqCst);
                    let m_menu_open = mini_hud_menu_open.load(Ordering::SeqCst);

                    let on_mini = if minimized {
                        false
                    } else if m_shown {
                        app_handle
                            .get_webview_window("mini-hud")
                            .map(|w| is_point_inside_window(&w, pt.x, pt.y))
                            .unwrap_or(false)
                            || app_handle
                                .get_webview_window("main")
                                .map(|w| is_point_inside_window(&w, pt.x, pt.y))
                                .unwrap_or(false)
                    } else {
                        let on_vp = app_handle
                            .try_state::<crate::viewport::ViewportState>()
                            .map(|vp| crate::viewport::is_point_on_viewport(&vp, pt.x, pt.y))
                            .unwrap_or(false);
                        let on_main = app_handle
                            .get_webview_window("main")
                            .map(|w| crate::viewport::is_point_on_window_tree(&w, pt.x, pt.y))
                            .unwrap_or(false);
                        on_vp || on_main
                    };

                    if on_mini {
                        mini_left_at = None;
                        if !m_shown && !lbtn_down && !rbtn_down {
                            let app_clone = app_handle.clone();
                            let _ = app_handle.run_on_main_thread(move || {
                                if let Some(st) = app_clone.try_state::<HudState>() {
                                    if st.in_mini.load(Ordering::SeqCst) {
                                        layout_mini_hud(&app_clone, &st, true);
                                    }
                                }
                            });
                        }
                    } else if m_shown {
                        let delay = if m_menu_open {
                            Duration::from_millis(450)
                        } else {
                            Duration::from_millis(200)
                        };
                        let left_since = mini_left_at.get_or_insert_with(Instant::now);
                        if left_since.elapsed() >= delay {
                            mini_left_at = None;
                            let app_clone = app_handle.clone();
                            let _ = app_handle.run_on_main_thread(move || {
                                if let Some(st) = app_clone.try_state::<HudState>() {
                                    hide_mini_hud(&app_clone, &st);
                                }
                            });
                        }
                    }
                }
                prev_esc = esc_down;
                continue;
            } else {
                mini_left_at = None;
            }

            let active_fs = in_fs.load(Ordering::SeqCst);
            let active_win_fs = in_win_fs.load(Ordering::SeqCst);
            if !active_fs && !active_win_fs {
                was_fs = false;
                bottom_left_at = None;
                top_left_at = None;
                prev_esc = esc_down;
                continue;
            }
            if !was_fs {
                was_fs = true;
                prev_esc = esc_down;
            }

            // 4. 全屏 / 窗口全屏按 ESC 立即退出
            if esc_down && !prev_esc && last_toggle_at.elapsed() >= Duration::from_millis(300) {
                last_toggle_at = Instant::now();
                let app_clone = app_handle.clone();
                let _ = app_handle.run_on_main_thread(move || {
                    if let Some(st) = app_clone.try_state::<HudState>() {
                        if st.in_fullscreen.load(Ordering::SeqCst) {
                            let _ = apply_fullscreen(&app_clone, &st, false);
                        } else if st.in_window_fs.load(Ordering::SeqCst) {
                            let _ = apply_window_fullscreen(&app_clone, &st, false);
                        }
                    }
                });
                prev_esc = esc_down;
                continue;
            }
            prev_esc = esc_down;

            if !has_pt || crate::viewport::is_sizing_active() {
                continue;
            }

            // 5. OS 全屏 / 窗口全屏 统一上下边缘悬停控制条显隐
            let Some(st_ref) = app_handle.try_state::<HudState>() else {
                continue;
            };
            let Some((ax, ay, aw, ah, scale)) = get_hud_anchor_rect(&app_handle, &st_ref) else {
                continue;
            };
            let area_left = ax;
            let area_right = ax + aw;
            let area_top = ay;
            let area_bottom = ay + ah;

            // 窗口全屏下若主窗已最小化或光标不在当前窗口可见区域内（例如被其他窗口盖住），不弹出 HUD
            let pointer_in_x = pt.x >= area_left && pt.x <= area_right;
            let pointer_in_y = pt.y >= area_top && pt.y <= area_bottom;
            let pointer_exposed = if active_win_fs {
                let minimized = app_handle
                    .get_webview_window("main")
                    .and_then(|w| w.is_minimized().ok())
                    .unwrap_or(false);
                if minimized || !pointer_in_x || !pointer_in_y {
                    false
                } else {
                    let on_vp = app_handle
                        .try_state::<crate::viewport::ViewportState>()
                        .map(|vp| crate::viewport::is_point_on_viewport(&vp, pt.x, pt.y))
                        .unwrap_or(false);
                    let on_hud = app_handle
                        .get_webview_window("hud")
                        .map(|w| crate::viewport::is_point_on_window_tree(&w, pt.x, pt.y))
                        .unwrap_or(false);
                    let on_top = app_handle
                        .get_webview_window("hud-top")
                        .map(|w| crate::viewport::is_point_on_window_tree(&w, pt.x, pt.y))
                        .unwrap_or(false);
                    let on_main = app_handle
                        .get_webview_window("main")
                        .map(|w| crate::viewport::is_point_on_window_tree(&w, pt.x, pt.y))
                        .unwrap_or(false);
                    on_vp || on_hud || on_top || on_main
                }
            } else {
                pointer_in_x && pointer_in_y
            };

            let b_shown = bottom_shown.load(Ordering::SeqCst);
            let b_exp = bottom_expanded.load(Ordering::SeqCst);
            let trigger_bottom = area_bottom - (64.0 * scale) as i32;
            let keep_bottom_px = if b_exp { 395.0 } else { 130.0 };
            let keep_bottom = area_bottom - (keep_bottom_px * scale) as i32;

            if !b_shown {
                if pointer_exposed && pt.y >= trigger_bottom && !lbtn_down && !rbtn_down {
                    bottom_left_at = None;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            if st.in_fullscreen.load(Ordering::SeqCst)
                                || st.in_window_fs.load(Ordering::SeqCst)
                            {
                                layout_bottom_hud(&app_clone, &st, true);
                            }
                        }
                    });
                }
            } else if pointer_exposed && pt.y >= keep_bottom {
                bottom_left_at = None;
            } else {
                let left_since = bottom_left_at.get_or_insert_with(Instant::now);
                if left_since.elapsed() >= Duration::from_millis(240) {
                    bottom_left_at = None;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_bottom_hud(&app_clone, &st);
                        }
                    });
                }
            }

            let t_shown = top_shown.load(Ordering::SeqCst);
            let trigger_top = area_top + (44.0 * scale) as i32;
            let keep_top = area_top + (82.0 * scale) as i32;
            if !t_shown {
                if pointer_exposed && pt.y <= trigger_top && !lbtn_down && !rbtn_down {
                    top_left_at = None;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            if st.in_fullscreen.load(Ordering::SeqCst)
                                || st.in_window_fs.load(Ordering::SeqCst)
                            {
                                show_top_hud(&app_clone, &st);
                            }
                        }
                    });
                }
            } else if pointer_exposed && pt.y <= keep_top {
                top_left_at = None;
            } else {
                let left_since = top_left_at.get_or_insert_with(Instant::now);
                if left_since.elapsed() >= Duration::from_millis(220) {
                    top_left_at = None;
                    let app_clone = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        if let Some(st) = app_clone.try_state::<HudState>() {
                            hide_top_hud(&app_clone, &st);
                        }
                    });
                }
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start_input_watcher(_app: &AppHandle, _state: &HudState) {}

#[tauri::command]
pub async fn set_hud_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            if visible {
                layout_bottom_hud(&app_clone, &st, true);
            } else {
                hide_bottom_hud(&app_clone, &st);
                hide_top_hud(&app_clone, &st);
            }
        }
    })
    .map_err(|e| format!("更新 HUD 显隐失败: {e}"))
}

#[tauri::command]
pub async fn set_hud_expanded(app: AppHandle, expanded: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            st.bottom_expanded.store(expanded, Ordering::SeqCst);
            if st.bottom_shown.load(Ordering::SeqCst) {
                layout_bottom_hud(&app_clone, &st, true);
            }
        }
    })
    .map_err(|e| format!("调整 HUD 高度失败: {e}"))
}

#[tauri::command]
pub async fn set_app_fullscreen(app: AppHandle, fullscreen: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            let _ = apply_fullscreen(&app_clone, &st, fullscreen);
        }
    })
    .map_err(|e| format!("调度全屏切换失败: {e}"))
}

#[tauri::command]
pub async fn set_window_fullscreen(app: AppHandle, enabled: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            let _ = apply_window_fullscreen(&app_clone, &st, enabled);
        }
    })
    .map_err(|e| format!("切换窗口全屏失败: {e}"))
}

#[tauri::command]
pub async fn get_window_fullscreen(state: tauri::State<'_, HudState>) -> Result<bool, String> {
    Ok(state.in_window_fs.load(Ordering::SeqCst))
}

#[tauri::command]
pub async fn start_main_drag(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_top_hud(&app_clone, &st);
            hide_bottom_hud(&app_clone, &st);
        }
        if let Some(main_win) = app_clone.get_webview_window("main") {
            trigger_win32_nc_drag(&main_win, 2);
        }
    })
    .map_err(|e| format!("拖动主窗口失败: {e}"))
}

#[tauri::command]
pub async fn set_mini_mode(
    app: AppHandle,
    mini: bool,
    always_on_top: bool,
    lock_aspect: Option<bool>,
) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            let lock = lock_aspect.unwrap_or_else(|| st.mini_lock_aspect.load(Ordering::SeqCst));
            let _ = apply_mini_mode(&app_clone, &st, mini, always_on_top, lock);
        }
    })
    .map_err(|e| format!("切换小窗模式失败: {e}"))
}

#[tauri::command]
pub async fn set_mini_lock_aspect(app: AppHandle, locked: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            st.mini_lock_aspect.store(locked, Ordering::SeqCst);
            let active_mini = st.in_mini.load(Ordering::SeqCst);
            MINI_LOCK_ACTIVE.store(active_mini && locked, Ordering::SeqCst);
            if active_mini && locked {
                snap_mini_to_aspect(&app_clone);
                if st.mini_hud_shown.load(Ordering::SeqCst) {
                    layout_mini_hud(&app_clone, &st, true);
                }
            }
            let _ = app_clone.emit("velo://mini-lock-aspect-changed", locked);
        }
    })
    .map_err(|e| format!("切换小窗锁纵横比失败: {e}"))
}

#[tauri::command]
pub async fn get_mini_lock_aspect(state: tauri::State<'_, HudState>) -> Result<bool, String> {
    Ok(state.mini_lock_aspect.load(Ordering::SeqCst))
}

#[tauri::command]
pub async fn set_video_aspect(app: AppHandle, width: u32, height: u32) -> Result<(), String> {
    if width < 64 || height < 64 {
        return Ok(());
    }
    let next = (width as f64 / height as f64).clamp(0.5, 3.5);
    let prev = current_video_aspect();
    MINI_ASPECT_BITS.store(next.to_bits(), Ordering::SeqCst);
    if (next - prev).abs() > 0.025 {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(st) = app_clone.try_state::<HudState>() {
                if st.in_mini.load(Ordering::SeqCst) && st.mini_lock_aspect.load(Ordering::SeqCst) {
                    snap_mini_to_aspect(&app_clone);
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn set_mini_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            st.mini_pinned.store(pinned, Ordering::SeqCst);
            if st.in_mini.load(Ordering::SeqCst) {
                if let Some(main_win) = app_clone.get_webview_window("main") {
                    let _ = main_win.set_always_on_top(pinned);
                }
                // 切换小窗置顶时同步 stats-hud 层级，并将 mini-hud 提回最顶层
                if st.stats_enabled.load(Ordering::SeqCst) {
                    sync_stats_hud(&app_clone, &st);
                }
                #[cfg(windows)]
                {
                    if st.mini_hud_shown.load(Ordering::SeqCst) {
                        if let Some(mh) = app_clone.get_webview_window("mini-hud") {
                            let _ = mh.set_always_on_top(true);
                            bring_topmost(&mh);
                        }
                    }
                }
            }
            let _ = app_clone.emit("velo://mini-pinned-changed", pinned);
        }
    })
    .map_err(|e| format!("切换小窗置顶失败: {e}"))
}

#[tauri::command]
pub async fn get_mini_pinned(state: tauri::State<'_, HudState>) -> Result<bool, String> {
    Ok(state.mini_pinned.load(Ordering::SeqCst))
}

#[tauri::command]
pub async fn set_mini_hud_menu_open(
    state: tauri::State<'_, HudState>,
    open: bool,
) -> Result<(), String> {
    state.mini_hud_menu_open.store(open, Ordering::SeqCst);
    Ok(())
}

#[cfg(windows)]
fn trigger_win32_nc_drag(win: &tauri::WebviewWindow, ht_code: usize) {
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SetForegroundWindow, WM_NCLBUTTONDOWN,
    };
    if let Ok(wh) = win.window_handle() {
        if let RawWindowHandle::Win32(h) = wh.as_raw() {
            unsafe {
                let hwnd = HWND(h.hwnd.get() as *mut c_void);
                let _ = SetForegroundWindow(hwnd);
                let _ = ReleaseCapture();
                let _ = PostMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(ht_code), LPARAM(0));
            }
        }
    }
}

#[cfg(not(windows))]
fn trigger_win32_nc_drag(_win: &tauri::WebviewWindow, _ht_code: usize) {}

#[tauri::command]
pub async fn start_mini_drag(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_mini_hud(&app_clone, &st);
        }
        if let Some(main_win) = app_clone.get_webview_window("main") {
            // HTCAPTION = 2
            trigger_win32_nc_drag(&main_win, 2);
        }
    })
    .map_err(|e| format!("拖动小窗失败: {e}"))
}

#[tauri::command]
pub async fn start_mini_resize(app: AppHandle, direction: String) -> Result<(), String> {
    // Win32 WM_NCHITTEST 缩放常量
    let ht_code: usize = match direction.as_str() {
        "w" => 10,  // HTLEFT
        "e" => 11,  // HTRIGHT
        "n" => 12,  // HTTOP
        "nw" => 13, // HTTOPLEFT
        "ne" => 14, // HTTOPRIGHT
        "s" => 15,  // HTBOTTOM
        "sw" => 16, // HTBOTTOMLEFT
        "se" => 17, // HTBOTTOMRIGHT
        _ => 17,
    };
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_mini_hud(&app_clone, &st);
        }
        if let Some(main_win) = app_clone.get_webview_window("main") {
            trigger_win32_nc_drag(&main_win, ht_code);
        }
    })
    .map_err(|e| format!("缩放小窗失败: {e}"))
}

#[tauri::command]
pub async fn show_close_dialog(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            show_close_dialog_inner(&app_clone, &st);
        }
    })
    .map_err(|e| format!("弹出关闭确认框失败: {e}"))
}

#[tauri::command]
pub async fn hide_close_dialog(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_close_dialog_inner(&app_clone, &st);
        }
    })
    .map_err(|e| format!("隐藏关闭确认框失败: {e}"))
}

#[tauri::command]
pub async fn show_auth_dialog(
    app: AppHandle,
    platform: String,
    quality_code: String,
    quality_label: String,
) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            show_auth_dialog_inner(&app_clone, &st, &platform, &quality_code, &quality_label);
        }
    })
    .map_err(|e| format!("弹出画质解锁窗口失败: {e}"))
}

#[tauri::command]
pub async fn hide_auth_dialog(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_auth_dialog_inner(&app_clone, &st);
        }
    })
    .map_err(|e| format!("隐藏画质解锁窗口失败: {e}"))
}

#[tauri::command]
pub async fn get_auth_dialog_payload(state: tauri::State<'_, HudState>) -> Result<String, String> {
    Ok(state
        .auth_dialog_payload
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "{}".to_string()))
}

#[tauri::command]
pub async fn show_context_menu(app: AppHandle, x: i32, y: i32) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            show_ctx_menu(&app_clone, &st, x, y);
        }
    })
    .map_err(|e| format!("弹出右键菜单失败: {e}"))
}

#[tauri::command]
pub async fn hide_context_menu(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_ctx_menu(&app_clone, &st);
        }
    })
    .map_err(|e| format!("隐藏右键菜单失败: {e}"))
}

#[tauri::command]
pub async fn show_bar_popover(
    app: AppHandle,
    kind: String,
    anchor_x: i32,
    anchor_y: i32,
    width: f64,
    height: f64,
    trigger_rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            show_bar_popover_inner(
                &app_clone,
                &st,
                &kind,
                anchor_x,
                anchor_y,
                width,
                height,
                trigger_rect,
            );
        }
    })
    .map_err(|e| format!("弹出底部菜单失败: {e}"))
}

#[tauri::command]
pub async fn hide_bar_popover(app: AppHandle) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_bar_popover_inner(&app_clone, &st);
        }
    })
    .map_err(|e| format!("隐藏底部菜单失败: {e}"))
}

#[tauri::command]
pub async fn resize_bar_popover(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            resize_bar_popover_inner(&app_clone, &st, width, height);
        }
    })
    .map_err(|e| format!("调整底部菜单尺寸失败: {e}"))
}

#[tauri::command]
pub async fn get_bar_popover_kind(state: tauri::State<'_, HudState>) -> Result<String, String> {
    Ok(state
        .bar_pop_kind
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "quality".to_string()))
}

#[tauri::command]
pub async fn set_stats_monitor_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let app_clone = app.clone();
    app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            st.stats_enabled.store(visible, Ordering::SeqCst);
            sync_stats_hud(&app_clone, &st);
            let _ = app_clone.emit("velo://stats-visible-changed", visible);
        }
    })
    .map_err(|e| format!("切换画质监控失败: {e}"))
}

#[tauri::command]
pub async fn get_stats_monitor_visible(state: tauri::State<'_, HudState>) -> Result<bool, String> {
    Ok(state.stats_enabled.load(Ordering::SeqCst))
}

#[tauri::command]
pub async fn dispatch_player_action(app: AppHandle, action: String) -> Result<(), String> {
    app.emit("velo://player-action", action)
        .map_err(|e| format!("分发播放器指令失败: {e}"))
}

#[tauri::command]
pub async fn broadcast_theme(app: AppHandle, theme: String) -> Result<(), String> {
    app.emit("velo://theme-changed", theme)
        .map_err(|e| format!("同步主题失败: {e}"))
}

#[tauri::command]
pub async fn minimize_main_app(app: AppHandle) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(st) = app_clone.try_state::<HudState>() {
            hide_ctx_menu(&app_clone, &st);
            hide_bar_popover_inner(&app_clone, &st);
            hide_close_dialog_inner(&app_clone, &st);
            hide_auth_dialog_inner(&app_clone, &st);
            hide_mini_hud(&app_clone, &st);
            if st.in_fullscreen.load(Ordering::SeqCst) {
                let _ = apply_fullscreen(&app_clone, &st, false);
            }
        }
        if let Some(main) = app_clone.get_webview_window("main") {
            let _ = main.minimize();
        }
    });
}

#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("仅支持打开 http/https 外部链接".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("打开外部链接失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_in_explorer(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("路径为空".to_string());
    }
    let p = std::path::PathBuf::from(trimmed);
    #[cfg(windows)]
    {
        if p.is_file() {
            let arg = format!("/select,{}", p.display());
            std::process::Command::new("explorer")
                .arg(arg)
                .spawn()
                .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        } else if p.is_dir() {
            std::process::Command::new("explorer")
                .arg(&p)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
        } else if p.extension().is_some() {
            // 若传入的是文件路径但尚未落盘，绝不误建同名文件夹，而是打开其父目录
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
                std::process::Command::new("explorer")
                    .arg(parent)
                    .spawn()
                    .map_err(|e| format!("打开目录失败: {e}"))?;
            }
        } else {
            let _ = std::fs::create_dir_all(&p);
            std::process::Command::new("explorer")
                .arg(&p)
                .spawn()
                .map_err(|e| format!("打开目录失败: {e}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn close_app(app: AppHandle) {
    if let Some(engine) = app.try_state::<crate::backend::EmbeddedBackendState>() {
        engine.shutdown();
    }
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        for label in [
            "hud",
            "hud-top",
            "ctx-menu",
            "stats-hud",
            "mini-hud",
            "close-dialog",
            "bar-popover",
            "auth-dialog",
            "main",
        ] {
            if let Some(w) = app_clone.get_webview_window(label) {
                let _ = w.destroy();
            }
        }
        app_clone.exit(0);
    });
}

#[cfg(all(test, windows))]
mod win32_overlay_tests {
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetForegroundWindow, GetWindowLongPtrW, IsWindowVisible,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_HWNDPARENT, GWL_EXSTYLE, HWND_TOP,
        SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
        WINDOW_EX_STYLE, WS_EX_TOPMOST, WS_POPUP,
    };

    #[test]
    fn verify_owned_overlay_show_hide_and_zorder() {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap();
            let owner = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("VeloTestOwner"),
                WS_POPUP,
                100,
                100,
                400,
                300,
                None,
                None,
                hinst,
                None,
            )
            .expect("create owner window");
            let overlay = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("VeloTestOverlay"),
                WS_POPUP,
                120,
                120,
                200,
                150,
                None,
                None,
                hinst,
                None,
            )
            .expect("create overlay window");
            let other_app = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("VeloTestOtherApp"),
                WS_POPUP,
                100,
                100,
                400,
                300,
                None,
                None,
                hinst,
                None,
            )
            .expect("create other app window");

            let _ = ShowWindow(owner, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(other_app, SW_SHOWNOACTIVATE);
            let fg_before = GetForegroundWindow();

            // 1. 绑定 Owner 并以非置顶 + 无焦点 + SWP_NOOWNERZORDER 显示 overlay（绝不影响 owner 状态）
            let _ = SetWindowLongPtrW(overlay, GWLP_HWNDPARENT, owner.0 as isize);
            let _ = SetWindowPos(
                overlay,
                HWND_TOP,
                120,
                120,
                200,
                150,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );

            assert!(IsWindowVisible(overlay).as_bool(), "overlay 应该可见");
            assert!(IsWindowVisible(owner).as_bool(), "owner 仍应保持可见，绝不被隐藏或最小化");
            assert_ne!(
                GetForegroundWindow(),
                overlay,
                "无焦点显示不应抢占前台键盘焦点"
            );
            let _ = fg_before;
            let ex_style = GetWindowLongPtrW(overlay, GWL_EXSTYLE) as u32;
            assert_eq!(
                ex_style & WS_EX_TOPMOST.0,
                0,
                "非全屏/非置顶小窗下 overlay 不应带有 WS_EX_TOPMOST"
            );
            assert_eq!(
                GetWindowLongPtrW(overlay, GWLP_HWNDPARENT),
                owner.0 as isize,
                "overlay 的 Owner 应绑定为主窗口"
            );

            // 2. 验证隐藏必定生效（对应按 I / 点 X / 退出直播间）
            let _ = ShowWindow(overlay, SW_HIDE);
            assert!(
                !IsWindowVisible(overlay).as_bool(),
                "ShowWindow(SW_HIDE) 后 overlay 必须彻底隐藏"
            );

            // 3. 再次显示再隐藏（模拟连续按 I 开关两次）
            let _ = ShowWindow(overlay, SW_SHOWNOACTIVATE);
            assert!(IsWindowVisible(overlay).as_bool(), "二次打开应可见");
            let _ = ShowWindow(overlay, SW_HIDE);
            assert!(!IsWindowVisible(overlay).as_bool(), "二次关闭必须隐藏");

            let _ = DestroyWindow(overlay);
            let _ = DestroyWindow(other_app);
            let _ = DestroyWindow(owner);
        }
    }
}
