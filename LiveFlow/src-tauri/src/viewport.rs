//! Win32 原生子窗口托管层（流帧 Velo）：
//! - 创建暗色 Win32 子窗口供跨进程 mpv.exe --wid=<hwnd> 嵌入渲染；
//! - 拖拽缩放期间（WM_ENTERSIZEMOVE..WM_EXITSIZEMOVE）由主窗口 WndProc 彻底屏蔽高频 WebView2/MPV 重排，
//!   松手瞬间单次精准落位，彻底根除高回报率鼠标与高 GPU 负载下的缩放卡顿；
//! - 统一支持 OS 全屏、窗口全屏与小窗模式的精确贴合与 OS 级点击检测。

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, Once, OnceLock};
use std::time::Instant;
use tauri::{AppHandle, Manager};

static VIEWPORT_CHILD_HWND: AtomicIsize = AtomicIsize::new(0);
static IS_SIZING: AtomicBool = AtomicBool::new(false);
static LAST_GRANDCHILD_SYNC_MS: AtomicU64 = AtomicU64::new(0);
static VP_MONO_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_BOUNDS: Mutex<Option<(i32, i32, i32, i32, bool)>> = Mutex::new(None);

fn vp_now_ms() -> u64 {
    VP_MONO_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn set_sizing_active(active: bool) {
    IS_SIZING.store(active, Ordering::SeqCst);
}

pub fn is_sizing_active() -> bool {
    IS_SIZING.load(Ordering::Relaxed)
}

pub struct ViewportState {
    child_hwnd: AtomicIsize,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            child_hwnd: AtomicIsize::new(0),
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use core::ffi::c_void;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::core::w;
    use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, EnumChildWindows, GetClientRect, GetWindowRect, IsChild,
        IsWindowVisible, RegisterClassW, SetWindowPos, ShowWindow, WindowFromPoint, HWND_TOP,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE, WM_SIZE, WNDCLASSW, WNDCLASS_STYLES, WS_CHILD,
        WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    };

    static REGISTER_ONCE: Once = Once::new();

    #[repr(C)]
    struct SizePayload {
        w: i32,
        h: i32,
    }

    unsafe extern "system" fn resize_grandchild_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let payload = &*(lparam.0 as *const SizePayload);
        if payload.w > 0 && payload.h > 0 {
            let _ = SetWindowPos(
                child,
                None,
                0,
                0,
                payload.w,
                payload.h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
            );
        }
        BOOL(1)
    }

    /// 跨进程 mpv.exe D3D11 SwapChain ResizeBuffers 通过 SWP_ASYNCWINDOWPOS 异步投递，
    /// 拖拽期间按 ~50ms 节流同步，兼顾实时画面跟随与主线程零阻塞；松手时 force=true 精准落位。
    pub unsafe fn sync_grandchildren(host: HWND, w: i32, h: i32, force: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        if IS_SIZING.load(Ordering::Relaxed) && !force {
            let now = vp_now_ms();
            let prev = LAST_GRANDCHILD_SYNC_MS.load(Ordering::Relaxed);
            if now.saturating_sub(prev) < 50 {
                return;
            }
            LAST_GRANDCHILD_SYNC_MS.store(now, Ordering::Relaxed);
        }
        let payload = SizePayload { w, h };
        let _ = EnumChildWindows(
            host,
            Some(resize_grandchild_cb),
            LPARAM(&payload as *const SizePayload as isize),
        );
    }

    unsafe extern "system" fn host_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_SIZE {
            let mut rc = RECT::default();
            if GetClientRect(hwnd, &mut rc).is_ok() {
                sync_grandchildren(hwnd, rc.right - rc.left, rc.bottom - rc.top, false);
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    /// 必须在主 UI 线程调用：本进程宿主微秒级即时贴合，零多余 Z-order/ShowWindow 刷新。
    pub unsafe fn apply_bounds_direct(
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        visible: bool,
        force_grandchild: bool,
    ) {
        let raw = VIEWPORT_CHILD_HWND.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let next = (x, y, width, height, visible);
        if !force_grandchild {
            if let Ok(guard) = LAST_BOUNDS.lock() {
                if *guard == Some(next) {
                    return;
                }
            }
        }
        if let Ok(mut guard) = LAST_BOUNDS.lock() {
            *guard = Some(next);
        }

        let child = HWND(raw as *mut c_void);
        if !visible || width <= 4 || height <= 4 {
            if IsWindowVisible(child).as_bool() {
                let _ = ShowWindow(child, SW_HIDE);
            }
            return;
        }

        let was_visible = IsWindowVisible(child).as_bool();
        if was_visible {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(child, None, x, y, width, height, flags);
        } else {
            let _ = SetWindowPos(
                child,
                HWND_TOP,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
        }

        if !was_visible || force_grandchild {
            sync_grandchildren(child, width, height, true);
        } else if IS_SIZING.load(Ordering::Relaxed) {
            sync_grandchildren(child, width, height, false);
        }
    }

    pub fn fit_mini_direct_hwnd(main_hwnd_raw: isize, force_grandchild: bool) {
        if main_hwnd_raw == 0 || VIEWPORT_CHILD_HWND.load(Ordering::Relaxed) == 0 {
            return;
        }
        unsafe {
            let mut rc = RECT::default();
            if GetClientRect(HWND(main_hwnd_raw as *mut c_void), &mut rc).is_ok() {
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                if w > 16 && h > 16 {
                    apply_bounds_direct(0, 0, w, h, true, force_grandchild);
                }
            }
        }
    }

    pub fn flush_grandchild_size() {
        let raw = VIEWPORT_CHILD_HWND.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        unsafe {
            let host = HWND(raw as *mut c_void);
            if !IsWindowVisible(host).as_bool() {
                return;
            }
            let mut rc = RECT::default();
            if GetClientRect(host, &mut rc).is_ok() {
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                if w > 8 && h > 8 {
                    sync_grandchildren(host, w, h, true);
                }
            }
        }
    }

    pub fn is_point_on_viewport(state: &ViewportState, x: i32, y: i32) -> bool {
        let raw = state.child_hwnd.load(Ordering::SeqCst);
        if raw == 0 {
            return false;
        }
        unsafe {
            let host = HWND(raw as *mut c_void);
            if !IsWindowVisible(host).as_bool() {
                return false;
            }
            let hit = WindowFromPoint(POINT { x, y });
            if hit.0.is_null() {
                return false;
            }
            hit == host || IsChild(host, hit).as_bool()
        }
    }

    pub fn is_point_on_window_tree(win: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
        if let Ok(wh) = win.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                unsafe {
                    let root = HWND(h.hwnd.get() as *mut c_void);
                    if !IsWindowVisible(root).as_bool() {
                        return false;
                    }
                    let hit = WindowFromPoint(POINT { x, y });
                    if hit.0.is_null() {
                        return false;
                    }
                    return hit == root || IsChild(root, hit).as_bool();
                }
            }
        }
        false
    }

    pub fn get_viewport_screen_rect(state: &ViewportState) -> Option<(i32, i32, i32, i32)> {
        let raw = state.child_hwnd.load(Ordering::SeqCst);
        if raw == 0 {
            return None;
        }
        unsafe {
            let host = HWND(raw as *mut c_void);
            if !IsWindowVisible(host).as_bool() {
                return None;
            }
            let mut rc = RECT::default();
            if GetWindowRect(host, &mut rc).is_ok()
                && (rc.right - rc.left) > 20
                && (rc.bottom - rc.top) > 20
            {
                Some((rc.left, rc.top, rc.right, rc.bottom))
            } else {
                None
            }
        }
    }

    pub fn ensure_child_hwnd(app: &AppHandle, state: &ViewportState) -> Result<i64, String> {
        let existing = state.child_hwnd.load(Ordering::SeqCst);
        if existing != 0 {
            return Ok(existing as i64);
        }

        let main_win = app
            .get_webview_window("main")
            .ok_or_else(|| "主窗口 main 不存在".to_string())?;

        let raw_parent = match main_win
            .window_handle()
            .map_err(|e| format!("获取主窗口句柄失败: {e}"))?
            .as_raw()
        {
            RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => return Err("当前仅支持 Windows Win32 句柄嵌入".to_string()),
        };

        let (tx, rx) = mpsc::channel::<Result<isize, String>>();
        let app_clone = app.clone();
        app_clone
            .run_on_main_thread(move || {
                let res = unsafe {
                    let hmodule = GetModuleHandleW(None).unwrap_or_default();
                    let class_name = w!("VeloMpvHostClass");
                    REGISTER_ONCE.call_once(|| {
                        let wc = WNDCLASSW {
                            style: WNDCLASS_STYLES(0),
                            lpfnWndProc: Some(host_wnd_proc),
                            hInstance: hmodule.into(),
                            hbrBackground: CreateSolidBrush(COLORREF(0x000E0A09)),
                            lpszClassName: class_name,
                            ..Default::default()
                        };
                        let _ = RegisterClassW(&wc);
                    });

                    let parent = HWND(raw_parent as *mut c_void);
                    match CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        class_name,
                        w!("VeloMpvViewport"),
                        WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                        0,
                        0,
                        16,
                        16,
                        parent,
                        None,
                        hmodule,
                        None,
                    ) {
                        Ok(child) => Ok(child.0 as isize),
                        Err(e) => Err(format!("创建 Win32 子窗口失败: {e}")),
                    }
                };
                let _ = tx.send(res);
            })
            .map_err(|e| format!("调度主线程失败: {e}"))?;

        let hwnd_val = rx
            .recv()
            .map_err(|e| format!("等待子窗口创建失败: {e}"))??;
        state.child_hwnd.store(hwnd_val, Ordering::SeqCst);
        VIEWPORT_CHILD_HWND.store(hwnd_val, Ordering::SeqCst);
        Ok(hwnd_val as i64)
    }

    pub fn update_bounds(
        app: &AppHandle,
        state: &ViewportState,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        visible: bool,
    ) -> Result<(), String> {
        let raw = state.child_hwnd.load(Ordering::SeqCst);
        if raw == 0 {
            return Ok(());
        }
        if let Ok(guard) = LAST_BOUNDS.lock() {
            if *guard == Some((x, y, width, height, visible)) {
                return Ok(());
            }
        }
        let app_clone = app.clone();
        app_clone
            .run_on_main_thread(move || unsafe {
                apply_bounds_direct(x, y, width, height, visible, false);
            })
            .map_err(|e| format!("更新视口坐标失败: {e}"))
    }

    pub fn fit_fullscreen_viewport(app: &AppHandle, state: &ViewportState) {
        let raw = state.child_hwnd.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let Some(main_win) = app.get_webview_window("main") else {
            return;
        };
        let Ok(Some(mon)) = main_win.current_monitor() else {
            return;
        };
        let mon_size = mon.size();
        let w = mon_size.width as i32;
        let h = mon_size.height as i32;
        let app_clone = app.clone();
        let _ = app_clone.run_on_main_thread(move || unsafe {
            apply_bounds_direct(0, 0, w, h, true, true);
        });
    }

    pub fn fit_mini_viewport(app: &AppHandle, state: &ViewportState) {
        let raw = state.child_hwnd.load(Ordering::SeqCst);
        if raw == 0 {
            return;
        }
        let Some(main_win) = app.get_webview_window("main") else {
            return;
        };
        if let Ok(wh) = main_win.window_handle() {
            if let RawWindowHandle::Win32(handle) = wh.as_raw() {
                let raw_main = handle.hwnd.get() as isize;
                let app_clone = app.clone();
                let _ = app_clone.run_on_main_thread(move || {
                    fit_mini_direct_hwnd(raw_main, true);
                });
                return;
            }
        }
        if let Ok(inner) = main_win.inner_size() {
            let w = inner.width as i32;
            let h = inner.height as i32;
            if w > 16 && h > 16 {
                let app_clone = app.clone();
                let _ = app_clone.run_on_main_thread(move || unsafe {
                    apply_bounds_direct(0, 0, w, h, true, true);
                });
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;
    pub fn fit_mini_direct_hwnd(_main_hwnd_raw: isize, _force_grandchild: bool) {}
    pub fn flush_grandchild_size() {}
    pub fn is_point_on_viewport(_state: &ViewportState, _x: i32, _y: i32) -> bool {
        false
    }
    pub fn is_point_on_window_tree(_win: &tauri::WebviewWindow, _x: i32, _y: i32) -> bool {
        false
    }
    pub fn get_viewport_screen_rect(_state: &ViewportState) -> Option<(i32, i32, i32, i32)> {
        None
    }
    pub fn ensure_child_hwnd(_app: &AppHandle, _state: &ViewportState) -> Result<i64, String> {
        Ok(0)
    }
    pub fn update_bounds(
        _app: &AppHandle,
        _state: &ViewportState,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
        _visible: bool,
    ) -> Result<(), String> {
        Ok(())
    }
    pub fn fit_fullscreen_viewport(_app: &AppHandle, _state: &ViewportState) {}
    pub fn fit_mini_viewport(_app: &AppHandle, _state: &ViewportState) {}
}

pub fn fit_mini_direct_hwnd(main_hwnd_raw: isize, force_grandchild: bool) {
    win::fit_mini_direct_hwnd(main_hwnd_raw, force_grandchild);
}

pub fn flush_grandchild_size() {
    win::flush_grandchild_size();
}

pub fn is_point_on_viewport(state: &ViewportState, x: i32, y: i32) -> bool {
    win::is_point_on_viewport(state, x, y)
}

pub fn is_point_on_window_tree(win_ref: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
    win::is_point_on_window_tree(win_ref, x, y)
}

pub fn get_viewport_screen_rect(state: &ViewportState) -> Option<(i32, i32, i32, i32)> {
    win::get_viewport_screen_rect(state)
}

pub fn fit_fullscreen(app: &AppHandle, state: &ViewportState) {
    win::fit_fullscreen_viewport(app, state);
}

pub fn fit_mini(app: &AppHandle, state: &ViewportState) {
    win::fit_mini_viewport(app, state);
}

#[tauri::command]
pub async fn get_viewport_hwnd(
    app: AppHandle,
    state: tauri::State<'_, ViewportState>,
) -> Result<i64, String> {
    win::ensure_child_hwnd(&app, &state)
}

#[tauri::command]
pub async fn set_viewport_bounds(
    app: AppHandle,
    state: tauri::State<'_, ViewportState>,
    hud_state: tauri::State<'_, crate::hud::HudState>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    visible: bool,
) -> Result<(), String> {
    if hud_state.in_fullscreen.load(Ordering::SeqCst)
        || hud_state.in_mini.load(Ordering::SeqCst)
        || hud_state.in_window_fs.load(Ordering::SeqCst)
    {
        return Ok(());
    }
    win::update_bounds(&app, &state, x, y, width, height, visible)
}
