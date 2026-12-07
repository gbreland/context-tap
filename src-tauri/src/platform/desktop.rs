use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
#[cfg(target_os = "macos")]
use std::time::Duration;

use base64::Engine;
use image::ImageFormat;
use tauri::{AppHandle, Emitter, WebviewWindow};
use xcap::Window;

use crate::mux;
use crate::types::{now_us, placement_mode, Capture, FocusEvent, Placement, TerminalState, WindowRow, ASSISTANT_ID};

struct Cache {
    shots: HashMap<String, Capture>,
    mode: String,
    above: bool,
    width: i32,
    last_app: String,
    #[cfg(windows)]
    appbar: bool,
}

pub struct DesktopShell {
    cache: Arc<Mutex<Cache>>,
}

fn placement_path() -> PathBuf {
    dirs::state_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("context-tap")
        .join("placement.json")
}

fn stored_placement() -> (String, bool) {
    let Ok(text) = std::fs::read_to_string(placement_path()) else {
        return ("left".into(), true);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return ("left".into(), true);
    };
    let mode = match value.get("mode").and_then(|item| item.as_str()) {
        Some(mode) => placement_mode(mode),
        None => "left".into(),
    };
    let above = value.get("above").and_then(|item| item.as_bool()).unwrap_or(true);
    (mode, above)
}

fn store_placement(mode: &str, above: bool) {
    let path = placement_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, serde_json::json!({ "mode": mode, "above": above }).to_string());
}

