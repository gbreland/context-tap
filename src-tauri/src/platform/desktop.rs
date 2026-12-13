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
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(windows)]
    dragging: bool,
    #[cfg(windows)]
    drag_x: i32,
    #[cfg(windows)]
    drag_width: i32,
    #[cfg(windows)]
    placing: bool,
    #[cfg(windows)]
    hooked: bool,
    #[cfg(windows)]
    restore: bool,
    #[cfg(windows)]
    app: Option<AppHandle>,
    #[cfg(windows)]
    monitor: String,
    #[cfg(windows)]
    startup: bool,
    #[cfg(target_os = "macos")]
    frame_x: f64,
    #[cfg(target_os = "macos")]
    frame_y: f64,
    #[cfg(target_os = "macos")]
    frame_h: f64,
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

fn stored_placement() -> (String, bool, i32, String, Option<(f64, f64, f64)>) {
    let Ok(text) = std::fs::read_to_string(placement_path()) else {
        return ("left".into(), true, 0, String::new(), None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return ("left".into(), true, 0, String::new(), None);
    };
    let mode = match value.get("mode").and_then(|item| item.as_str()) {
        Some(mode) => placement_mode(mode),
        None => "left".into(),
    };
    let above = value.get("above").and_then(|item| item.as_bool()).unwrap_or(true);
    let width = value.get("width").and_then(|item| item.as_i64()).unwrap_or(0).max(0) as i32;
    let monitor = value.get("monitor").and_then(|item| item.as_str()).unwrap_or("").to_string();
    let frame = match (
        value.get("x").and_then(|item| item.as_f64()),
        value.get("y").and_then(|item| item.as_f64()),
        value.get("height").and_then(|item| item.as_f64()),
    ) {
        (Some(x), Some(y), Some(height)) if height >= 100.0 => Some((x, y, height)),
        _ => None,
    };
    (mode, above, width, monitor, frame)
}

fn store_placement(mode: &str, above: bool, width: i32, monitor: &str, frame: Option<(f64, f64, f64)>) {
    let path = placement_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut value = serde_json::json!({ "mode": mode, "above": above, "width": width, "monitor": monitor });
    if let Some((x, y, height)) = frame {
        value["x"] = serde_json::json!(x);
        value["y"] = serde_json::json!(y);
        value["height"] = serde_json::json!(height);
    }
    let _ = std::fs::write(path, value.to_string());
}

impl DesktopShell {
    pub fn open() -> Self {
        let (mode, above, width, monitor, frame) = stored_placement();
        #[cfg(not(windows))]
        let width = if width < 210 { 380 } else { width };
        #[cfg(windows)]
        let _ = frame;
        #[cfg(not(windows))]
        let _monitor = monitor;
        #[cfg(target_os = "macos")]
        let (frame_x, frame_y, frame_h) = frame.unwrap_or((0.0, 0.0, 0.0));
        Self {
            cache: Arc::new(Mutex::new(Cache {
                shots: HashMap::new(),
                mode,
                above,
                width,
                last_app: String::new(),
                #[cfg(windows)]
                appbar: false,
                #[cfg(windows)]
                hwnd: 0,
                #[cfg(windows)]
                dragging: false,
                #[cfg(windows)]
                drag_x: 0,
                #[cfg(windows)]
                drag_width: 0,
                #[cfg(windows)]
                placing: false,
                #[cfg(windows)]
                hooked: false,
                #[cfg(windows)]
                restore: false,
                #[cfg(windows)]
                app: None,
                #[cfg(windows)]
                monitor,
                #[cfg(windows)]
                startup: true,
                #[cfg(target_os = "macos")]
                frame_x,
                #[cfg(target_os = "macos")]
                frame_y,
                #[cfg(target_os = "macos")]
                frame_h,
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
        #[cfg(windows)]
        {
            self.lock().app = Some(app.clone());
        }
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
            #[cfg(windows)]
            {
                let docked = cache.mode == "left" || cache.mode == "right";
                cache.restore = docked && mode == "off";
                if cache.startup && cache.width <= 0 {
                    cache.width = window.outer_size().map(|size| size.width as i32).unwrap_or(380);
                }
            }
            cache.mode = mode.clone();
            cache.above = above;
            cache.width
        };
        let placed = apply_placement(window, &self.cache, &mode, above, width);
        #[cfg(windows)]
        {
            let mut cache = self.lock();
            persist(&mut cache);
        }
        #[cfg(not(windows))]
        {
            let frame = floating_frame(window, &mode);
            if let Some((x, y, height)) = frame {
                let mut cache = self.lock();
                cache.frame_x = x;
                cache.frame_y = y;
                cache.frame_h = height;
            }
            store_placement(&mode, above, width, "", frame);
        }
        placed
    }

    fn get_placement(&self) -> Result<Placement, String> {
        let cache = self.lock();
        Ok(Placement { mode: cache.mode.clone(), above: cache.above })
    }

    fn begin_resize(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let hwnd = self.lock().hwnd;
            self.lock().dragging = true;
            send_dock(hwnd, true);
        }
        Ok(())
    }

    fn finish_resize(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let hwnd = self.lock().hwnd;
            send_dock(hwnd, false);
        }
        Ok(())
    }

    fn set_width(&mut self, window: &WebviewWindow, width: i32) -> Result<(), String> {
        #[cfg(windows)]
        {
            let width = width.max(210);
            let mode = {
                let mut cache = self.lock();
                cache.width = width;
                persist(&mut cache);
                cache.mode.clone()
            };
            if mode != "left" && mode != "right" {
                return Ok(());
            }
            return live_width(window, &mode, width);
        }
        #[cfg(not(windows))]
        {
            let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
            let width = ((width as f64) / scale).round().max(210.0) as i32;
            let (mode, above) = {
                let mut cache = self.lock();
                cache.width = width;
                (cache.mode.clone(), cache.above)
            };
            let frame = floating_frame(window, &mode);
            if let Some((x, y, height)) = frame {
                let mut cache = self.lock();
                cache.frame_x = x;
                cache.frame_y = y;
                cache.frame_h = height;
            }
            store_placement(&mode, above, width, "", frame);
            if mode != "left" && mode != "right" {
                return Ok(());
            }
            apply_placement(window, &self.cache, &mode, above, width)
        }
    }

    fn remember_close(&mut self, window: &WebviewWindow) {
        #[cfg(target_os = "macos")]
        {
            let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
            let mut cache = self.lock();
            if let Ok(size) = window.outer_size() {
                let size = size.to_logical::<f64>(scale);
                cache.width = (size.width.round() as i32).max(210);
                if cache.mode == "off" {
                    cache.frame_h = size.height;
                }
            }
            if cache.mode == "off" {
                if let Ok(pos) = window.outer_position() {
                    let pos = pos.to_logical::<f64>(scale);
                    cache.frame_x = pos.x;
                    cache.frame_y = pos.y;
                }
            }
            let frame = if cache.mode == "off" && cache.frame_h >= 100.0 {
                Some((cache.frame_x, cache.frame_y, cache.frame_h))
            } else {
                None
            };
            store_placement(&cache.mode, cache.above, cache.width, "", frame);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window;
        }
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
    if let Ok(mut cache) = cache.lock() {
        cache.last_app = app_id.to_string();
    }
    let target = if app_id == ASSISTANT_ID { previous } else { app_id };
    if !target.is_empty() && target != ASSISTANT_ID {
        if let Ok(Some(shot)) = capture_app(target) {
            if let Ok(mut cache) = cache.lock() {
                cache.shots.insert(target.to_string(), shot);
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
fn apply_placement(window: &WebviewWindow, cache: &Mutex<Cache>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    window.set_always_on_top(above).map_err(|err| err.to_string())?;
    if mode == "off" {
        let frame = cache.lock().ok().and_then(|state| {
            if state.frame_h >= 100.0 {
                Some((state.frame_x, state.frame_y, state.frame_h))
            } else {
                None
            }
        });
        if let Some((x, y, height)) = frame {
            let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize { width: width as f64, height }));
            let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition { x, y }));
        }
        return Ok(());
    }
    let Some((origin_x, origin_y, area_w, area_h)) = visible_area(window) else {
        return Ok(());
    };
    let width = (width as f64).clamp(210.0, area_w.max(210.0));
    let x = if mode == "right" {
        origin_x + (area_w - width).max(0.0)
    } else {
        origin_x
    };
    window
        .set_size(tauri::Size::Logical(tauri::LogicalSize { width, height: area_h }))
        .map_err(|err| err.to_string())?;
    window
        .set_position(tauri::Position::Logical(tauri::LogicalPosition { x, y: origin_y }))
        .map_err(|err| err.to_string())?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn floating_frame(window: &WebviewWindow, mode: &str) -> Option<(f64, f64, f64)> {
    if mode != "off" {
        return None;
    }
    let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
    let pos = window.outer_position().ok()?.to_logical::<f64>(scale);
    let size = window.outer_size().ok()?.to_logical::<f64>(scale);
    Some((pos.x, pos.y, size.height))
}

#[cfg(target_os = "macos")]
fn visible_area(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;

    let mtm = MainThreadMarker::new()?;
    let main = NSScreen::mainScreen(mtm)?;
    let primary = main.frame();
    let primary_top = primary.origin.y + primary.size.height;
    let mut visible = main.visibleFrame();
    if let Ok(place) = window.outer_position() {
        let scale = window.scale_factor().unwrap_or(1.0);
        let place = place.to_logical::<f64>(scale);
        let point_x = place.x;
        let point_y = primary_top - place.y;
        for candidate in NSScreen::screens(mtm).iter() {
            let frame = candidate.frame();
            let inside = point_x >= frame.origin.x
                && point_x <= frame.origin.x + frame.size.width
                && point_y >= frame.origin.y
                && point_y <= frame.origin.y + frame.size.height;
            if inside {
                visible = candidate.visibleFrame();
                break;
            }
        }
    }
    let y = primary_top - (visible.origin.y + visible.size.height);
    Some((visible.origin.x, y, visible.size.width, visible.size.height))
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
    raise_dock(&state.cache, hwnd);
    let previous = state.cache.lock().map(|cache| cache.last_app.clone()).unwrap_or_default();
    let panel = state.cache.lock().map(|cache| cache.hwnd != 0 && cache.hwnd == hwnd.0 as isize).unwrap_or(false);
    if panel {
        remember_focus(&state.cache, &state.app, ASSISTANT_ID, "Context Tap", &previous);
        return;
    }
    let Some(window) = window_from_hwnd(hwnd) else { return };
    let row = row_for(&window);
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
fn apply_placement(window: &WebviewWindow, cache: &Arc<Mutex<Cache>>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
    let owner = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let mode = mode.to_string();
    let cache = Arc::clone(cache);
    if unsafe { GetCurrentThreadId() } == owner {
        let width = restore_screen(hwnd, &cache, &mode, width);
        return place_hwnd(hwnd, &cache, &mode, above, width);
    }
    let raw = hwnd.0 as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            let width = restore_screen(hwnd, &cache, &mode, width);
            let _ = tx.send(place_hwnd(hwnd, &cache, &mode, above, width));
        })
        .map_err(|err| err.to_string())?;
    rx.recv().map_err(|err| err.to_string())?
}

#[cfg(windows)]
const APPBAR_MSG: u32 = 0x0400 + 8;
#[cfg(windows)]
const DOCK_MSG: u32 = 0x0400 + 9;

#[cfg(windows)]
static PREV_PROC: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
#[cfg(windows)]
static BAR_CACHE: std::sync::OnceLock<Arc<Mutex<Cache>>> = std::sync::OnceLock::new();

#[cfg(windows)]
fn send_dock(raw: isize, begin: bool) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
    if raw == 0 {
        return;
    }
    unsafe {
        let _ = SendMessageW(
            HWND(raw as *mut std::ffi::c_void),
            DOCK_MSG,
            Some(WPARAM(if begin { 1 } else { 0 })),
            Some(LPARAM(0)),
        );
    }
}

#[cfg(windows)]
fn place_hwnd(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    ensure_hook(hwnd, cache);
    let restore = {
        let mut state = cache.lock().unwrap_or_else(|err| err.into_inner());
        if state.placing {
            return Ok(());
        }
        state.placing = true;
        state.hwnd = hwnd.0 as isize;
        let restore = state.restore;
        state.restore = false;
        restore
    };
    let result = unsafe { place_now(hwnd, cache, mode, above, width, restore) };
    if let Ok(mut state) = cache.lock() {
        state.placing = false;
    }
    result
}

#[cfg(windows)]
unsafe fn place_now(
    hwnd: windows::Win32::Foundation::HWND,
    cache: &Arc<Mutex<Cache>>,
    mode: &str,
    above: bool,
    width: i32,
    restore: bool,
) -> Result<(), String> {
    if mode == "off" {
        remove_appbar(hwnd, cache);
        if restore {
            float_window(hwnd);
        }
        set_z_order(hwnd, above);
        return Ok(());
    }
    if !above {
        remove_appbar(hwnd, cache);
        move_dock(hwnd, mode, width)?;
        set_z_order(hwnd, false);
        return Ok(());
    }
    // WS_EX_TOPMOST makes the shell drop the reserved work area. Clear it before the app bar.
    set_z_order(hwnd, false);
    if !register_bar(hwnd, cache) {
        move_dock(hwnd, mode, width)?;
        return Ok(());
    }
    reserve_edge(hwnd, cache, mode, width)
}

#[cfg(windows)]
fn ensure_hook(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>) {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWLP_WNDPROC};
    unsafe { hide_from_taskbar(hwnd); }
    {
        let mut state = cache.lock().unwrap_or_else(|err| err.into_inner());
        if state.hooked {
            return;
        }
        state.hooked = true;
        state.hwnd = hwnd.0 as isize;
    }
    let _ = BAR_CACHE.set(Arc::clone(cache));
    unsafe {
        let prev = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        let _ = PREV_PROC.set(prev);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, dock_proc as *const () as isize);
    }
    flush_frame(hwnd);
}

