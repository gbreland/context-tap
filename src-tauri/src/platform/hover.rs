use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{define_class, msg_send, AnyThread, MainThreadMarker};
use objc2_app_kit::{NSCursor, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;

use super::HoverZone;

const ARROW: u8 = 0;
const POINTER: u8 = 1;
const TEXT: u8 = 2;
const EW: u8 = 3;
const EAST: u8 = 4;
const WEST: u8 = 5;
const NS_RESIZE: u8 = 6;
const NORTH: u8 = 7;
const SOUTH: u8 = 8;
const OPEN: u8 = 9;
const CLOSED: u8 = 10;
const CROSS: u8 = 11;
const DENY: u8 = 12;

#[derive(Clone, Copy)]
struct Spot {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    kind: u8,
}

struct LiveAreas {
    view: *mut NSView,
    areas: Vec<Retained<NSTrackingArea>>,
}

unsafe impl Send for LiveAreas {}

static ZONES: Mutex<Vec<Spot>> = Mutex::new(Vec::new());
static WINDOW: OnceLock<WebviewWindow> = OnceLock::new();
static LIVE: Mutex<LiveAreas> = Mutex::new(LiveAreas {
    view: std::ptr::null_mut(),
    areas: Vec::new(),
});

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "CTHoverCursor"]
    struct HoverCursor;

    impl HoverCursor {
        #[unsafe(method(cursorUpdate:))]
        fn cursor_update(&self, event: &NSEvent) {
            show_cursor(kind_from_event(event));
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            show_cursor(kind_from_event(event));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, event: &NSEvent) {
            if kind_from_event(event) == ARROW {
                show_cursor(ARROW);
            }
        }
    }

    unsafe impl NSObjectProtocol for HoverCursor {}
);

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn _CGSDefaultConnection() -> i32;
    fn CGSSetConnectionProperty(cid: i32, target: i32, key: *const AnyObject, value: *const std::ffi::c_void) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: *const std::ffi::c_void;
}

fn allow_background_cursor() {
    let key = objc2_foundation::NSString::from_str("SetsCursorInBackground");
    unsafe {
        let cid = _CGSDefaultConnection();
        CGSSetConnectionProperty(cid, cid, Retained::as_ptr(&key).cast(), kCFBooleanTrue);
    }
}

pub fn install(window: &WebviewWindow) {
    allow_background_cursor();
    let _ = WINDOW.set(window.clone());
    if let Ok(raw) = window.ns_window() {
        if !raw.is_null() {
            let ns_window: &NSWindow = unsafe { &*raw.cast() };
            ns_window.setAcceptsMouseMovedEvents(true);
        }
    }
    rebuild();
    let later = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        let ui = later.clone();
        let _ = later.run_on_main_thread(move || {
            let _ = ui;
            rebuild();
        });
    });
}

pub fn set_zones(zones: Vec<HoverZone>) {
    let spots = zones
        .into_iter()
        .filter_map(|zone| {
            let kind = kind_of(&zone.cursor)?;
            if zone.w < 1.0 || zone.h < 1.0 {
                return None;
            }
            Some(Spot {
                x: zone.x,
                y: zone.y,
                w: zone.w,
                h: zone.h,
                kind,
            })
        })
        .collect();
    *ZONES.lock().unwrap_or_else(|err| err.into_inner()) = spots;
    let Some(window) = WINDOW.get() else {
        return;
    };
    let ui = window.clone();
    let _ = ui.run_on_main_thread(rebuild);
}

fn rebuild() {
    clear_areas();
    let Some(window) = WINDOW.get() else {
        return;
    };
    let Ok(raw) = window.ns_window() else {
        return;
    };
    if raw.is_null() {
        return;
    }
    let ns_window: &NSWindow = unsafe { &*raw.cast() };
    let Some(view) = find_content(ns_window) else {
        return;
    };
    let spots = ZONES.lock().unwrap_or_else(|err| err.into_inner()).clone();
    let owner = unsafe { &*Retained::as_ptr(&hover_owner()).cast::<AnyObject>() };
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::CursorUpdate
        | NSTrackingAreaOptions::ActiveAlways;
    let mut areas = Vec::with_capacity(spots.len());
    for spot in spots {
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                zone_rect(&view, spot),
                options,
                Some(owner),
                None,
            )
        };
        view.addTrackingArea(&area);
        areas.push(area);
    }
    let mut live = LIVE.lock().unwrap_or_else(|err| err.into_inner());
    live.view = Retained::as_ptr(&view) as *mut NSView;
    live.areas = areas;
}

