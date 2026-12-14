use std::collections::HashMap;

use tauri::{AppHandle, Emitter, WebviewWindow};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;
use zbus::{proxy, Result as ZResult};

use crate::mux;
use crate::types::{placement_mode, Capture, FocusEvent, Placement, TerminalState, WindowRow};

const NATIVE: &[&str] = &["org.gnome.Ptyxis", "org.gnome.Ptyxis.Devel"];

#[proxy(
    interface = "org.contexttap.ContextTap.Shell1",
    default_service = "org.contexttap.ContextTap.Shell",
    default_path = "/org/contexttap/ContextTap/Shell"
)]
trait Shell1 {
    #[zbus(name = "ListWindows")]
    fn list_windows(&self) -> ZResult<Vec<(String, String, String, bool, u32)>>;

    #[zbus(name = "GetCapture")]
    fn get_capture(&self, app_id: &str) -> ZResult<(Vec<u8>, String, i64)>;

    #[zbus(name = "CaptureNow")]
    fn capture_now(&self, app_id: &str) -> ZResult<(Vec<u8>, String, i64)>;

    #[zbus(name = "SetPlacement")]
    fn set_placement(&self, mode: &str, above: bool) -> ZResult<()>;

    #[zbus(name = "GetPlacement")]
    fn get_placement(&self) -> ZResult<(String, bool)>;

    #[zbus(name = "FocusApp")]
    fn focus_app(&self, app_id: &str) -> ZResult<()>;

    #[zbus(name = "SetWidth")]
    fn set_width(&self, width: i32) -> ZResult<()>;

    #[zbus(name = "BeginResize")]
    fn begin_resize(&self) -> ZResult<()>;

    #[zbus(name = "FinishResize")]
    fn finish_resize(&self) -> ZResult<()>;

    #[zbus(name = "FocusSelf")]
    fn focus_self(&self) -> ZResult<()>;

    #[zbus(signal, name = "FocusChanged")]
    fn focus_changed(&self, app_id: &str, title: &str, previous_app_id: &str) -> ZResult<()>;

    #[zbus(signal, name = "ClipboardChanged")]
    fn clipboard_changed(&self, clipboard: &str, primary: &str) -> ZResult<()>;
}

#[proxy(
    interface = "org.contexttap.ContextTap.Client1",
    default_path = "/org/contexttap/ContextTap/Client"
)]
trait Client1 {
    #[zbus(name = "GetState")]
    fn get_state(&self) -> ZResult<(String, HashMap<String, OwnedValue>)>;

    #[zbus(name = "InsertPending")]
    fn insert_pending(&self, text: &str) -> ZResult<()>;
}

enum ResizeMsg {
    Begin,
    Width(i32),
    End,
}

fn resize_tx() -> &'static std::sync::mpsc::Sender<ResizeMsg> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<ResizeMsg>> = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || resize_worker(rx));
        tx
    })
}

static OWNER: std::sync::OnceLock<Connection> = std::sync::OnceLock::new();

fn resize_worker(rx: std::sync::mpsc::Receiver<ResizeMsg>) {
    let Some(conn) = OWNER.get() else {
        return;
    };
    let Ok(proxy) = Shell1ProxyBlocking::new(conn) else {
        return;
    };
    while let Ok(msg) = rx.recv() {
        apply_resize(&proxy, &rx, msg);
    }
}

fn apply_resize(proxy: &Shell1ProxyBlocking<'_>, rx: &std::sync::mpsc::Receiver<ResizeMsg>, msg: ResizeMsg) {
    match msg {
        ResizeMsg::Begin => {
            let _ = proxy.begin_resize();
        }
        ResizeMsg::End => {
            let _ = proxy.finish_resize();
        }
        ResizeMsg::Width(mut width) => {
            loop {
                match rx.try_recv() {
                    Ok(ResizeMsg::Width(next)) => width = next,
                    Ok(other) => {
                        let _ = proxy.set_width(width);
                        apply_resize(proxy, rx, other);
                        return;
                    }
                    Err(_) => break,
                }
            }
            let _ = proxy.set_width(width);
        }
    }
}

fn dock_mode() -> String {
    let Ok(home) = std::env::var("HOME") else {
        return "left".into();
    };
    let path = std::path::Path::new(&home).join(".local/state/context-tap/placement.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return "left".into();
    };
    if text.contains("\"mode\":\"right\"") || text.contains("\"mode\": \"right\"") {
        "right".into()
    } else if text.contains("\"mode\":\"off\"") || text.contains("\"mode\": \"off\"") {
        "off".into()
    } else {
        "left".into()
    }
}