#[cfg(windows)]
fn flush_frame(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };
    unsafe {
        let corner = DWMWCP_DONOTROUND.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::addr_of!(corner).cast(),
            std::mem::size_of_val(&corner) as u32,
        );
        let color = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::addr_of!(color).cast(),
            std::mem::size_of_val(&color) as u32,
        );
    }
}

#[cfg(windows)]
unsafe extern "system" fn dock_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::Shell::ABN_POSCHANGED;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsZoomed, NCCALCSIZE_PARAMS, WM_DESTROY, WM_EXITSIZEMOVE, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE,
        WM_NCLBUTTONDOWN, WM_NCHITTEST, WM_SHOWWINDOW,
    };
    let Some(cache) = BAR_CACHE.get() else {
        return call_prev(hwnd, msg, wparam, lparam);
    };
    if msg == WM_NCCALCSIZE && unsafe { !IsZoomed(hwnd).as_bool() } {
        // The shadow frame insets the webview. Keep the client area equal to the window.
        if wparam.0 == 0 {
            let rect = lparam.0 as *mut RECT;
            let full = unsafe { rect.read() };
            let result = call_prev(hwnd, msg, wparam, lparam);
            unsafe { rect.write(full) };
            return result;
        }
        let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
        let full = unsafe { (*params).rgrc[0] };
        let result = call_prev(hwnd, msg, wparam, lparam);
        unsafe { (*params).rgrc[0] = full };
        return result;
    }
    if msg == WM_NCHITTEST {
        if let Some(hit) = dock_hit(hwnd, lparam, cache) {
            return LRESULT(hit as isize);
        }
    } else if msg == WM_NCLBUTTONDOWN {
        let hit = wparam.0 as i32;
        let docked = cache.lock().map(|state| state.mode == "left" || state.mode == "right").unwrap_or(false);
        if docked && (hit == 10 || hit == 11) {
            start_width_drag(hwnd, cache);
            return LRESULT(0);
        }
        if docked && hit == 2 {
            if let Ok(mut state) = cache.lock() {
                state.dragging = true;
                state.drag_width = 0;
            }
            remove_appbar(hwnd, cache);
        }
    } else if msg == WM_MOUSEMOVE {
        let tracked = cache.lock().map(|state| state.dragging && state.drag_width > 0).unwrap_or(false);
        if tracked {
            track_width_drag(hwnd, cache);
            return LRESULT(0);
        }
    } else if msg == WM_LBUTTONUP {
        let tracked = cache.lock().map(|state| state.dragging && state.drag_width > 0).unwrap_or(false);
        if tracked {
            end_width_drag(hwnd, cache);
            return LRESULT(0);
        }
    } else if msg == WM_EXITSIZEMOVE {
        let tracked = cache.lock().map(|state| state.dragging && state.drag_width == 0).unwrap_or(false);
        if tracked {
            if let Ok(mut state) = cache.lock() {
                state.dragging = false;
            }
            settle_drag(hwnd, cache);
        }
    } else if msg == DOCK_MSG {
        if wparam.0 == 1 {
            if let Ok(mut state) = cache.lock() {
                state.dragging = true;
            }
        } else {
            if let Ok(mut state) = cache.lock() {
                state.dragging = false;
            }
            settle_drag(hwnd, cache);
        }
        return LRESULT(0);
    } else if msg == APPBAR_MSG && wparam.0 == ABN_POSCHANGED as usize {
        let skip = cache.lock().map(|state| state.dragging || state.placing).unwrap_or(true);
        if !skip {
            let (mode, above, width) = cache
                .lock()
                .map(|state| (state.mode.clone(), state.above, state.width))
                .unwrap_or_else(|_| ("off".into(), false, 380));
            if mode == "left" || mode == "right" {
                let _ = place_hwnd(hwnd, cache, &mode, above, width);
            }
        }
        return LRESULT(0);
    } else if msg == WM_DESTROY {
        release_desktop(hwnd, cache);
    } else if msg == WM_SHOWWINDOW && wparam.0 != 0 {
        let retry = cache.lock().map(|state| {
            !state.dragging && !state.placing && !state.appbar && state.above && (state.mode == "left" || state.mode == "right")
        }).unwrap_or(false);
        let result = call_prev(hwnd, msg, wparam, lparam);
        if retry {
            let (mode, above, width) = cache
                .lock()
                .map(|state| (state.mode.clone(), state.above, state.width))
                .unwrap_or_else(|_| ("left".into(), true, 380));
            let _ = place_hwnd(hwnd, cache, &mode, above, width);
        }
        return result;
    }
    call_prev(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
unsafe fn call_prev(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{CallWindowProcW, DefWindowProcW};
    let Some(prev) = PREV_PROC.get().copied() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    if prev == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    type Proc = unsafe extern "system" fn(
        windows::Win32::Foundation::HWND,
        u32,
        windows::Win32::Foundation::WPARAM,
        windows::Win32::Foundation::LPARAM,
    ) -> windows::Win32::Foundation::LRESULT;
    let proc: Proc = std::mem::transmute(prev);
    CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn dock_hit(hwnd: windows::Win32::Foundation::HWND, lparam: windows::Win32::Foundation::LPARAM, cache: &Mutex<Cache>) -> Option<i32> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mode = cache.lock().ok()?.mode.clone();
    if mode != "left" && mode != "right" {
        return None;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
        return None;
    }
    let x = (lparam.0 as u32 & 0xFFFF) as i16 as i32;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let border = ((5 * dpi) / 96).max(4) as i32;
    if mode == "left" && x >= rect.right - border && x <= rect.right + border {
        Some(11)
    } else if mode == "right" && x <= rect.left + border && x >= rect.left - border {
        Some(10)
    } else {
        None
    }
}

#[cfg(windows)]
fn live_width(window: &WebviewWindow, mode: &str, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
    let owner = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let mode = mode.to_string();
    if unsafe { GetCurrentThreadId() } == owner {
        return move_dock(hwnd, &mode, width);
    }
    let raw = hwnd.0 as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            let _ = tx.send(move_dock(hwnd, &mode, width));
        })
        .map_err(|err| err.to_string())?;
    rx.recv().map_err(|err| err.to_string())?
}

