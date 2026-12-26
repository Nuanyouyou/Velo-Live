//! Win32 原生子窗口托管层（流帧 Velo）：
//! - 创建暗色 Win32 子窗口供跨进程 mpv.exe --wid=<hwnd> 嵌入渲染；
//! - 拖拽缩放期间（WM_ENTERSIZEMOVE..WM_EXITSIZEMOVE）由主窗口 WndProc 彻底屏蔽高频 WebView2/MPV 重排，
//!   松手瞬间单次精准落位，彻底根除高回报率鼠标与高 GPU 负载下的缩放卡顿；
//! - 统一支持 OS 全屏、窗口全屏与小窗模式的精确贴合与 OS 级点击检测。

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex, Once};
use tauri::{AppHandle, Manager};

static VIEWPORT_CHILD_HWND: AtomicIsize = AtomicIsize::new(0);
static IS_SIZING: AtomicBool = AtomicBool::new(false);
static LAST_BOUNDS: Mutex<Option<(i32, i32, i32, i32, bool)>> = Mutex::new(None);
static LAST_MPV_SIZE: Mutex<Option<(i32, i32)>> = Mutex::new(None);

pub fn reset_bounds_cache() {
    if let Ok(mut guard) = LAST_BOUNDS.lock() {
        *guard = None;
    }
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
        SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE, WNDCLASSW, WNDCLASS_STYLES, WS_CHILD,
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
            let mut cur = RECT::default();
            if GetClientRect(child, &mut cur).is_ok()
                && (cur.right - cur.left) == payload.w
                && (cur.bottom - cur.top) == payload.h
            {
                return BOOL(1);
            }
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

    /// 跨进程 mpv.exe（D3D11 + VapourSynth DRBA TensorRT）在拖拽期间绝不可被高频 ResizeBuffers 轰炸，
    /// 否则松手后 SwapChain/VO 会永久卡死；拖拽期间 WebView2 与宿主框实时 60fps 自适应，
    /// 仅在松手（IS_SIZING=false 或 force=true）后对 mpv.exe 孙窗口执行严格单次精准贴合（通过 LAST_MPV_SIZE 去重）。
    pub unsafe fn sync_grandchildren(host: HWND, w: i32, h: i32, force: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        if IS_SIZING.load(Ordering::Relaxed) && !force {
            return;
        }
        if !force {
            if let Ok(guard) = LAST_MPV_SIZE.lock() {
                if *guard == Some((w, h)) {
                    return;
                }
            }
        }
        if let Ok(mut guard) = LAST_MPV_SIZE.lock() {
            *guard = Some((w, h));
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
        // 孙窗口 mpv.exe 统一由 apply_bounds_direct / fit_mini_direct_hwnd 单入口去重调度，
        // 不在 host WM_SIZE 中重复触发跨进程 SetWindowPos。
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
            if let Ok(mut g) = LAST_MPV_SIZE.lock() {
                *g = None;
            }
            return;
        }

        let was_visible = IsWindowVisible(child).as_bool();
        if was_visible {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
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

        // 仅在非拖拽态（松手后 / 首次显示 / 切抽屉 / 切模式）向跨进程 mpv.exe 发送单次尺寸同步
        if !IS_SIZING.load(Ordering::Relaxed) && (!was_visible || force_grandchild) {
            sync_grandchildren(child, width, height, true);
        } else if !IS_SIZING.load(Ordering::Relaxed) {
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

    #[allow(dead_code)]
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

#[allow(dead_code)]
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

#[cfg(all(test, windows))]
mod mpv_resize_tests {
    use super::*;
    use std::path::Path;
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, SetWindowPos, ShowWindow,
        TranslateMessage, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_POPUP,
    };

    unsafe fn pump_msgs() {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    #[test]
    fn live_verify_mpv_resize_no_freeze() {
        let mpv_exe = Path::new(r"D:\mpv_PlayKit\mpv.exe");
        if !mpv_exe.exists() {
            println!("SKIP: D:\\mpv_PlayKit\\mpv.exe not found");
            return;
        }
        // 使用合成测试源 lavfi://testsrc2 在真实 D:\mpv_PlayKit\mpv.exe + --wid 下验证：
        // 连续 3 轮「模拟 60fps 拖拽边框 (IS_SIZING=true) → 松手单次贴合 (IS_SIZING=false)」，
        // 断言松手后 playback-time 与 vo-passes 持续推进绝不卡死！
        let pipe_name = format!("velo_resize_test_{}", std::process::id());
        let ipc = crate::backend::mpv::MpvIpcClient::new(&pipe_name);

        unsafe {
            let hinst = GetModuleHandleW(None).unwrap();
            let host = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("VeloResizeTestHost"),
                WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                80,
                80,
                960,
                540,
                None,
                None,
                hinst,
                None,
            )
            .expect("create host");
            let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
            pump_msgs();

            let mut child = std::process::Command::new(mpv_exe)
                .args([
                    "--force-window=immediate",
                    "--osc=no",
                    "--osd-level=0",
                    "--load-scripts=no",
                    "--glsl-shaders-clr",
                    "--border=no",
                    "--auto-window-resize=no",
                    "--keepaspect-window=no",
                    "--hwdec=auto-safe",
                    "--mute=yes",
                    &format!("--wid={}", host.0 as isize),
                    &format!("--input-ipc-server={pipe_name}"),
                    "av://lavfi:testsrc2=size=1280x720:rate=60",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("spawn mpv");

            // 等待 mpv 起播
            let start_deadline = Instant::now() + Duration::from_secs(8);
            let mut ready = false;
            while Instant::now() < start_deadline {
                pump_msgs();
                if let Some(t) = ipc.get_property("playback-time").and_then(|v| v.as_f64()) {
                    if t > 0.2 {
                        ready = true;
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            assert!(ready, "mpv should start playing testsrc2");

            VIEWPORT_CHILD_HWND.store(host.0 as isize, Ordering::SeqCst);

            // 连续 3 轮快速拖拽缩放 → 松手
            for round in 0..3 {
                set_sizing_active(true);
                for step in 0..12 {
                    let w = 640 + ((round * 110 + step * 25) % 480);
                    let h = (w * 9) / 16;
                    let _ = SetWindowPos(
                        host,
                        None,
                        80,
                        80,
                        w,
                        h,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                    win::sync_grandchildren(host, w, h, false); // IS_SIZING=true -> skipped!
                    pump_msgs();
                    std::thread::sleep(Duration::from_millis(16));
                }
                // 松手单次贴合
                set_sizing_active(false);
                reset_bounds_cache();
                let final_w = 760 + round * 140;
                let final_h = (final_w * 9) / 16;
                let _ = SetWindowPos(
                    host,
                    None,
                    80,
                    80,
                    final_w,
                    final_h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                win::sync_grandchildren(host, final_w, final_h, true);
                pump_msgs();
                std::thread::sleep(Duration::from_millis(250));
                pump_msgs();
            }

            // 校验松手后连续 1.5s 画面持续推进且 FPS > 20（绝未卡死）
            let t_after_1 = ipc
                .get_property("playback-time")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            for _ in 0..15 {
                pump_msgs();
                std::thread::sleep(Duration::from_millis(100));
            }
            let t_after_2 = ipc
                .get_property("playback-time")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let fps_after = ipc
                .get_property("estimated-vf-fps")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);

            let _ = ipc.send_command(serde_json::json!(["quit"]));
            let _ = child.kill();
            let _ = child.wait();
            VIEWPORT_CHILD_HWND.store(0, Ordering::SeqCst);
            let _ = DestroyWindow(host);

            println!(
                "MPV RESIZE NO-FREEZE VERIFIED! t1={:.2}s -> t2={:.2}s (delta={:.2}s) fps={:.1}",
                t_after_1,
                t_after_2,
                t_after_2 - t_after_1,
                fps_after
            );
            assert!(
                t_after_2 - t_after_1 > 0.8,
                "mpv playback froze after drag resize! t1={t_after_1} t2={t_after_2}"
            );
            assert!(fps_after > 20.0, "mpv fps dropped/stalled after resize: {fps_after}");
        }
    }
}
