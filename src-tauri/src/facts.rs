use std::process::Command;

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    pub host: String,
    pub packages: String,
    pub graphics: String,
}

pub fn collect() -> Facts {
    Facts {
        host: host_text(),
        packages: package_text(),
        graphics: graphics_text(),
    }
}

fn output(program: &str, args: &[&str]) -> String {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

fn host_text() -> String {
    let mut lines = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        if !release.trim().is_empty() {
            lines.push(release.trim().to_string());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let name = output("sw_vers", &["-productName"]);
        let version = output("sw_vers", &["-productVersion"]);
        if !name.is_empty() {
            lines.push(format!("{name} {version}"));
        }
    }
    #[cfg(windows)]
    {
        let caption = output("powershell", &[
            "-NoProfile",
            "-Command",
            "(Get-CimInstance Win32_OperatingSystem).Caption",
        ]);
        if !caption.is_empty() {
            lines.push(caption);
        }
    }
    let kernel = output("uname", &["-srm"]);
    if !kernel.is_empty() {
        lines.push(format!("Kernel: {kernel}"));
    }
    let arch = output("uname", &["-m"]);
    if !arch.is_empty() {
        lines.push(format!("Architecture: {arch}"));
    }
    if lines.is_empty() {
        "Host facts are not available.".into()
    } else {
        lines.join("\n")
    }
}

fn package_text() -> String {
    let rpm = output("rpm", &["-qa"]);
    if !rpm.is_empty() {
        return cap_lines(&rpm, 400);
    }
    let dpkg = output("dpkg-query", &["-W", "-f", "${Package}\n"]);
    if !dpkg.is_empty() {
        return cap_lines(&dpkg, 400);
    }
    #[cfg(target_os = "macos")]
    {
        let brew = output("brew", &["list", "--formula"]);
        if !brew.is_empty() {
            return cap_lines(&brew, 400);
        }
    }
    #[cfg(windows)]
    {
        let apps = output("powershell", &[
            "-NoProfile",
            "-Command",
            "Get-ItemProperty HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*, HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\* | Select-Object -ExpandProperty DisplayName",
        ]);
        if !apps.is_empty() {
            return cap_lines(&apps, 400);
        }
    }
    String::new()
}

fn graphics_text() -> String {
    #[cfg(target_os = "linux")]
    {
        let gpu = output("bash", &["-lc", "lspci -nnk 2>/dev/null | grep -A3 -Ei 'VGA|3D|Display' || true"]);
        let session = output("bash", &["-lc", "printf 'Session: %s\\nDesktop: %s\\n' \"${XDG_SESSION_TYPE:-unknown}\" \"${XDG_CURRENT_DESKTOP:-unknown}\""]);
        return format!("Graphics drivers:\n# GPU\n{gpu}\n# Session\n{session}");
    }
    #[cfg(target_os = "macos")]
    {
        let gpu = output("system_profiler", &["SPDisplaysDataType"]);
        if gpu.is_empty() {
            return "Graphics drivers:\nGraphics check failed.".into();
        }
        return format!("Graphics drivers:\n{}", cap_lines(&gpu, 80));
    }
    #[cfg(windows)]
    {
        let gpu = output("powershell", &[
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion | Format-List | Out-String",
        ]);
        if gpu.is_empty() {
            return "Graphics drivers:\nGraphics check failed.".into();
        }
        return format!("Graphics drivers:\n{}", gpu.trim());
    }
    #[allow(unreachable_code)]
    "Graphics drivers:\nGraphics check failed.".into()
}

fn cap_lines(text: &str, max: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    if lines.len() <= max {
        return lines.join("\n");
    }
    format!("{}\n... {} more lines", lines[..max].join("\n"), lines.len() - max)
}