#[cfg(windows)]
fn start_width_drag(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>) {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::Input::KeyboardAndMouse::SetCapture;
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    let mut point = POINT::default();
    let mut rect = RECT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
        let _ = GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect));
        let _ = SetCapture(hwnd);
    }
    if let Ok(mut state) = cache.lock() {
        state.dragging = true;
        state.drag_x = point.x;
        state.drag_width = (rect.right - rect.left).max(210);
        state.width = state.drag_width;
    }
}

#[cfg(windows)]
fn track_width_drag(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let (mode, origin, start) = {
        let Ok(state) = cache.lock() else { return };
        if !state.dragging || state.drag_width <= 0 {
            return;
        }
        (state.mode.clone(), state.drag_x, state.drag_width)
    };
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return;
    }
    let delta = point.x - origin;
    let width = if mode == "right" { start - delta } else { start + delta }.max(210);
    let _ = move_dock(hwnd, &mode, width);
    if let Ok(mut state) = cache.lock() {
        state.width = width;
    }
}

#[cfg(windows)]
fn end_width_drag(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    let tracked = cache.lock().map(|state| state.dragging && state.drag_width > 0).unwrap_or(false);
    if !tracked {
        return;
    }
    unsafe { let _ = ReleaseCapture(); }
    if let Ok(mut state) = cache.lock() {
        state.dragging = false;
        state.drag_width = 0;
    }
    settle_drag(hwnd, cache);
}