fn clear_areas() {
    let mut live = LIVE.lock().unwrap_or_else(|err| err.into_inner());
    if live.view.is_null() {
        live.areas.clear();
        return;
    }
    let view = unsafe { &*live.view };
    for area in live.areas.drain(..) {
        view.removeTrackingArea(&area);
    }
    live.view = std::ptr::null_mut();
}

fn hover_owner() -> Retained<HoverCursor> {
    static OWNER: OnceLock<Retained<HoverCursor>> = OnceLock::new();
    OWNER
        .get_or_init(|| unsafe { msg_send![super(HoverCursor::alloc().set_ivars(())), init] })
        .clone()
}

fn show_cursor(kind: u8) {
    cursor(kind).set();
}

fn kind_from_event(event: &NSEvent) -> u8 {
    let Some(mtm) = MainThreadMarker::new() else {
        return ARROW;
    };
    let Some(window) = event.window(mtm) else {
        return ARROW;
    };
    let Some(view) = find_content(&window) else {
        return ARROW;
    };
    let local = view.convertPoint_fromView(event.locationInWindow(), None);
    let bounds = view.bounds();
    let y = if view.isFlipped() {
        local.y
    } else {
        bounds.size.height - local.y
    };
    kind_at(local.x, y)
}

fn kind_at(x: f64, y: f64) -> u8 {
    let zones = ZONES.lock().unwrap_or_else(|err| err.into_inner());
    for zone in zones.iter().rev() {
        if x >= zone.x && y >= zone.y && x < zone.x + zone.w && y < zone.y + zone.h {
            return zone.kind;
        }
    }
    ARROW
}

fn zone_rect(view: &NSView, zone: Spot) -> NSRect {
    let height = view.bounds().size.height;
    let y = if view.isFlipped() {
        zone.y
    } else {
        height - zone.y - zone.h
    };
    NSRect {
        origin: NSPoint { x: zone.x, y },
        size: NSSize { width: zone.w, height: zone.h },
    }
}

fn kind_of(cursor: &str) -> Option<u8> {
    Some(match cursor {
        "pointer" | "copy" | "alias" | "context-menu" => POINTER,
        "text" | "vertical-text" => TEXT,
        "ew-resize" | "col-resize" => EW,
        "e-resize" => EAST,
        "w-resize" => WEST,
        "ns-resize" | "row-resize" => NS_RESIZE,
        "n-resize" => NORTH,
        "s-resize" => SOUTH,
        "grab" | "all-scroll" | "move" => OPEN,
        "grabbing" => CLOSED,
        "crosshair" => CROSS,
        "not-allowed" | "no-drop" => DENY,
        _ => return None,
    })
}

#[allow(deprecated)]
fn cursor(kind: u8) -> Retained<NSCursor> {
    match kind {
        POINTER => NSCursor::pointingHandCursor(),
        TEXT => NSCursor::IBeamCursor(),
        EW => NSCursor::resizeLeftRightCursor(),
        EAST => NSCursor::resizeRightCursor(),
        WEST => NSCursor::resizeLeftCursor(),
        NS_RESIZE => NSCursor::resizeUpDownCursor(),
        NORTH => NSCursor::resizeUpCursor(),
        SOUTH => NSCursor::resizeDownCursor(),
        OPEN => NSCursor::openHandCursor(),
        CLOSED => NSCursor::closedHandCursor(),
        CROSS => NSCursor::crosshairCursor(),
        DENY => NSCursor::operationNotAllowedCursor(),
        _ => NSCursor::arrowCursor(),
    }
}

fn find_content(window: &NSWindow) -> Option<Retained<NSView>> {
    let content = window.contentView()?;
    find_named(&content, "WKContentView")
        .or_else(|| find_named(&content, "WebView"))
        .or(Some(content))
}

fn find_named(view: &NSView, needle: &str) -> Option<Retained<NSView>> {
    let name = class_name(view);
    if name.contains(needle) && !name.contains("Parent") {
        let ptr = view as *const NSView as *mut NSView;
        return unsafe { Retained::retain(ptr) };
    }
    for sub in view.subviews().iter() {
        if let Some(found) = find_named(&sub, needle) {
            return Some(found);
        }
    }
    None
}

fn class_name(view: &NSView) -> String {
    view.class().name().to_string_lossy().into_owned()
}
