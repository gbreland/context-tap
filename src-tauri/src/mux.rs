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
    static BIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(path) = BIN.get() {
        return path.clone();
    }
    let resolved = resolve_mux_bin();
    if Path::new(&resolved).is_file() {
        let _ = BIN.set(resolved.clone());
    }
    resolved
}

fn resolve_mux_bin() -> String {
    #[cfg(windows)]
    {
        if let Some(path) = find_exe("psmux") {
            return path;
        }
        if let Some(path) = winget_psmux() {
            return path;
        }
    }
    find_exe("tmux").unwrap_or_else(|| "tmux".into())
}

#[cfg(windows)]
fn winget_psmux() -> Option<String> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let root = Path::new(&local).join("Microsoft").join("WinGet");
    if let Some(path) = mux_exe_in(&root.join("Links")) {
        return Some(path);
    }
        let packages = root.join("Packages");
    for entry in fs::read_dir(packages).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with("marlocarlo.psmux") {
            continue;
        }
        if let Some(exe) = nested_mux_exe(&entry.path()) {
            return Some(exe);
        }
    }
    None
}

#[cfg(windows)]
fn nested_mux_exe(dir: &Path) -> Option<String> {
    if let Some(path) = mux_exe_in(dir) {
        return Some(path);
    }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if !kind.is_dir() {
            continue;
        }
        if let Some(path) = mux_exe_in(&entry.path()) {
            return Some(path);
        }
    }
    None
}

#[cfg(windows)]
fn mux_exe_in(dir: &Path) -> Option<String> {
    for name in ["psmux.exe", "tmux.exe"] {
        let path = dir.join(name);
        if path.is_file() {
            return Some(path.to_string_lossy().into_owned());
        }
    }
    None
}