#[cfg(windows)]
fn settle_drag(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let (mode, above) = {
        let Ok(state) = cache.lock() else { return };
        (state.mode.clone(), state.above)
    };
    if mode != "left" && mode != "right" {
        return;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
        return;
    }
    let Some(info) = monitor_info(hwnd) else { return };
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let slack = ((48 * dpi) / 96).max(48) as i32;
    let near = if mode == "left" {
        rect.left <= info.rcMonitor.left + slack
    } else {
        rect.right >= info.rcMonitor.right - slack
    };
    if !near {
        if let Ok(mut state) = cache.lock() {
            state.mode = "off".into();
            state.appbar = false;
            persist(&mut state);
        }
        unsafe { set_z_order(hwnd, above) };
        emit_placement(cache);
        return;
    }
    let width = (rect.right - rect.left).max(210);
    if let Ok(mut state) = cache.lock() {
        state.width = width;
    }
    let _ = place_hwnd(hwnd, cache, &mode, above, width);
    if let Ok(mut state) = cache.lock() {
        persist(&mut state);
    }
}

#[cfg(windows)]
fn emit_placement(cache: &Mutex<Cache>) {
    let Ok(state) = cache.lock() else { return };
    let Some(app) = state.app.clone() else { return };
    let place = Placement { mode: state.mode.clone(), above: state.above };
    drop(state);
    let _ = app.emit("placement-changed", place);
}