pub fn stop_edge_resize(window: &WebviewWindow) {
    use std::cell::Cell;
    use std::rc::Rc;

    use gtk::glib::object::{Cast, ObjectExt, ObjectType};
    use gtk::glib::translate::IntoGlib;
    use gtk::prelude::*;
    let Ok(gtk_window) = window.gtk_window() else {
        return;
    };
    let widget = gtk_window.upcast_ref::<gtk::Widget>();
    unsafe {
        let signal_id = gtk::glib::gobject_ffi::g_signal_lookup(
            b"button-press-event\0".as_ptr() as *const _,
            widget.type_().into_glib(),
        );
        if signal_id != 0 {
            gtk::glib::gobject_ffi::g_signal_handlers_disconnect_matched(
                widget.as_ptr() as *mut gtk::glib::gobject_ffi::GObject,
                gtk::glib::gobject_ffi::G_SIGNAL_MATCH_ID,
                signal_id,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
    let gesture = gtk::GestureDrag::new(&gtk_window);
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    gesture.set_button(1);
    #[derive(Clone, Copy)]
    struct ResizeDrag {
        start: i32,
        scale: i32,
        right: bool,
        live: bool,
    }
    let drag = Rc::new(Cell::new(ResizeDrag { start: 0, scale: 1, right: false, live: false }));
    let begin_drag = drag.clone();
    gesture.connect_drag_begin(move |gesture, x, _y| {
        let Some(widget) = gesture.widget() else {
            gesture.set_state(gtk::EventSequenceState::Denied);
            return;
        };
        let scale = widget.scale_factor().max(1);
        let width = widget.allocated_width() / scale;
        let border = 16 * scale;
        let mode = dock_mode();
        let right = mode == "right";
        let on_edge = if right {
            x <= f64::from(border)
        } else {
            mode == "left" && x >= f64::from(width * scale - border)
        };
        if !on_edge {
            gesture.set_state(gtk::EventSequenceState::Denied);
            return;
        }
        begin_drag.set(ResizeDrag { start: width, scale, right, live: true });
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let _ = resize_tx().send(ResizeMsg::Begin);
    });
    let update_drag = drag.clone();
    gesture.connect_drag_update(move |_gesture, offset_x, _offset_y| {
        let state = update_drag.get();
        if !state.live {
            return;
        }
        let delta = if state.right { -offset_x } else { offset_x };
        let next = ((f64::from(state.start) + delta / f64::from(state.scale.max(1))).round() as i32).max(210);
        let _ = resize_tx().send(ResizeMsg::Width(next));
    });
    let end_drag = drag;
    gesture.connect_drag_end(move |_gesture, _offset_x, _offset_y| {
        let state = end_drag.get();
        end_drag.set(ResizeDrag { live: false, ..state });
        if state.live {
            let _ = resize_tx().send(ResizeMsg::End);
        }
    });
    std::mem::forget(gesture);
}

pub struct GnomeShell {
    conn: Option<Connection>,
    owned: bool,
}

impl GnomeShell {
    pub fn open() -> Self {
        let Ok(conn) = Connection::session() else {
            return Self { conn: None, owned: false };
        };
        let owned = conn.request_name(crate::types::ASSISTANT_ID).is_ok();
        if owned {
            let _ = OWNER.set(conn.clone());
        }
        Self { conn: Some(conn), owned }
    }

    fn proxy(&self) -> Result<Shell1ProxyBlocking<'_>, String> {
        let conn = self.conn.as_ref().ok_or("The session bus is not available.")?;
        if !self.owned {
            return Err("Quit the other Context Tap. This app must own org.contexttap.ContextTap.".into());
        }
        Shell1ProxyBlocking::new(conn).map_err(|err| err.to_string())
    }
}

impl super::ShellHost for GnomeShell {
    fn ready(&self) -> bool {
        self.owned
    }

    fn watch_focus(&self, app: AppHandle) {
        let Some(conn) = self.conn.clone() else { return };
        std::thread::spawn(move || {
            let Ok(proxy) = Shell1ProxyBlocking::new(&conn) else { return };
            let Ok(signals) = proxy.receive_focus_changed() else { return };
            for signal in signals {
                let Ok(args) = signal.args() else { continue };
                let _ = app.emit("focus-changed", FocusEvent {
                    app_id: args.app_id.to_string(),
                    title: args.title.to_string(),
                    previous_app_id: args.previous_app_id.to_string(),
                });
            }
        });
    }

    fn watch_clipboard(&self, app: AppHandle) {
        let Some(conn) = self.conn.clone() else { return };
        std::thread::spawn(move || {
            let Ok(proxy) = Shell1ProxyBlocking::new(&conn) else { return };
            let Ok(signals) = proxy.receive_clipboard_changed() else { return };
            for signal in signals {
                let Ok(args) = signal.args() else { continue };
                let _ = app.emit("clipboard-changed", crate::clipboard::ClipText {
                    clipboard: args.clipboard.to_string(),
                    primary: args.primary.to_string(),
                });
            }
        });
    }

    fn list_windows(&self) -> Result<Vec<WindowRow>, String> {
        let rows = self.proxy()?.list_windows().map_err(|err| err.to_string())?;
        Ok(rows.into_iter().map(|(app_id, name, title, focused, pid)| WindowRow {
            app_id, name, title, focused, pid,
        }).collect())
    }

    fn get_capture(&mut self, app_id: &str, now: bool) -> Result<Option<Capture>, String> {
        let proxy = self.proxy()?;
        let result = if now {
            proxy.capture_now(app_id)
        } else {
            proxy.get_capture(app_id)
        };
        match result {
            Ok((png, title, timestamp_us)) if !png.is_empty() => Ok(Some(Capture {
                png_base64: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png),
                title,
                timestamp_us,
            })),
            Ok(_) => Ok(None),
            Err(_) => Ok(None),
        }
    }

    fn set_placement(&mut self, window: &WebviewWindow, mode: &str, above: bool) -> Result<(), String> {
        let placed = self.proxy()?.set_placement(&placement_mode(mode), above).map_err(|err| err.to_string());
        let raised = window.set_always_on_top(above).map_err(|err| err.to_string());
        placed?;
        raised
    }

    fn get_placement(&self) -> Result<Placement, String> {
        let (mode, above) = self.proxy()?.get_placement().map_err(|err| err.to_string())?;
        Ok(Placement { mode: placement_mode(&mode), above })
    }

    fn set_width(&mut self, _window: &WebviewWindow, width: i32) -> Result<(), String> {
        self.proxy()?.set_width(width.max(210)).map_err(|err| err.to_string())
    }

    fn begin_resize(&mut self) -> Result<(), String> {
        self.proxy()?.begin_resize().map_err(|err| err.to_string())
    }

    fn finish_resize(&mut self) -> Result<(), String> {
        self.proxy()?.finish_resize().map_err(|err| err.to_string())
    }

    fn focus_app(&self, app_id: &str) -> Result<(), String> {
        if app_id.is_empty() {
            return Ok(());
        }
        self.proxy()?.focus_app(app_id).map_err(|err| err.to_string())
    }

    fn focus_self(&self, _window: &WebviewWindow) -> Result<(), String> {
        self.proxy()?.focus_self().map_err(|err| err.to_string())
    }

    fn terminal_state(&self, app_id: &str, pid: u32, lines: u32) -> Result<Option<TerminalState>, String> {
        let mut found = mux::context_for_pid(pid, lines)?;
        if let Some(state) = &mut found {
            state.app_id = app_id.to_string();
            if !state.text.trim().is_empty() {
                return Ok(found);
            }
        }
        if NATIVE.contains(&app_id) {
            if let Some(state) = native_state(self.conn.as_ref(), app_id) {
                if !state.text.trim().is_empty() {
                    return Ok(Some(state));
                }
            }
        }
        Ok(found)
    }

    fn insert_text(&self, app_id: &str, pane_id: &str, text: &str) -> Result<(), String> {
        if NATIVE.contains(&app_id) {
            if let Some(conn) = &self.conn {
                if let Ok(proxy) = Client1ProxyBlocking::builder(conn).destination(app_id).and_then(|b| b.build()) {
                    if proxy.insert_pending(text).is_ok() {
                        return Ok(());
                    }
                }
            }
        }
        if !pane_id.is_empty() {
            return mux::send_to_pane(pane_id, text);
        }
        Err("Link an active terminal before running a command.".into())
    }
}

fn native_state(conn: Option<&Connection>, app_id: &str) -> Option<TerminalState> {
    let conn = conn?;
    let proxy = Client1ProxyBlocking::builder(conn).destination(app_id).ok()?.build().ok()?;
    let (text, state) = proxy.get_state().ok()?;
    let kind = value_string(state.get("type"));
    if !kind.is_empty() && kind != "terminal" {
        return None;
    }
    Some(TerminalState {
        text: text.trim().to_string(),
        pane_id: String::new(),
        tty: String::new(),
        pid: 0,
        shell: String::new(),
        source: "native".into(),
        app_id: value_string(state.get("app-id")),
        kind: if kind.is_empty() { "terminal".into() } else { kind },
        version: value_string(state.get("version")),
        title: value_string(state.get("title")),
        directory: value_string(state.get("directory")),
        container: value_string(state.get("container")),
    })
}

fn value_string(value: Option<&OwnedValue>) -> String {
    let Some(value) = value else { return String::new() };
    <&str>::try_from(value).map(str::to_string).unwrap_or_default()
}