fn find_exe(name: &str) -> Option<String> {
    let process = std::env::var("PATH").unwrap_or_default();
    if let Some(path) = find_on_path(name, &process) {
        return Some(path);
    }
    #[cfg(windows)]
    {
        let user = reg_path(r"HKCU\Environment");
        let machine = reg_path(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
        if let Some(path) = find_on_path(name, &format!("{machine};{user}")) {
            return Some(path);
        }
    }
    None
}

fn find_on_path(name: &str, path: &str) -> Option<String> {
    for dir in std::env::split_paths(path) {
        for file in [format!("{name}.exe"), name.to_string()] {
            let candidate = dir.join(&file);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

#[cfg(windows)]
fn reg_path(key: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    };
    let (root, subkey) = if let Some(rest) = key.strip_prefix(r"HKCU\") {
        (HKEY_CURRENT_USER, rest)
    } else if let Some(rest) = key.strip_prefix(r"HKLM\") {
        (HKEY_LOCAL_MACHINE, rest)
    } else {
        return String::new();
    };
    let subkey: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = "Path".encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.0 != 0 {
        return String::new();
    }
    let chars = (bytes as usize / 2).saturating_sub(1);
    String::from_utf16_lossy(&buf[..chars.min(buf.len())])
}

fn run_mux(args: &[String]) -> Result<String, String> {
    let bin = mux_bin();
    let mut cmd = Command::new(&bin);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output()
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
    #[cfg(target_os = "macos")]
    {
        return mac_ppid(pid);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let text = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        parent_pid_stat(&text)
    }
}

#[cfg(target_os = "macos")]
fn mac_ps(pid: u32, field: &str) -> Option<String> {
    let output = Command::new("ps")
        .args(["-o", &format!("{field}="), "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(target_os = "macos")]
fn mac_ppid(pid: u32) -> u32 {
    mac_ps(pid, "ppid").and_then(|text| text.parse().ok()).unwrap_or(0)
}

#[cfg(any(target_os = "macos", test))]
fn is_mac_terminal(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name).trim();
    matches!(
        base.to_ascii_lowercase().as_str(),
        "terminal"
            | "iterm2"
            | "warp"
            | "ghostty"
            | "alacritty"
            | "kitty"
            | "wezterm"
            | "wezterm-gui"
            | "hyper"
    )
}

#[cfg(not(any(windows, target_os = "macos")))]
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
struct ProcInfo {
    parent: u32,
    exe: String,
}

#[cfg(windows)]
fn windows_parent(pid: u32) -> u32 {
    proc_info(pid).map(|info| info.parent).unwrap_or(0)
}

#[cfg(windows)]
fn proc_info(pid: u32) -> Option<ProcInfo> {
    use std::mem::size_of;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, std::ptr::addr_of_mut!(entry)).is_err() {
            let _ = CloseHandle(snap);
            return None;
        }
        let found = loop {
            if entry.th32ProcessID == pid {
                break Some(ProcInfo {
                    parent: entry.th32ParentProcessID,
                    exe: utf16_text(&entry.szExeFile),
                });
            }
            if Process32NextW(snap, std::ptr::addr_of_mut!(entry)).is_err() {
                break None;
            }
        };
        let _ = CloseHandle(snap);
        found
    }
}

#[cfg(windows)]
fn utf16_text(buf: &[u16]) -> String {
    let end = buf.iter().position(|unit| *unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(any(windows, test))]
fn exe_base(name: &str) -> &str {
    name.rsplit(['\\', '/']).next().unwrap_or(name)
}

#[cfg(any(windows, test))]
fn is_console_host_exe(name: &str) -> bool {
    let base = exe_base(name);
    base.eq_ignore_ascii_case("conhost.exe") || base.eq_ignore_ascii_case("openconsole.exe")
}

#[cfg(windows)]
fn is_shell_exe(name: &str) -> bool {
    let base = exe_base(name);
    base.eq_ignore_ascii_case("powershell.exe")
        || base.eq_ignore_ascii_case("pwsh.exe")
        || base.eq_ignore_ascii_case("cmd.exe")
}

#[cfg(windows)]
fn is_terminal_exe(name: &str) -> bool {
    let base = exe_base(name);
    base.eq_ignore_ascii_case("windowsterminal.exe") || base.eq_ignore_ascii_case("wt.exe")
}

fn window_pids_match(window_pids: &[u32], client_ancestors: &[u32]) -> bool {
    window_pids.iter().any(|pid| *pid > 0 && client_ancestors.contains(pid))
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

fn window_match_pids(window_pid: u32) -> Vec<u32> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut pids = vec![window_pid];
    #[cfg(windows)]
    {
        let mut current = window_pid;
        for _ in 0..3 {
            let Some(info) = proc_info(current) else { break };
            if info.parent == 0 || !is_console_host_exe(&info.exe) {
                break;
            }
            pids.push(info.parent);
            current = info.parent;
        }
    }
    pids
}

fn shell_window(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let Some(info) = proc_info(pid) else { return false };
        if is_shell_exe(&info.exe) || is_terminal_exe(&info.exe) {
            return true;
        }
        if is_console_host_exe(&info.exe) {
            if let Some(parent) = proc_info(info.parent) {
                return is_shell_exe(&parent.exe) || is_terminal_exe(&parent.exe);
            }
        }
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        let Some(name) = mac_ps(pid, "comm") else { return false };
        return is_mac_terminal(&name);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = pid;
        false
    }
}

fn client_for_window(clients: &[Client], window_pid: u32) -> Option<&Client> {
    if window_pid == 0 {
        return None;
    }
    let window_pids = window_match_pids(window_pid);
    let matches: Vec<&Client> = clients
        .iter()
        .filter(|client| window_pids_match(&window_pids, &ancestors(client.pid)))
        .collect();
    if matches.is_empty() {
        if clients.len() == 1 && shell_window(window_pid) {
            return Some(&clients[0]);
        }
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
            let (pid, at_prompt) = prompt_target(found.pid, &found.tty);
            return Some(ShellEnd {
                tty: found.tty,
                pid,
                shell: shell_kind(pid, &found.shell),
                pane_id: found.pane_id,
                at_prompt,
            });
        }
    }
    find_shell(window_pid, 0).map(|found| ShellEnd {
        shell: shell_kind(found.pid, &found.shell),
        at_prompt: true,
        ..found
    })
}

#[cfg(target_os = "macos")]
fn is_prompt_shell(comm: &str) -> bool {
    matches!(shell_name(comm), "zsh" | "bash" | "fish" | "sh" | "dash")
}

fn prompt_target(pane_pid: u32, tty: &str) -> (u32, bool) {
    #[cfg(target_os = "macos")]
    {
        if let Some(fg) = foreground_pid(tty) {
            let mut pid = fg;
            for _ in 0..16 {
                if pid == 0 {
                    break;
                }
                if is_prompt_shell(&comm_of(pid)) {
                    return (pid, pid == fg);
                }
                if pid == pane_pid {
                    break;
                }
                let parent = parent_of(pid);
                if parent == 0 || parent == pid {
                    break;
                }
                pid = parent;
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = tty;
    }
    (pane_pid, true)
}

#[cfg(target_os = "macos")]
fn foreground_pid(tty: &str) -> Option<u32> {
    let name = tty.rsplit('/').next().unwrap_or(tty).trim();
    if name.is_empty() {
        return None;
    }
    let output = Command::new("ps")
        .args(["-t", name, "-o", "pid=,tpgid="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let pid = parts.next()?.parse::<u32>().ok()?;
        let group = parts.next()?.parse::<u32>().ok()?;
        if pid != 0 && pid == group {
            return Some(pid);
        }
    }
    None
}

fn shell_kind(pid: u32, command: &str) -> String {
    let comm = comm_of(pid);
    let left = shell_name(&comm).to_ascii_lowercase();
    let right = shell_name(command).to_ascii_lowercase();
    for name in [&left, &right] {
        if name == "fish" {
            return "fish".into();
        }
        if name == "zsh" {
            return "zsh".into();
        }
        if name == "powershell" || name == "pwsh" {
            return "powershell".into();
        }
    }
    "bash".into()
}

fn shell_name(name: &str) -> &str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let base = base.strip_prefix('-').unwrap_or(base);
    if base.len() > 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        return &base[..base.len() - 4];
    }
    base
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
            at_prompt: true,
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
            at_prompt: true,
        })
    }
}