#[cfg(windows)]
fn raise_dock(cache: &Mutex<Cache>, foreground: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    let raw = {
        let Ok(state) = cache.lock() else { return };
        if !state.above || !state.appbar || state.dragging || state.placing || state.hwnd == 0 {
            return;
        }
        state.hwnd
    };
    let hwnd = HWND(raw as *mut std::ffi::c_void);
    if hwnd == foreground {
        return;
    }
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

#[cfg(windows)]
fn abd(hwnd: windows::Win32::Foundation::HWND) -> windows::Win32::UI::Shell::APPBARDATA {
    use windows::Win32::UI::Shell::APPBARDATA;
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: APPBAR_MSG,
        ..Default::default()
    }
}

#[cfg(windows)]
fn remove_appbar(hwnd: windows::Win32::Foundation::HWND, cache: &Mutex<Cache>) {
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_REMOVE};
    let registered = cache.lock().map(|state| state.appbar).unwrap_or(false);
    if !registered {
        return;
    }
    unsafe {
        let mut data = abd(hwnd);
        let _ = SHAppBarMessage(ABM_REMOVE, std::ptr::addr_of_mut!(data));
    }
    if let Ok(mut state) = cache.lock() {
        state.appbar = false;
    }
    mark_guard_inactive();
}

#[cfg(windows)]
fn register_bar(hwnd: windows::Win32::Foundation::HWND, cache: &Mutex<Cache>) -> bool {
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_NEW, ABM_REMOVE};
    if cache.lock().map(|state| state.appbar).unwrap_or(false) {
        return true;
    }
    unsafe {
        let mut data = abd(hwnd);
        let mut ok = SHAppBarMessage(ABM_NEW, std::ptr::addr_of_mut!(data)) != 0;
        if !ok {
            let _ = SHAppBarMessage(ABM_REMOVE, std::ptr::addr_of_mut!(data));
            ok = SHAppBarMessage(ABM_NEW, std::ptr::addr_of_mut!(data)) != 0;
        }
        if ok {
            if let Ok(mut state) = cache.lock() {
                state.appbar = true;
            }
        }
        ok
    }
}

