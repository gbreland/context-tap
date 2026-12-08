use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const DATA_FILES: &[&str] = &[
    "chats.json",
    "context-allow.json",
    "layout.json",
    "standing.txt",
];

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("context-tap")
}

pub fn helper_dir() -> PathBuf {
    // The shell hooks in guided.js write under this path on every platform.
    home_dir().join(".local/share/context-tap")
}

fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn ensure(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|err| err.to_string())
}

pub fn read_data(name: &str) -> Result<String, String> {
    let path = data_file(name)?;
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(err.to_string()),
    }
}

pub fn write_data(name: &str, text: &str) -> Result<(), String> {
    let path = data_file(name)?;
    if let Some(parent) = path.parent() {
        ensure(parent)?;
    }
    fs::write(path, text).map_err(|err| err.to_string())
}

fn data_file(name: &str) -> Result<PathBuf, String> {
    if !DATA_FILES.contains(&name) || name.contains('/') || name.contains('\\') {
        return Err("That file is not a Context Tap data file.".into());
    }
    Ok(data_dir().join(name))
}

pub fn ensure_helper(shell: &str, body: &str) -> Result<(), String> {
    let dir = helper_dir();
    ensure(&dir)?;
    let path = helper_path(shell);
    let current = fs::read_to_string(&path).unwrap_or_default();
    if current != body {
        fs::write(path, body).map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn helper_path(shell: &str) -> PathBuf {
    let name = match shell {
        "fish" => "g.fish",
        "zsh" => "g.zsh",
        _ => "g.sh",
    };
    helper_dir().join(name)
}

fn mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|info| info.modified())
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn helper_fresh(pid: u32, shell: &str) -> bool {
    if pid == 0 {
        return false;
    }
    let stamp = mtime(&helper_dir().join("shells").join(pid.to_string()));
    let helper = mtime(&helper_path(shell));
    stamp > 0 && helper > 0 && stamp >= helper
}

pub fn write_pending(pid: u32, id: &str, count: u32) -> Result<(), String> {
    let dir = helper_dir().join("shells");
    ensure(&dir)?;
    fs::write(dir.join(format!("{pid}.pending")), format!("{id} {count}\n")).map_err(|err| err.to_string())
}

pub fn read_status(pid: u32) -> Option<(String, i32)> {
    let text = fs::read_to_string(helper_dir().join("shells").join(format!("{pid}.status"))).ok()?;
    let mut parts = text.trim().split_whitespace();
    let id = parts.next()?.to_string();
    let code = parts.next()?.parse().ok()?;
    if id.len() == 8 && id.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some((id, code))
    } else {
        None
    }
}

pub fn clear_status(pid: u32) {
    let path = helper_dir().join("shells").join(format!("{pid}.status"));
    let _ = fs::remove_file(path);
    let pending = helper_dir().join("shells").join(format!("{pid}.pending"));
    let _ = fs::remove_file(pending);
}