fn comm_of(pid: u32) -> String {
    #[cfg(target_os = "macos")]
    {
        return mac_ps(pid, "comm")
            .map(|text| text.rsplit('/').next().unwrap_or(&text).trim().to_string())
            .unwrap_or_default();
    }
    #[cfg(not(target_os = "macos"))]
    {
        fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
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

#[cfg(test)]
mod tests {
    use super::{is_console_host_exe, window_pids_match};

    #[test]
    fn console_host_names() {
        assert!(is_console_host_exe("conhost.exe"));
        assert!(is_console_host_exe(r"C:\Windows\System32\OpenConsole.exe"));
        assert!(!is_console_host_exe("powershell.exe"));
        assert!(!is_console_host_exe("WindowsTerminal.exe"));
    }

    #[test]
    fn shell_binary_names() {
        assert_eq!(super::shell_name("zsh"), "zsh");
        assert_eq!(super::shell_name("-zsh"), "zsh");
        assert_eq!(super::shell_name("/bin/zsh"), "zsh");
        assert_eq!(super::shell_name("fish"), "fish");
        assert_eq!(super::shell_name(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"), "powershell");
        assert_eq!(super::shell_name("pwsh.exe"), "pwsh");
    }

    #[test]
    fn mac_terminal_names() {
        assert!(super::is_mac_terminal("Terminal"));
        assert!(super::is_mac_terminal("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal"));
        assert!(super::is_mac_terminal("iTerm2"));
        assert!(!super::is_mac_terminal("Safari"));
        assert!(!super::is_mac_terminal("Cursor"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_terminal_window_reaches_tmux_client() {
        let Ok(listed) = super::run_mux(&[
            "list-clients".into(),
            "-F".into(),
            "#{client_pid}\t#{session_name}\t#{client_activity}\t#{client_flags}".into(),
        ]) else {
            return;
        };
        let clients = super::parse_clients(&listed);
        let Some(client) = clients.first() else { return };
        let chain = super::ancestors(client.pid);
        let Some(host) = chain.iter().copied().find(|pid| super::shell_window(*pid)) else { return };
        let state = super::context_for_pid(host, 5).unwrap();
        assert!(state.is_some(), "terminal pid {host} did not match tmux client {}", client.pid);
    }

    #[test]
    fn console_window_matches_psmux_client() {
        let client = [60, 40, 10];
        assert!(window_pids_match(&[50, 40], &client));
        assert!(!window_pids_match(&[50], &client));
        assert!(window_pids_match(&[10], &client));
    }
}
