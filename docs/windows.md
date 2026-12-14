# Windows build (cross-desktop branch)

[Context Tap](../README.md)

The Windows version uses Tauri 2 with a Rust native backend and a Vite JavaScript frontend. No GNOME extension or WSL is required. These instructions are for building from source on Windows 11.

## Install prerequisites (one time)

From PowerShell, install Git, Node.js LTS, Rustup, and PowerShell 7:

```powershell
winget install --id Git.Git -e; winget install --id OpenJS.NodeJS.LTS -e; winget install --id Rustlang.Rustup -e; winget install --id Microsoft.PowerShell -e
```

Install the Microsoft C++ Build Tools with the **Desktop development with C++** workload, including MSVC and a Windows SDK. Accept the default MSVC Rust toolchain when setting up Rustup. See the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows) for setup details. Microsoft Edge WebView2 Runtime is also required; it is normally already present on Windows 11.

This branch needs **rustc 1.92 or newer**. Tauri 2.13 does not compile with an older compiler. `winget install` does not upgrade a Rust toolchain that is already installed. Update the stable toolchain, then check the version:

```powershell
rustup update stable
rustc --version
```

The version line must show 1.92 or newer, and the host must be `x86_64-pc-windows-msvc`.

For terminal integration, install psmux, the native Windows tmux-compatible multiplexer:

```powershell
winget install --id marlocarlo.psmux -e
```

Open a new PowerShell 7 session (`pwsh`) after installation so that it inherits the updated PATH. Verify the tools:

```powershell
git --version; node --version; npm --version; rustc --version; cargo --version; tmux -V
```

If a newly installed command is not found, restart the terminal (and its host application if necessary). To refresh PATH in the current session instead, use the following command, noting that it replaces any session-specific PATH customizations:

```powershell
$env:Path = [Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [Environment]::GetEnvironmentVariable("Path","User")
```

## Clone, build and run

Use PowerShell 7 for the following commands. The `&&` operator stops the chain when a command fails. Start in the directory that should contain the repository; Git creates the `context-tap` directory automatically.

```powershell
git clone -b cross-desktop https://github.com/gbreland/context-tap.git && cd context-tap && npm --prefix ui install && npm --prefix ui run build && cargo run --manifest-path src-tauri/Cargo.toml
```

All subsequent commands assume the repository root is the current directory (the directory containing both `ui` and `src-tauri`).

- `npm --prefix ui install` installs the frontend dependencies defined in `ui/package.json`.
- `npm --prefix ui run build` builds the frontend into `ui/dist`, which the Tauri configuration uses as its frontend assets.
- `cargo run --manifest-path src-tauri/Cargo.toml` compiles the native Rust application and launches it. The first build downloads and compiles Rust dependencies; later builds are incremental.

Node.js and Cargo are build-time tools, not requirements for running the compiled application.

## Scripts

Close the running application before a build. Run these from the repository root. Each script moves to the repository root from its own path, then stops when a step fails.

| Script | Result |
|---|---|
| `.\scripts\windows\build-run.ps1` | Debug build, then start `src-tauri\target\debug\context-tap.exe` |
| `.\scripts\windows\build-release.ps1` | Optimized executable at `src-tauri\target\release\context-tap.exe` |
| `.\scripts\windows\build-installer.ps1` | Windows NSIS installer under `src-tauri\target\release\bundle\nsis\` |
| `.\scripts\windows\test-app.ps1` | App tests: UI tests and Rust tests |

`build-installer.ps1` produces a setup program. The setup program is not code-signed. `build-release.ps1` produces the executable only. Each build also writes a `.sha256` file next to the output. GitHub Actions should upload that checksum with the package.

Build scripts source `scripts\windows\set-build-number.ps1`. That file adds one to the build number and sets the hamburger label to `version (build)`.

## Update and rebuild

Close the running application before rebuilding. From the repository root:

```powershell
git pull --ff-only && npm --prefix ui install && .\scripts\windows\build-run.ps1
```

If frontend dependencies have not changed, the install step can be skipped:

```powershell
.\scripts\windows\build-run.ps1
```

## Troubleshooting

- **npm cannot find package.json:** Check that `Test-Path .\ui\package.json` returns `True`. Do not clone the repository inside an existing checkout.
- **npm.ps1 is blocked:** Use `npm.cmd` instead of `npm`, without changing your execution policy.
- **cargo or tmux is not recognized:** Verify installation and refresh PATH or restart the terminal host.
- **Rust linker errors:** Verify the Visual C++ build workload and Windows SDK are installed, and that Rust uses the MSVC toolchain.
- **rustc is too old:** An error such as `rustc 1.91.1 is not supported` and `requires rustc 1.92` means the toolchain is below 1.92. Run `rustup update stable`, open a new terminal, and build again.
- **Terminal integration:** Start a test session with `tmux new-session -s test`. Restart Context Tap if it was launched before psmux was installed.
- **Desktop space remains reserved after Context Tap exits:** If the application is no longer running but the desktop work area remains reduced, restarting Windows Explorer can restore it. This temporarily interrupts the desktop and taskbar:

  ```powershell
  Stop-Process -Name explorer -Force; Start-Process explorer.exe
  ```

## GitHub write access (contributors)

See [GitHub write access](github.md).
