use serde::Serialize;

const CLIP_LIMIT: usize = 12_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipText {
    pub clipboard: String,
    pub primary: String,
}

fn limit(mut text: String) -> String {
    let mut end = text.len().min(CLIP_LIMIT);
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

#[cfg(target_os = "linux")]
pub fn read() -> ClipText {
    use gtk::gdk::{SELECTION_CLIPBOARD, SELECTION_PRIMARY};
    ClipText {
        clipboard: limit(selection_text(&SELECTION_CLIPBOARD)),
        primary: limit(selection_text(&SELECTION_PRIMARY)),
    }
}

#[cfg(target_os = "linux")]
fn selection_text(selection: &gtk::gdk::Atom) -> String {
    gtk::Clipboard::get(selection)
        .wait_for_text()
        .map(|text| text.to_string())
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn read() -> ClipText {
    ClipText {
        clipboard: limit(windows_text()),
        primary: String::new(),
    }
}

#[cfg(windows)]
fn windows_text() -> String {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let text = match GetClipboardData(CF_UNICODETEXT) {
            Ok(handle) => wide_text(HGLOBAL(handle.0)),
            Err(_) => String::new(),
        };
        let _ = CloseClipboard();
        text
    }
}

#[cfg(windows)]
unsafe fn wide_text(memory: windows::Win32::Foundation::HGLOBAL) -> String {
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    let ptr = GlobalLock(memory);
    if ptr.is_null() {
        return String::new();
    }
    let wide = ptr as *const u16;
    let mut len = 0usize;
    while *wide.add(len) != 0 && len < CLIP_LIMIT {
        len += 1;
    }
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(wide, len));
    let _ = GlobalUnlock(memory);
    text
}

#[cfg(target_os = "macos")]
pub fn read() -> ClipText {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    let board = NSPasteboard::generalPasteboard();
    let text = unsafe { board.stringForType(NSPasteboardTypeString) }
        .map(|value| value.to_string())
        .unwrap_or_default();
    ClipText {
        clipboard: limit(text),
        primary: String::new(),
    }
}