#[cfg(windows)]
fn reserve_edge(hwnd: windows::Win32::Foundation::HWND, cache: &Mutex<Cache>, mode: &str, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABM_QUERYPOS, ABM_SETPOS, ABM_SETSTATE, ABS_ALWAYSONTOP};
    use windows::Win32::UI::WindowsAndMessaging::MoveWindow;
    let info = monitor_info(hwnd).ok_or("The monitor size is not available.")?;
    remember_work_area(info.rcWork);
    let span = (info.rcMonitor.right - info.rcMonitor.left).max(210);
    let width = width.clamp(210, span);
    unsafe {
        let mut data = abd(hwnd);
        data.uEdge = if mode == "right" { ABE_RIGHT } else { ABE_LEFT };
        data.rc = info.rcMonitor;
        let _ = SHAppBarMessage(ABM_QUERYPOS, std::ptr::addr_of_mut!(data));
        if data.uEdge == ABE_LEFT {
            data.rc.right = data.rc.left + width;
        } else {
            data.rc.left = data.rc.right - width;
        }
        let _ = SHAppBarMessage(ABM_SETPOS, std::ptr::addr_of_mut!(data));
        let _ = MoveWindow(hwnd, data.rc.left, data.rc.top, data.rc.right - data.rc.left, data.rc.bottom - data.rc.top, true);
        data.lParam = LPARAM(ABS_ALWAYSONTOP as isize);
        let _ = SHAppBarMessage(ABM_SETSTATE, std::ptr::addr_of_mut!(data));
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOP),
            0, 0, 0, 0,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
        );
    }
    if let Ok(mut state) = cache.lock() {
        state.width = width;
        state.appbar = true;
    }
    Ok(())
}

#[cfg(windows)]
fn appbar_held() -> bool {
    BAR_CACHE
        .get()
        .and_then(|cache| cache.lock().ok())
        .is_some_and(|state| state.appbar)
}

#[cfg(windows)]
fn move_dock(hwnd: windows::Win32::Foundation::HWND, mode: &str, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, MoveWindow};
    let info = monitor_info(hwnd).ok_or("The monitor size is not available.")?;
    // Keep the reserved work area in place while the window width changes.
    // rcWork is already inset by that reservation, so a drag must use the monitor edge.
    if appbar_held() {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
            return Err("The window size is not available.".into());
        }
        let span = (info.rcMonitor.right - info.rcMonitor.left).max(210);
        let width = width.clamp(210, span);
        let height = (rect.bottom - rect.top).max(1);
        let x = if mode == "right" { info.rcMonitor.right - width } else { info.rcMonitor.left };
        unsafe {
            let _ = MoveWindow(hwnd, x, rect.top, width, height, true);
        }
        return Ok(());
    }
    let span = (info.rcWork.right - info.rcWork.left).max(210);
    let width = width.clamp(210, span);
    let height = (info.rcWork.bottom - info.rcWork.top).max(1);
    let x = if mode == "right" { info.rcWork.right - width } else { info.rcWork.left };
    unsafe {
        let _ = MoveWindow(hwnd, x, info.rcWork.top, width, height, true);
    }
    Ok(())
}

#[cfg(windows)]
fn float_window(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, MoveWindow};
    let Some(info) = monitor_info(hwnd) else { return };
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
        return;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let work_h = (info.rcWork.bottom - info.rcWork.top).max(1);
    let work_w = (info.rcWork.right - info.rcWork.left).max(210);
    let height = ((760 * dpi as i32) / 96).clamp(200, work_h);
    let width = (rect.right - rect.left).clamp(210, work_w);
    let mut x = rect.left;
    if x + width > info.rcWork.right {
        x = info.rcWork.right - width;
    }
    if x < info.rcWork.left {
        x = info.rcWork.left;
    }
    let y = info.rcWork.top + ((work_h - height) / 2).max(0);
    unsafe {
        let _ = MoveWindow(hwnd, x, y, width, height, true);
    }
}

#[cfg(windows)]
fn persist(cache: &mut Cache) {
    if cache.hwnd != 0 {
        let hwnd = windows::Win32::Foundation::HWND(cache.hwnd as *mut std::ffi::c_void);
        if let Some(name) = monitor_device(hwnd) {
            cache.monitor = name;
        }
    }
    let width = if cache.width < 100 { 0 } else { cache.width };
    store_placement(&cache.mode, cache.above, width, &cache.monitor, None);
}