impl DesktopShell {
    pub fn open() -> Self {
        let (mode, above) = stored_placement();
        Self {
            cache: Arc::new(Mutex::new(Cache {
                shots: HashMap::new(),
                mode,
                above,
                width: 380,
                last_app: String::new(),
                #[cfg(windows)]
                appbar: false,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(|err| err.into_inner())
    }
}

impl super::ShellHost for DesktopShell {
    fn ready(&self) -> bool {
        true
    }

    fn watch_focus(&self, app: AppHandle) {
        let cache = Arc::clone(&self.cache);
        std::thread::spawn(move || {
            #[cfg(windows)]
            {
                watch_windows(app, cache);
            }
            #[cfg(target_os = "macos")]
            {
                watch_mac(app, cache);
            }
        });
    }

    fn list_windows(&self) -> Result<Vec<WindowRow>, String> {
        Ok(list_rows())
    }

    fn get_capture(&mut self, app_id: &str, now: bool) -> Result<Option<Capture>, String> {
        if !now {
            if let Some(shot) = self.lock().shots.get(app_id) {
                return Ok(Some(shot.clone()));
            }
        }
        let shot = capture_app(app_id)?;
        if let Some(shot) = &shot {
            self.lock().shots.insert(app_id.to_string(), shot.clone());
        }
        Ok(shot)
    }

    fn set_placement(&mut self, window: &WebviewWindow, mode: &str, above: bool) -> Result<(), String> {
        let mode = placement_mode(mode);
        let width = {
            let mut cache = self.lock();
            cache.mode = mode.clone();
            cache.above = above;
            cache.width
        };
        store_placement(&mode, above);
        apply_placement(window, &self.cache, &mode, above, width)
    }

    fn get_placement(&self) -> Result<Placement, String> {
        let cache = self.lock();
        Ok(Placement { mode: cache.mode.clone(), above: cache.above })
    }

    fn begin_resize(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn finish_resize(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn set_width(&mut self, window: &WebviewWindow, width: i32) -> Result<(), String> {
        let width = width.max(210);
        let (mode, above) = {
            let mut cache = self.lock();
            cache.width = width;
            (cache.mode.clone(), cache.above)
        };
        if mode == "left" || mode == "right" {
            apply_placement(window, &self.cache, &mode, above, width)?;
        }
        Ok(())
    }

    fn focus_app(&self, app_id: &str) -> Result<(), String> {
        focus_app(app_id)
    }

    fn focus_self(&self, window: &WebviewWindow) -> Result<(), String> {
        window.set_focus().map_err(|err| err.to_string())
    }

    fn terminal_state(&self, app_id: &str, pid: u32, lines: u32) -> Result<Option<TerminalState>, String> {
        let mut found = mux::context_for_pid(pid, lines)?;
        if let Some(state) = &mut found {
            state.app_id = app_id.to_string();
        }
        Ok(found)
    }

    fn insert_text(&self, _app_id: &str, pane_id: &str, text: &str) -> Result<(), String> {
        if pane_id.is_empty() {
            return Err("Link an active terminal before running a command.".into());
        }
        mux::send_to_pane(pane_id, text)
    }
}

fn list_rows() -> Vec<WindowRow> {
    let Ok(windows) = Window::all() else {
        return Vec::new();
    };
    let mut rows: HashMap<String, WindowRow> = HashMap::new();
    for window in windows {
        if window.is_minimized().unwrap_or(false) {
            continue;
        }
        let row = row_for(&window);
        let replace = rows.get(&row.app_id).map(|prev| row.focused && !prev.focused).unwrap_or(true);
        if replace {
            rows.insert(row.app_id.clone(), row);
        }
    }
    let mut list: Vec<WindowRow> = rows.into_values().collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

fn row_for(window: &Window) -> WindowRow {
    let pid = window.pid().unwrap_or(0);
    let title = window.title().unwrap_or_default();
    let name = window.app_name().unwrap_or_default();
    let focused = window.is_focused().unwrap_or(false);
    let app_id = if pid == std::process::id() {
        ASSISTANT_ID.to_string()
    } else if !name.is_empty() {
        name.clone()
    } else {
        format!("pid:{pid}")
    };
    let display = if name.is_empty() { title.clone() } else { name };
    WindowRow { app_id, name: display, title, focused, pid }
}

fn capture_app(app_id: &str) -> Result<Option<Capture>, String> {
    let windows = Window::all().map_err(|err| err.to_string())?;
    let mut chosen: Option<Window> = None;
    for window in windows {
        let row = row_for(&window);
        if row.app_id != app_id || row.app_id == ASSISTANT_ID {
            continue;
        }
        if window.is_minimized().unwrap_or(false) {
            continue;
        }
        let better = chosen.as_ref().map(|current| row.focused && !current.is_focused().unwrap_or(false)).unwrap_or(true);
        if better {
            chosen = Some(window);
        }
    }
    let Some(window) = chosen else { return Ok(None) };
    let image = capture_image(&window)?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).map_err(|err| err.to_string())?;
    let title = window.title().unwrap_or_else(|_| app_id.to_string());
    Ok(Some(Capture {
        png_base64: base64::engine::general_purpose::STANDARD.encode(png.into_inner()),
        title,
        timestamp_us: now_us(),
    }))
}

fn capture_image(window: &Window) -> Result<image::RgbaImage, String> {
    #[cfg(target_os = "macos")]
    if let Ok(image) = super::screencapture::capture_window(window.id().unwrap_or(0)) {
        return Ok(image);
    }
    window.capture_image().map_err(|err| err.to_string())
}

fn focus_app(app_id: &str) -> Result<(), String> {
    let windows = Window::all().map_err(|err| err.to_string())?;
    for window in windows {
        if row_for(&window).app_id == app_id {
            #[cfg(windows)]
            {
                focus_hwnd(window.id().unwrap_or(0));
            }
            #[cfg(target_os = "macos")]
            {
                let name = row_for(&window).name.replace('"', "");
                if !name.is_empty() {
                    let _ = std::process::Command::new("osascript")
                        .args(["-e", &format!("tell application \"{name}\" to activate")])
                        .status();
                }
            }
            return Ok(());
        }
    }
    Ok(())
}

fn remember_focus(cache: &Mutex<Cache>, app: &AppHandle, app_id: &str, title: &str, previous: &str) {
    let target = if app_id == ASSISTANT_ID { previous } else { app_id };
    if !target.is_empty() && target != ASSISTANT_ID {
        if let Ok(Some(shot)) = capture_app(target) {
            if let Ok(mut cache) = cache.lock() {
                cache.shots.insert(target.to_string(), shot);
                cache.last_app = app_id.to_string();
            }
        }
    }
    let _ = app.emit("focus-changed", FocusEvent {
        app_id: app_id.to_string(),
        title: title.to_string(),
        previous_app_id: previous.to_string(),
    });
}

#[cfg(target_os = "macos")]
fn watch_mac(app: AppHandle, cache: Arc<Mutex<Cache>>) {
    let mut last = String::new();
    loop {
        if let Ok(windows) = Window::all() {
            if let Some(window) = windows.iter().find(|window| window.is_focused().unwrap_or(false)) {
                let row = row_for(window);
                if row.app_id != last {
                    let previous = last.clone();
                    last = row.app_id.clone();
                    remember_focus(&cache, &app, &row.app_id, &row.title, &previous);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

#[cfg(target_os = "macos")]
fn apply_placement(window: &WebviewWindow, _cache: &Mutex<Cache>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    window.set_always_on_top(above).map_err(|err| err.to_string())?;
    if mode == "off" {
        return Ok(());
    }
    let Some(monitor) = window.current_monitor().map_err(|err| err.to_string())? else {
        return Ok(());
    };
    let scale = monitor.scale_factor();
    let size = monitor.size();
    let screen_w = size.width as f64 / scale;
    let screen_h = size.height as f64 / scale;
    let x = if mode == "right" { (screen_w - width as f64).max(0.0) } else { 0.0 };
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize { width: width as f64, height: screen_h }));
    let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition { x, y: 0.0 }));
    Ok(())
}

#[cfg(windows)]
fn watch_windows(app: AppHandle, cache: Arc<Mutex<Cache>>) {
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT,
    };
    HOOK_STATE.set(HookState { app, cache }).ok();
    unsafe {
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_invalid() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(std::ptr::addr_of_mut!(msg), None, 0, 0).as_bool() {
            let _ = TranslateMessage(std::ptr::addr_of!(msg));
            DispatchMessageW(std::ptr::addr_of!(msg));
        }
        let _ = hook;
    }
}

#[cfg(windows)]
struct HookState {
    app: AppHandle,
    cache: Arc<Mutex<Cache>>,
}

#[cfg(windows)]
static HOOK_STATE: std::sync::OnceLock<HookState> = std::sync::OnceLock::new();

#[cfg(windows)]
unsafe extern "system" fn foreground_hook(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let Some(state) = HOOK_STATE.get() else { return };
    let Some(window) = window_from_hwnd(hwnd) else { return };
    let row = row_for(&window);
    let previous = state.cache.lock().map(|cache| cache.last_app.clone()).unwrap_or_default();
    remember_focus(&state.cache, &state.app, &row.app_id, &row.title, &previous);
}

#[cfg(windows)]
fn window_from_hwnd(hwnd: windows::Win32::Foundation::HWND) -> Option<Window> {
    let windows = Window::all().ok()?;
    windows.into_iter().find(|window| window.id().ok() == Some(hwnd.0 as u32))
}

#[cfg(windows)]
fn focus_hwnd(id: u32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if id == 0 {
        return;
    }
    unsafe {
        let _ = SetForegroundWindow(HWND(id as usize as *mut std::ffi::c_void));
    }
}

#[cfg(windows)]
fn apply_placement(window: &WebviewWindow, cache: &Mutex<Cache>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::Shell::{
        SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MoveWindow, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_USER,
    };
    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: WM_USER + 8,
            ..Default::default()
        };
        let mut registered = cache.lock().map(|c| c.appbar).unwrap_or(false);
        if mode == "off" {
            if registered {
                let _ = SHAppBarMessage(ABM_REMOVE, std::ptr::addr_of_mut!(abd));
                if let Ok(mut cache) = cache.lock() {
                    cache.appbar = false;
                }
            }
            let _ = SetWindowPos(
                hwnd,
                Some(if above { HWND_TOPMOST } else { HWND_NOTOPMOST }),
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            return Ok(());
        }
        if !registered {
            if SHAppBarMessage(ABM_NEW, std::ptr::addr_of_mut!(abd)) != 0 {
                registered = true;
                if let Ok(mut cache) = cache.lock() {
                    cache.appbar = true;
                }
            }
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, std::ptr::addr_of_mut!(info)).as_bool() {
            return Err("The monitor size is not available.".into());
        }
        abd.uEdge = if mode == "right" { ABE_RIGHT } else { ABE_LEFT };
        abd.rc = RECT {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.left + width,
            bottom: info.rcMonitor.bottom,
        };
        if mode == "right" {
            abd.rc.right = info.rcMonitor.right;
            abd.rc.left = info.rcMonitor.right - width;
        }
        let _ = SHAppBarMessage(ABM_QUERYPOS, std::ptr::addr_of_mut!(abd));
        if abd.uEdge == ABE_LEFT {
            abd.rc.right = abd.rc.left + width;
        } else {
            abd.rc.left = abd.rc.right - width;
        }
        let _ = SHAppBarMessage(ABM_SETPOS, std::ptr::addr_of_mut!(abd));
        let _ = MoveWindow(hwnd, abd.rc.left, abd.rc.top, abd.rc.right - abd.rc.left, abd.rc.bottom - abd.rc.top, true);
        let _ = SetWindowPos(
            hwnd,
            Some(if above { HWND_TOPMOST } else { HWND_NOTOPMOST }),
            0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = registered;
    }
    Ok(())
}
