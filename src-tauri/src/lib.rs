mod auth;
mod clipboard;
mod commands;
mod facts;
mod files;
mod mux;
mod platform;
mod types;

use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tauri::{Manager, WindowEvent};

use types::Placement;

#[cfg(target_os = "linux")]
fn claim_desktop_id() {
    let id = std::ffi::CString::new(types::ASSISTANT_ID).expect("desktop id");
    unsafe {
        g_set_prgname(id.as_ptr());
        gdk_set_program_class(id.as_ptr());
    }
}

#[cfg(target_os = "linux")]
extern "C" {
    fn g_set_prgname(name: *const std::ffi::c_char);
    fn gdk_set_program_class(class_name: *const std::ffi::c_char);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    if platform::reclaim_desktop_arg() {
        return;
    }
    #[cfg(windows)]
    platform::reclaim_stale_desktop();
    #[cfg(target_os = "linux")]
    claim_desktop_id();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let mut host = platform::open();
            host.watch_focus(app.handle().clone());
            host.watch_clipboard(app.handle().clone());
            if let Some(window) = app.get_webview_window("main") {
                let place = host.get_placement().unwrap_or(Placement {
                    mode: "left".into(),
                    above: true,
                });
                let _ = host.set_placement(&window, &place.mode, place.above);
                platform::enable_inactive_hover(&window);
                #[cfg(target_os = "linux")]
                platform::stop_edge_resize(&window);
            }
            app.manage(commands::AppState {
                host: Mutex::new(host),
                auth: Mutex::new(auth::Auth::load()),
                signing_in: AtomicBool::new(false),
            });
            if let Some(window) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                let watched = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { .. } = event {
                        let Some(state) = handle.try_state::<commands::AppState>() else { return };
                        let Ok(mut host) = state.host.lock() else { return };
                        host.remember_close(&watched);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(commands::handlers())
        .run(tauri::generate_context!())
        .expect("Context Tap failed to start");
}