#[cfg(windows)]
fn restore_screen(hwnd: windows::Win32::Foundation::HWND, cache: &Arc<Mutex<Cache>>, mode: &str, width: i32) -> i32 {
    let (startup, monitor) = {
        let Ok(mut state) = cache.lock() else { return width };
        let startup = state.startup;
        state.startup = false;
        (startup, state.monitor.clone())
    };
    if !startup {
        return width;
    }
    let (max_w, max_h) = screen_limits(hwnd, &monitor);
    let mut width = if width <= 0 { window_size(hwnd).map(|(w, _)| w).unwrap_or(380) } else { width };
    width = width.clamp(100, max_w);
    let height = window_size(hwnd).map(|(_, h)| h).unwrap_or(max_h).clamp(100, max_h);
    if !monitor.is_empty() {
        move_onto_monitor(hwnd, &monitor, mode, width, height);
    } else {
        fit_startup_window(hwnd, width, height);
    }
    if let Ok(mut state) = cache.lock() {
        state.width = width;
    }
    width
}

#[cfg(windows)]
fn screen_limits(hwnd: windows::Win32::Foundation::HWND, monitor: &str) -> (i32, i32) {
    if !monitor.is_empty() {
        if let Some(rect) = monitor_rect(monitor) {
            return ((rect.right - rect.left).max(100), (rect.bottom - rect.top).max(100));
        }
    }
    if let Some(info) = monitor_info(hwnd) {
        return (
            (info.rcMonitor.right - info.rcMonitor.left).max(100),
            (info.rcMonitor.bottom - info.rcMonitor.top).max(100),
        );
    }
    (4096, 4096)
}

#[cfg(windows)]
fn window_size(hwnd: windows::Win32::Foundation::HWND) -> Option<(i32, i32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
        return None;
    }
    Some(((rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1)))
}

#[cfg(windows)]
fn fit_startup_window(hwnd: windows::Win32::Foundation::HWND, width: i32, height: i32) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, MoveWindow};
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, std::ptr::addr_of_mut!(rect)) }.is_err() {
        return;
    }
    unsafe {
        let _ = MoveWindow(hwnd, rect.left, rect.top, width, height, false);
    }
}

#[cfg(windows)]
fn move_onto_monitor(hwnd: windows::Win32::Foundation::HWND, device: &str, mode: &str, width: i32, height: i32) {
    use windows::Win32::UI::WindowsAndMessaging::MoveWindow;
    let Some(rect) = monitor_rect(device) else { return };
    let span_w = (rect.right - rect.left).max(100);
    let span_h = (rect.bottom - rect.top).max(100);
    let width = width.clamp(100, span_w);
    let height = height.clamp(100, span_h);
    let x = if mode == "right" { rect.right - width } else { rect.left };
    let y = rect.top;
    unsafe {
        let _ = MoveWindow(hwnd, x, y, width, height, false);
    }
}

#[cfg(windows)]
fn monitor_device(hwnd: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        monitor_record(monitor).map(|(name, _)| name)
    }
}

#[cfg(windows)]
fn monitor_rect(device: &str) -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::LPARAM;
    use windows::core::BOOL;
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    struct Seek {
        name: String,
        rect: Option<windows::Win32::Foundation::RECT>,
    }
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut windows::Win32::Foundation::RECT,
        data: LPARAM,
    ) -> BOOL {
        let seek = &mut *(data.0 as *mut Seek);
        if let Some((name, rect)) = monitor_record(monitor) {
            if name.eq_ignore_ascii_case(&seek.name) {
                seek.rect = Some(rect);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut seek = Seek { name: device.to_string(), rect: None };
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(std::ptr::addr_of_mut!(seek) as isize));
    }
    seek.rect
}

#[cfg(windows)]
fn monitor_record(monitor: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<(String, windows::Win32::Foundation::RECT)> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO, MONITORINFOEXW};
    unsafe {
        let mut info = MONITORINFOEXW {
            monitorInfo: MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            szDevice: [0; 32],
        };
        let ok = GetMonitorInfoW(monitor, std::ptr::addr_of_mut!(info).cast());
        if !ok.as_bool() {
            return None;
        }
        let name = utf16_z(&info.szDevice);
        if name.is_empty() {
            return None;
        }
        Some((name, info.monitorInfo.rcMonitor))
    }
}

#[cfg(windows)]
fn utf16_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|unit| *unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(windows)]
fn monitor_info(hwnd: windows::Win32::Foundation::HWND) -> Option<windows::Win32::Graphics::Gdi::MONITORINFO> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, std::ptr::addr_of_mut!(info)).as_bool() {
            Some(info)
        } else {
            None
        }
    }
}

