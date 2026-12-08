use serde::Serialize;

pub const ASSISTANT_ID: &str = "org.contexttap.ContextTap";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRow {
    pub app_id: String,
    pub name: String,
    pub title: String,
    pub focused: bool,
    pub pid: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub png_base64: String,
    pub title: String,
    pub timestamp_us: i64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub mode: String,
    pub above: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalState {
    pub text: String,
    pub pane_id: String,
    pub tty: String,
    pub pid: u32,
    pub shell: String,
    pub source: String,
    pub app_id: String,
    pub kind: String,
    pub version: String,
    pub title: String,
    pub directory: String,
    pub container: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusEvent {
    pub app_id: String,
    pub title: String,
    pub previous_app_id: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellEnd {
    pub tty: String,
    pub pid: u32,
    pub shell: String,
    pub pane_id: String,
    pub at_prompt: bool,
}

pub fn placement_mode(mode: &str) -> String {
    if mode == "left" || mode == "right" || mode == "off" {
        mode.to_string()
    } else {
        "off".to_string()
    }
}

#[allow(dead_code)]
pub fn now_us() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}
