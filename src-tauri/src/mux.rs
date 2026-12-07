use std::fs;
use std::path::Path;
use std::process::Command;

use crate::types::{ShellEnd, TerminalState};

struct Client {
    pid: u32,
    session: String,
    activity: i64,
    flags: String,
}

struct Pane {
    id: String,
    directory: String,
    command: String,
    tty: String,
    pid: u32,
    title: String,
    active: bool,
}

pub fn mux_bin() -> String {
    if cfg!(windows) && which("psmux") {
        return "psmux".into();
    }
    "tmux".into()
}

fn which(name: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file() || dir.join(format!("{name}.exe")).is_file()
    })
}

fn run_mux(args: &[String]) -> Result<String, String> {
    let bin = mux_bin();
    let output = Command::new(&bin)
        .args(args)
        .output()
        .map_err(|_| format!("{bin} is not available."))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        let message = if err.trim().is_empty() { out } else { err };
        return Err(if message.trim().is_empty() {
            format!("{bin} failed.")
        } else {
            message.trim().to_string()
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parent_of(pid: u32) -> u32 {
    if pid == 0 {
        return 0;
    }
    #[cfg(windows)]
    {
        return windows_parent(pid);
    }
    #[cfg(not(windows))]
    {
        let text = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        parent_pid_stat(&text)
    }
}

#[cfg(not(windows))]
fn parent_pid_stat(text: &str) -> u32 {
    let Some(end) = text.rfind(')') else {
        return 0;
    };
    let rest = text[end + 1..].trim();
    let mut parts = rest.split_whitespace();
    let _state = parts.next();
    parts.next().and_then(|v| v.parse().ok()).unwrap_or(0)
}

#[cfg(windows)]
fn windows_parent(pid: u32) -> u32 {
    use std::mem::size_of;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return 0;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, std::ptr::addr_of_mut!(entry)).is_err() {
            return 0;
        }
        loop {
            if entry.th32ProcessID == pid {
                return entry.th32ParentProcessID;
            }
            if Process32NextW(snap, std::ptr::addr_of_mut!(entry)).is_err() {
                break;
            }
        }
    }
    0
}

fn ancestors(pid: u32) -> Vec<u32> {
    let mut seen = std::collections::HashSet::new();
    let mut chain = Vec::new();
    let mut current = pid;
    while current > 0 && seen.insert(current) {
        chain.push(current);
        current = parent_of(current);
    }
    chain
}

fn parse_clients(text: &str) -> Vec<Client> {
    let mut clients = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let Ok(pid) = parts[0].parse::<u32>() else { continue };
        if pid == 0 || parts[1].is_empty() {
            continue;
        }
        clients.push(Client {
            pid,
            session: parts[1].to_string(),
            activity: parts.get(2).and_then(|v| v.parse().ok()).unwrap_or(0),
            flags: parts.get(3..).map(|p| p.join("\t")).unwrap_or_default(),
        });
    }
    clients
}

fn client_for_window(clients: &[Client], window_pid: u32) -> Option<&Client> {
    if window_pid == 0 {
        return None;
    }
    let matches: Vec<&Client> = clients
        .iter()
        .filter(|client| ancestors(client.pid).contains(&window_pid))
        .collect();
    if matches.is_empty() {
        return None;
    }
    if matches.len() == 1 {
        return Some(matches[0]);
    }
    let focused: Vec<&Client> = matches
        .iter()
        .copied()
        .filter(|client| client.flags.split(',').any(|flag| flag == "focused"))
        .collect();
    if focused.len() == 1 {
        return Some(focused[0]);
    }
    matches.into_iter().max_by_key(|client| client.activity)
}

fn parse_active_pane(text: &str) -> Option<Pane> {
    let mut fallback = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }
        let pane = if parts.len() >= 7 {
            Pane {
                id: parts[0].to_string(),
                directory: parts[2].to_string(),
                command: parts[3].to_string(),
                tty: parts[4].to_string(),
                pid: parts[5].parse().unwrap_or(0),
                title: parts[6..].join("\t"),
                active: parts[1] == "1",
            }
        } else if parts.len() >= 5 {
            Pane {
                id: parts[0].to_string(),
                directory: parts[2].to_string(),
                command: parts[3].to_string(),
                tty: String::new(),
                pid: 0,
                title: parts[4..].join("\t"),
                active: parts[1] == "1",
            }
        } else {
            Pane {
                id: parts[0].to_string(),
                directory: parts.get(2).unwrap_or(&"").to_string(),
                command: String::new(),
                tty: String::new(),
                pid: 0,
                title: parts.get(3..).map(|p| p.join("\t")).unwrap_or_default(),
                active: parts.get(1).copied() == Some("1"),
            }
        };
        if pane.active {
            return Some(pane);
        }
        if fallback.is_none() {
            fallback = Some(pane);
        }
    }
    fallback
}

