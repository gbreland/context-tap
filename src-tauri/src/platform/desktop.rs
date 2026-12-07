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
            }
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
        let width = width.max(210);
        let mode = {
            let mut cache = self.lock();
            cache.width = width;
            cache.mode.clone()
        };
        if mode != "left" && mode != "right" {
            return Ok(());
        }
        #[cfg(windows)]
        {
            return live_width(window, &mode, width);
        }
        #[cfg(not(windows))]
        {
            let above = self.lock().above;
            apply_placement(window, &self.cache, &mode, above, width)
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
    raise_dock(&state.cache, hwnd);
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
fn apply_placement(window: &WebviewWindow, cache: &Arc<Mutex<Cache>>, mode: &str, above: bool, width: i32) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
    let owner = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let mode = mode.to_string();
    let cache = Arc::clone(cache);
    if unsafe { GetCurrentThreadId() } == owner {
        return place_hwnd(hwnd, &cache, &mode, above, width);
    }
    let raw = hwnd.0 as isize;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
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
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_DESTROY, WM_EXITSIZEMOVE, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_NCHITTEST, WM_SHOWWINDOW,
    };
    let Some(cache) = BAR_CACHE.get() else {
        return call_prev(hwnd, msg, wparam, lparam);
    };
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
            remove_appbar(hwnd, cache);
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
    let border = ((16 * dpi) / 96).max(16) as i32;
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
    remove_appbar(hwnd, cache);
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
        }
        store_placement("off", above);
        unsafe { set_z_order(hwnd, above) };
        emit_placement(cache);
        return;
    }
    let width = (rect.right - rect.left).max(210);
    if let Ok(mut state) = cache.lock() {
        state.width = width;
    }
    let _ = place_hwnd(hwnd, cache, &mode, above, width);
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
fn move_dock(hwnd: windows::Win32::Foundation::HWND, mode: &str, width: i32) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::MoveWindow;
    let info = monitor_info(hwnd).ok_or("The monitor size is not available.")?;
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
