mod backend;
mod hud;
mod viewport;

use backend::EmbeddedBackendState;
use hud::HudState;
use tauri::{Manager, RunEvent, WindowEvent};
use viewport::ViewportState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let backend_state = EmbeddedBackendState::start();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(backend_state)
        .manage(ViewportState::default())
        .manage(HudState::default())
        .setup(|app| {
            // 安装小窗纵横比锁 WM_SIZING 钩子 & 启动常驻 Win32 监听
            hud::install_main_aspect_hook(app.handle());
            if let Some(st) = app.try_state::<HudState>() {
                hud::start_input_watcher(app.handle(), &st);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                match event {
                    WindowEvent::Resized(_) => {
                        // Windows 拖拽缩放期间由 Win32 WM_SIZE / WM_EXITSIZEMOVE 零队列直连处理；
                        // 仅在非拖拽态（例如代码触发最大化/还原/切小窗）补充一次贴合
                        if !viewport::is_sizing_active() {
                            let app_handle = window.app_handle();
                            if let Some(hud_st) = app_handle.try_state::<HudState>() {
                                if hud_st.in_mini.load(std::sync::atomic::Ordering::SeqCst)
                                    || hud_st
                                        .in_window_fs
                                        .load(std::sync::atomic::Ordering::SeqCst)
                                {
                                    if let Some(vp) = app_handle.try_state::<ViewportState>() {
                                        viewport::fit_mini(app_handle, &vp);
                                    }
                                }
                            }
                        }
                    }
                    WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                        let app_handle = window.app_handle();
                        for label in [
                            "hud",
                            "hud-top",
                            "ctx-menu",
                            "stats-hud",
                            "mini-hud",
                            "close-dialog",
                            "bar-popover",
                            "auth-dialog",
                        ] {
                            if let Some(w) = app_handle.get_webview_window(label) {
                                let _ = w.destroy();
                            }
                        }
                        if let Some(engine) = app_handle.try_state::<EmbeddedBackendState>() {
                            engine.shutdown();
                        }
                        app_handle.exit(0);
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            backend::get_backend_info,
            viewport::get_viewport_hwnd,
            viewport::set_viewport_bounds,
            hud::set_hud_visible,
            hud::set_hud_expanded,
            hud::set_app_fullscreen,
            hud::set_window_fullscreen,
            hud::get_window_fullscreen,
            hud::start_main_drag,
            hud::set_mini_mode,
            hud::set_mini_pinned,
            hud::get_mini_pinned,
            hud::set_mini_lock_aspect,
            hud::get_mini_lock_aspect,
            hud::set_video_aspect,
            hud::set_mini_hud_menu_open,
            hud::start_mini_drag,
            hud::start_mini_resize,
            hud::show_close_dialog,
            hud::hide_close_dialog,
            hud::show_auth_dialog,
            hud::hide_auth_dialog,
            hud::get_auth_dialog_payload,
            hud::show_context_menu,
            hud::hide_context_menu,
            hud::show_bar_popover,
            hud::resize_bar_popover,
            hud::hide_bar_popover,
            hud::get_bar_popover_kind,
            hud::set_stats_monitor_visible,
            hud::get_stats_monitor_visible,
            hud::dispatch_player_action,
            hud::broadcast_theme,
            hud::minimize_main_app,
            hud::open_external_url,
            hud::open_in_explorer,
            hud::close_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Velo Live Tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(engine) = app_handle.try_state::<EmbeddedBackendState>() {
                engine.shutdown();
            }
        }
    });
}