#[cfg(windows)]
unsafe fn hide_from_taskbar(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let next = (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    if next == ex {
        return;
    }
    SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
    let _ = SetWindowPos(
        hwnd,
        None,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
}

#[cfg(windows)]
unsafe fn set_z_order(hwnd: windows::Win32::Foundation::HWND, above: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, HWND_NOTOPMOST, HWND_TOPMOST,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_TOPMOST, WS_SIZEBOX,
    };
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let top = WS_EX_TOPMOST.0;
    if (ex & top != 0) == above {
        return;
    }
    let next = if above { ex | top } else { ex & !top };
    SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
    let _ = SetWindowPos(
        hwnd,
        Some(if above { HWND_TOPMOST } else { HWND_NOTOPMOST }),
        0, 0, 0, 0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    if style & WS_SIZEBOX.0 == 0 {
        SetWindowLongW(hwnd, GWL_STYLE, (style | WS_SIZEBOX.0) as i32);
        let _ = SetWindowPos(
            hwnd, None, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(windows)]
fn release_desktop(hwnd: windows::Win32::Foundation::HWND, cache: &Mutex<Cache>) {
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_REMOVE};
    unsafe {
        let mut data = abd(hwnd);
        let _ = SHAppBarMessage(ABM_REMOVE, std::ptr::addr_of_mut!(data));
    }
    if let Ok(mut state) = cache.lock() {
        state.appbar = false;
    }
    mark_guard_inactive();
}

#[cfg(windows)]
#[derive(serde::Serialize, serde::Deserialize)]
struct WorkGuard {
    pid: u32,
    active: bool,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
fn guard_path() -> PathBuf {
    placement_path().with_file_name("appbar-guard.json")
}

#[cfg(windows)]
fn read_guard() -> Option<WorkGuard> {
    let text = std::fs::read_to_string(guard_path()).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(windows)]
fn write_guard(guard: &WorkGuard) {
    let path = guard_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(guard) {
        let _ = std::fs::write(path, text);
    }
}

#[cfg(windows)]
fn remember_work_area(rect: windows::Win32::Foundation::RECT) {
    if let Some(guard) = read_guard() {
        if guard.active && guard.pid == std::process::id() {
            return;
        }
    }
    write_guard(&WorkGuard {
        pid: std::process::id(),
        active: true,
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    });
    spawn_watcher();
}

#[cfg(windows)]
fn mark_guard_inactive() {
    let Some(mut guard) = read_guard() else { return };
    if guard.pid != std::process::id() || !guard.active {
        return;
    }
    guard.active = false;
    write_guard(&guard);
}

#[cfg(windows)]
fn spawn_watcher() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.load(Ordering::SeqCst) || (!launch_watcher(true) && !launch_watcher(false)) {
        return;
    }
    STARTED.store(true, Ordering::SeqCst);
}

#[cfg(windows)]
fn launch_watcher(breakaway: bool) -> bool {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--release-desktop").arg(std::process::id().to_string());
    let mut flags = 0x0000_0008 | 0x0800_0000 | 0x0000_0200;
    if breakaway {
        flags |= 0x0100_0000;
    }
    cmd.creation_flags(flags);
    cmd.spawn().is_ok()
}

#[cfg(windows)]
pub fn reclaim_desktop_arg() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--release-desktop") {
        return false;
    }
    let pid = args.next().and_then(|value| value.parse().ok()).unwrap_or(0);
    wait_for_pid(pid);
    restore_guard();
    true
}

#[cfg(windows)]
pub fn reclaim_stale_desktop() {
    let Some(guard) = read_guard() else { return };
    if guard.active && guard.pid != std::process::id() && !process_alive(guard.pid) {
        restore_guard();
    }
}

#[cfg(windows)]
fn wait_for_pid(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    if pid == 0 {
        return;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return };
        let _ = WaitForSingleObject(handle, INFINITE);
        let _ = CloseHandle(handle);
    }
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, std::ptr::addr_of_mut!(code)).is_ok();
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE.0 as u32
    }
}

#[cfg(windows)]
fn restore_guard() {
    use windows::Win32::Foundation::RECT;
    let Some(mut guard) = read_guard() else { return };
    if !guard.active {
        return;
    }
    let saved = RECT { left: guard.left, top: guard.top, right: guard.right, bottom: guard.bottom };
    if let Some(current) = current_work_area() {
        if strip_still_held(saved, current) {
            set_work_area(saved);
        }
    }
    guard.active = false;
    write_guard(&guard);
}

#[cfg(windows)]
fn strip_still_held(saved: windows::Win32::Foundation::RECT, current: windows::Win32::Foundation::RECT) -> bool {
    let edges = [
        current.left - saved.left,
        current.top - saved.top,
        saved.right - current.right,
        saved.bottom - current.bottom,
    ];
    edges.iter().all(|delta| *delta >= 0) && edges.iter().filter(|delta| **delta > 20).count() == 1
}

#[cfg(windows)]
fn current_work_area() -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};
    let mut area = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(std::ptr::addr_of_mut!(area).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok()
    };
    if ok { Some(area) } else { None }
}

#[cfg(windows)]
fn set_work_area(mut area: windows::Win32::Foundation::RECT) {
    use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_SETWORKAREA, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE};
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some(std::ptr::addr_of_mut!(area).cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}