pub fn context_for_pid(window_pid: u32, lines: u32) -> Result<Option<TerminalState>, String> {
    if window_pid == 0 {
        return Ok(None);
    }
    let listed = match run_mux(&[
        "list-clients".into(),
        "-F".into(),
        "#{client_pid}\t#{session_name}\t#{client_activity}\t#{client_flags}".into(),
    ]) {
        Ok(text) => text,
        Err(_) => return Ok(None),
    };
    let clients = parse_clients(&listed);
    let Some(client) = client_for_window(&clients, window_pid) else {
        return Ok(None);
    };
    let panes = match run_mux(&[
        "list-panes".into(),
        "-t".into(),
        client.session.clone(),
        "-F".into(),
        "#{pane_id}\t#{pane_active}\t#{pane_current_path}\t#{pane_current_command}\t#{pane_tty}\t#{pane_pid}\t#{pane_title}".into(),
    ]) {
        Ok(text) => text,
        Err(_) => return Ok(None),
    };
    let Some(pane) = parse_active_pane(&panes) else {
        return Ok(None);
    };
    let text = capture_pane(&pane.id, lines).unwrap_or_default();
    Ok(Some(TerminalState {
        text,
        pane_id: pane.id,
        tty: pane.tty,
        pid: pane.pid,
        shell: pane.command.clone(),
        source: mux_bin(),
        app_id: String::new(),
        kind: "terminal".into(),
        version: String::new(),
        title: pane.title,
        directory: pane.directory,
        container: String::new(),
    }))
}

pub fn capture_pane(pane_id: &str, lines: u32) -> Result<String, String> {
    if pane_id.is_empty() {
        return Ok(String::new());
    }
    let count = lines.max(1);
    let text = run_mux(&[
        "capture-pane".into(),
        "-p".into(),
        "-t".into(),
        pane_id.into(),
        "-S".into(),
        format!("-{count}"),
    ])?;
    Ok(text.trim().to_string())
}

pub fn send_to_pane(pane_id: &str, text: &str) -> Result<(), String> {
    if pane_id.is_empty() || text.is_empty() {
        return Ok(());
    }
    let body = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = body.split('\n').collect();
    for (index, line) in lines.iter().enumerate() {
        if !line.is_empty() {
            run_mux(&[
                "send-keys".into(),
                "-t".into(),
                pane_id.into(),
                "-l".into(),
                "--".into(),
                (*line).into(),
            ])?;
        }
        if index + 1 < lines.len() {
            run_mux(&["send-keys".into(), "-t".into(), pane_id.into(), "Enter".into()])?;
        }
    }
    Ok(())
}

pub fn shell_end(window_pid: u32) -> Option<ShellEnd> {
    if let Ok(Some(found)) = context_for_pid(window_pid, 50) {
        if !found.tty.is_empty() && found.pid > 0 {
            return Some(ShellEnd {
                tty: found.tty,
                pid: found.pid,
                shell: shell_kind(found.pid, &found.shell),
                pane_id: found.pane_id,
            });
        }
    }
    find_shell(window_pid, 0).map(|found| ShellEnd {
        shell: shell_kind(found.pid, &found.shell),
        ..found
    })
}

fn shell_kind(pid: u32, command: &str) -> String {
    let comm = comm_of(pid);
    if comm == "fish" || command == "fish" {
        "fish".into()
    } else {
        "bash".into()
    }
}

fn find_shell(pid: u32, depth: u32) -> Option<ShellEnd> {
    if pid == 0 || depth > 4 {
        return None;
    }
    let comm = comm_of(pid);
    let tty = pts_of(pid);
    if !tty.is_empty() && matches!(comm.as_str(), "bash" | "fish" | "zsh" | "sh" | "dash") {
        return Some(ShellEnd {
            tty,
            pid,
            shell: comm,
            pane_id: String::new(),
        });
    }
    for child in child_pids(pid) {
        if let Some(found) = find_shell(child, depth + 1) {
            return Some(found);
        }
    }
    if tty.is_empty() {
        None
    } else {
        Some(ShellEnd {
            tty,
            pid,
            shell: if comm.is_empty() { "bash".into() } else { comm },
            pane_id: String::new(),
        })
    }
}

fn comm_of(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn pts_of(pid: u32) -> String {
    let link = fs::read_link(format!("/proc/{pid}/fd/0")).unwrap_or_default();
    let text = link.to_string_lossy();
    if is_tty(&text) { text.into_owned() } else { String::new() }
}

fn child_pids(pid: u32) -> Vec<u32> {
    let path = format!("/proc/{pid}/task/{pid}/children");
    fs::read_to_string(path)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|item| item.parse().ok())
        .collect()
}

pub fn is_tty(tty: &str) -> bool {
    let Some(rest) = tty.strip_prefix("/dev/") else {
        return false;
    };
    if let Some(num) = rest.strip_prefix("pts/") {
        return !num.is_empty() && num.chars().all(|ch| ch.is_ascii_digit());
    }
    if let Some(num) = rest.strip_prefix("ttys") {
        return !num.is_empty() && num.chars().all(|ch| ch.is_ascii_digit());
    }
    false
}

pub fn write_tty(tty: &str, text: &str) -> bool {
    if !is_tty(tty) {
        return false;
    }
    use std::io::Write;
    let Ok(mut file) = fs::OpenOptions::new().write(true).append(true).open(Path::new(tty)) else {
        return false;
    };
    file.write_all(text.as_bytes()).is_ok()
}

pub fn kill_winch(pid: u32) {
    if pid < 2 || cfg!(windows) {
        return;
    }
    let _ = Command::new("kill").args(["-WINCH", &pid.to_string()]).status();
}
