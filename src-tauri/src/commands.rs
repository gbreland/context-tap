use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::auth::Auth;
use crate::facts;
use crate::files;
use crate::mux;
use crate::platform::ShellHost;

pub struct AppState {
    pub host: Mutex<Box<dyn ShellHost>>,
    pub auth: Mutex<Auth>,
    pub signing_in: AtomicBool,
}

fn host<'a>(state: &'a State<AppState>) -> MutexGuard<'a, Box<dyn ShellHost>> {
    state.host.lock().unwrap_or_else(|err| err.into_inner())
}

fn auth<'a>(state: &'a State<AppState>) -> MutexGuard<'a, Auth> {
    state.auth.lock().unwrap_or_else(|err| err.into_inner())
}

#[tauri::command]
fn shell_ready(state: State<AppState>) -> bool {
    host(&state).ready()
}

#[tauri::command]
fn list_windows(state: State<AppState>) -> Result<Vec<crate::types::WindowRow>, String> {
    host(&state).list_windows()
}

#[tauri::command]
fn get_capture(state: State<AppState>, app_id: String, now: bool) -> Result<Option<crate::types::Capture>, String> {
    host(&state).get_capture(&app_id, now)
}

#[tauri::command]
fn set_placement(window: WebviewWindow, state: State<AppState>, mode: String, above: bool) -> Result<(), String> {
    host(&state).set_placement(&window, &mode, above)
}

#[tauri::command]
fn get_placement(state: State<AppState>) -> Result<crate::types::Placement, String> {
    host(&state).get_placement()
}

#[tauri::command]
fn set_width(window: WebviewWindow, state: State<AppState>, width: i32) -> Result<(), String> {
    host(&state).set_width(&window, width)
}

#[tauri::command]
fn begin_resize(state: State<AppState>) -> Result<(), String> {
    host(&state).begin_resize()
}

#[tauri::command]
fn finish_resize(state: State<AppState>) -> Result<(), String> {
    host(&state).finish_resize()
}

#[tauri::command]
fn focus_app(state: State<AppState>, app_id: String) -> Result<(), String> {
    host(&state).focus_app(&app_id)
}

#[tauri::command]
fn focus_self(window: WebviewWindow, state: State<AppState>) -> Result<(), String> {
    host(&state).focus_self(&window)
}

#[tauri::command]
fn terminal_state(state: State<AppState>, app_id: String, pid: u32, lines: u32) -> Result<Option<crate::types::TerminalState>, String> {
    host(&state).terminal_state(&app_id, pid, lines)
}

#[tauri::command]
fn insert_text(state: State<AppState>, app_id: String, pane_id: String, text: String) -> Result<(), String> {
    host(&state).insert_text(&app_id, &pane_id, &text)
}

#[tauri::command]
fn capture_pane(pane_id: String, lines: u32) -> Result<String, String> {
    mux::capture_pane(&pane_id, lines)
}

#[tauri::command]
fn write_tty(tty: String, text: String) -> bool {
    mux::write_tty(&tty, &text)
}

#[tauri::command]
fn kill_winch(pid: u32) {
    mux::kill_winch(pid)
}

#[tauri::command]
fn shell_end(pid: u32) -> Option<crate::types::ShellEnd> {
    mux::shell_end(pid)
}

#[tauri::command]
fn ensure_helper(shell: String, body: String) -> Result<(), String> {
    files::ensure_helper(&shell, &body)
}

#[tauri::command]
fn helper_fresh(pid: u32, shell: String) -> bool {
    files::helper_fresh(pid, &shell)
}

#[tauri::command]
fn write_pending(pid: u32, id: String, count: u32) -> Result<(), String> {
    files::write_pending(pid, &id, count)
}

#[derive(Serialize)]
struct RunStatus {
    id: String,
    code: i32,
}

#[tauri::command]
fn read_status(pid: u32) -> Option<RunStatus> {
    files::read_status(pid).map(|(id, code)| RunStatus { id, code })
}

#[tauri::command]
fn clear_status(pid: u32) {
    files::clear_status(pid)
}

#[tauri::command]
fn read_data(name: String) -> Result<String, String> {
    files::read_data(&name)
}

#[tauri::command]
fn write_data(name: String, text: String) -> Result<(), String> {
    files::write_data(&name, &text)
}

#[tauri::command]
fn host_facts() -> facts::Facts {
    facts::collect()
}

#[tauri::command]
fn mux_name() -> String {
    mux::mux_bin()
}

#[tauri::command]
fn build_info() -> String {
    format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("CONTEXT_TAP_BUILD"))
}

#[tauri::command]
fn auth_profile(state: State<AppState>) -> crate::auth::Profile {
    auth(&state).profile()
}

#[tauri::command]
fn sign_in(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    if state.signing_in.swap(true, Ordering::SeqCst) {
        return Err("Sign in is already in progress.".into());
    }
    let (url, pending) = match auth(&state).start_sign_in() {
        Ok(value) => value,
        Err(err) => {
            state.signing_in.store(false, Ordering::SeqCst);
            return Err(err);
        }
    };
    if let Err(err) = {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_url(url, None::<&str>).map_err(|err| err.to_string())
    } {
        state.signing_in.store(false, Ordering::SeqCst);
        return Err(err);
    }
    let app2 = app.clone();
    std::thread::spawn(move || {
        let result = pending.wait().and_then(|login| {
            let state = app2.state::<AppState>();
            let profile = auth(&state).finish_sign_in(login);
            profile
        });
        app2.state::<AppState>().signing_in.store(false, Ordering::SeqCst);
        match result {
            Ok(_) => { let _ = app2.emit("signed-in", ()); }
            Err(err) => { let _ = app2.emit("sign-in-failed", err); }
        }
    });
    Ok(())
}

#[tauri::command]
fn sign_out(state: State<AppState>) {
    auth(&state).sign_out()
}

#[tauri::command]
fn clipboard_text() -> crate::clipboard::ClipText {
    crate::clipboard::read()
}

#[tauri::command]
fn set_hover_zones(zones: Vec<crate::platform::HoverZone>) {
    crate::platform::set_hover_zones(zones);
}

#[tauri::command]
fn list_models(state: State<AppState>) -> Result<Vec<crate::auth::ModelRow>, String> {
    auth(&state).list_models()
}

#[tauri::command]
async fn stream_reply(
    app: AppHandle,
    model: String,
    input: serde_json::Value,
    cache_key: String,
) -> Result<crate::auth::Usage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let reply = auth(&state).stream_reply(&app, &model, input, &cache_key);
        reply
    }).await.map_err(|err| err.to_string())?
}

pub fn handlers() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        shell_ready,
        list_windows,
        get_capture,
        set_placement,
        get_placement,
        set_width,
        begin_resize,
        finish_resize,
        focus_app,
        focus_self,
        terminal_state,
        insert_text,
        capture_pane,
        write_tty,
        kill_winch,
        shell_end,
        ensure_helper,
        helper_fresh,
        write_pending,
        read_status,
        clear_status,
        read_data,
        write_data,
        host_facts,
        mux_name,
        build_info,
        auth_profile,
        sign_in,
        sign_out,
        list_models,
        stream_reply,
        clipboard_text,
        set_hover_zones,
    ]
}
