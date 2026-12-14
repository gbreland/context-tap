use tauri::{AppHandle, WebviewWindow};

use crate::types::{Capture, Placement, TerminalState, WindowRow};

pub trait ShellHost: Send {
    fn ready(&self) -> bool;
    fn watch_focus(&self, app: AppHandle);
    fn watch_clipboard(&self, _app: AppHandle) {}
    fn list_windows(&self) -> Result<Vec<WindowRow>, String>;
    fn get_capture(&mut self, app_id: &str, now: bool) -> Result<Option<Capture>, String>;
    fn set_placement(&mut self, window: &WebviewWindow, mode: &str, above: bool) -> Result<(), String>;
    fn get_placement(&self) -> Result<Placement, String>;
    fn set_width(&mut self, window: &WebviewWindow, width: i32) -> Result<(), String>;
    fn begin_resize(&mut self) -> Result<(), String>;
    fn finish_resize(&mut self) -> Result<(), String>;
    fn focus_app(&self, app_id: &str) -> Result<(), String>;
    fn focus_self(&self, window: &WebviewWindow) -> Result<(), String>;
    fn terminal_state(&self, app_id: &str, pid: u32, lines: u32) -> Result<Option<TerminalState>, String>;
    fn insert_text(&self, app_id: &str, pane_id: &str, text: &str) -> Result<(), String>;
    fn remember_close(&mut self, _window: &WebviewWindow) {}
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, target_os = "macos"))]
mod desktop;
#[cfg(target_os = "macos")]
mod hover;
#[cfg(target_os = "macos")]
mod screencapture;

#[derive(serde::Deserialize)]
#[allow(dead_code)]
pub struct HoverZone {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub cursor: String,
}

pub fn enable_inactive_hover(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    hover::install(window);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
    }
}

pub fn set_hover_zones(zones: Vec<HoverZone>) {
    #[cfg(target_os = "macos")]
    hover::set_zones(zones);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = zones;
    }
}

#[cfg(target_os = "linux")]
pub fn stop_edge_resize(window: &WebviewWindow) {
    linux::stop_edge_resize(window);
}

#[cfg(windows)]
pub fn reclaim_desktop_arg() -> bool {
    desktop::reclaim_desktop_arg()
}

#[cfg(windows)]
pub fn reclaim_stale_desktop() {
    desktop::reclaim_stale_desktop();
}

pub fn open() -> Box<dyn ShellHost> {
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::GnomeShell::open())
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        Box::new(desktop::DesktopShell::open())
    }
}
