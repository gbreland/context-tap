## Context Tap
Context Tap is a Gnome side-panel AI assistant extension.  It helps with any task in any application by providing AI prompts with more context
of the state of the app you are working with. You are always in control of what context is sent.  The UI just reduces the friction of sharing system context, app specific data and screenshots with each prompt.

This app is currently more of a demo and only supports login with ChatGPT but if it proves useful, the future plans for improvement are:

* Add more AI agents via CLI integration
* Multiple screenshots instead of just the last one
* Live response mode where a cheap AI model watches and decides when your main model might want to provide feedback
* Multi-step mode where the model provides a series of steps and the app walks you through them one step at a time with AI feedback when needed.

## Screenshots

The panel is persistent on the desktop as a panel taking up some amount of desktop space for windows. It receives different context information from different apps.  For most apps this will just be automatically capturing screenshots of the app before you send a prompt to your AI. For terminal apps there is native integration protocols but it also supports tmux for reading and sending commands to any terminal application as shown here.  The power of the app is removing the friction of the copy/paste work to inform AI of the result of what you're doing.

<img src="data/images/Context Tap Full Desktop Hero.png" alt="Context Tap docked beside a terminal and a calculator" width="1030">

---

When the app in context is a terminal app with native or tmux integration enabled and the ai response has commands, each group gets a Run button per command. If there are multiple commands, a Run All button will run all commands in the block. 

<img src="data/images/Context Tap Run Commands.png" alt="Two command groups with Run and Run All" width="400">

---

The full side panel in detail. The header names the app in context and how long ago it sent data. You can choose the model that is best for what you are doing but right now only ChatGPT is supported. The Chat drop-down is for loading old chats or starting new ones.  Currently saving chats is no supported for security reasons and Login with Chat GPT doesn't support saving/loading chats in the cloud. Right below the chat drop down are statistics about this chat session and clicking on the graph icon will show even more detail. Below the session stats is the prompt history. Ai can suggest commands you might want to run and the app will present them as easy to click on run commands as long as you have a native or tmux terminal in context as the currently focused application. Toward the bottom, the "Ask AI something" is the AI input prompt common to all AI chat UIs.  Below the prompt input is where you tell the app what additional context you want to send. Most of the content options you will set once and leave which can be set by clicking on the setting icon in the context area. It's common to want to send app data or a screen shot on a prompt-by-prompt basis so they remain persistent in the UI so you can easily click on them to turn sending data on/off.

<img src="data/images/Context Tap Hero.png" alt="The Context Tap panel with a chat, a command, and the terminal context" width="231">

---

Clicking on the settings icon in the context area at the bottom opens a list of context data a prompt will include. Data and screenshots are easily turned on/off anytime but the additional data sources listed here are ones that you set once and send every time. Turning these additional data souces on/off for each prompt will cause cache failure and increased token usage.  You can expand each one and see exactly what the app is sending.

<img src="data/images/Context Tap Context Details.png" alt="Context rows with sizes and include checks" width="400">

---

Each prompt sent to AI records stats about token usage and time AI spent thinking.  Tapping on the chached percentage label opens up this detailed stats window so you can see exactly what went on.  Not all prompts can cache static system information but you want to see some caching so you know you are not using more tokens than you should be.

<img src="data/images/Context Tap Prompt Stats.png" alt="Per-prompt cache details" width="400">

---

This is the details of all the tokens and prompts for the current chat session.  It is opened by clicking on the graph icon next to the session stats at the top of the app. 

<img src="data/images/Context Tap Session Stats.png" alt="Session cache totals and one bar per prompt" width="340">

---

## Modes

The Mode control sits beside the model menu. The button shows **S** or **G**. The list shows Standard and Guided. The choice is saved in `layout.json`.

Standard is the current behavior. You click Run, then you send the next prompt yourself.

Guided sends the command by itself. Context Tap writes a colored start line before it and a colored done line after it. The command card shows the command. A finished command turns dark green or dark red. Hover shows success or failure, the check, and the time. Context Tap sends those results when every group in the newest reply is done, when a group exits with a code other than 0, or when the output misses a `# expect:` check. You can type a prompt at any time. Finished results that were not sent go with that prompt. A run with no result is reported as "no done line". Nothing runs until you click Run.

## Windows build (cross-desktop branch)

The Windows version uses Tauri 2 with a Rust native backend and a Vite JavaScript frontend. No GNOME extension or WSL is required. These instructions are for building from source on Windows 11.

### Install prerequisites (one time)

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

### Clone, build and run

Use PowerShell 7 for the following commands. The `&&` operator stops the chain when a command fails. Start in the directory that should contain the repository; Git creates the `context-tap` directory automatically.

```powershell
git clone -b cross-desktop https://github.com/gbreland/context-tap.git && cd context-tap && npm --prefix ui install && npm --prefix ui run build && cargo run --manifest-path src-tauri/Cargo.toml
```

All subsequent commands assume the repository root is the current directory (the directory containing both `ui` and `src-tauri`).

- `npm --prefix ui install` installs the frontend dependencies defined in `ui/package.json`.
- `npm --prefix ui run build` builds the frontend into `ui/dist`, which the Tauri configuration uses as its frontend assets.
- `cargo run --manifest-path src-tauri/Cargo.toml` compiles the native Rust application and launches it. The first build downloads and compiles Rust dependencies; later builds are incremental.

Node.js and Cargo are build-time tools, not requirements for running the compiled application.

### Scripts

Close the running application before a build. Run these from the repository root. Each script moves to the repository root from its own path, then stops when a step fails.

| Script | Result |
|---|---|
| `.\scripts\windows\build-run.ps1` | Debug build, then start `src-tauri\target\debug\context-tap.exe` |
| `.\scripts\windows\build-release.ps1` | Optimized executable at `src-tauri\target\release\context-tap.exe` |
| `.\scripts\windows\build-installer.ps1` | Windows NSIS installer under `src-tauri\target\release\bundle\nsis\` |
| `.\scripts\windows\test.ps1` | UI tests and Rust tests |

`build-installer.ps1` produces a setup program. The setup program is not code-signed. `build-release.ps1` produces the executable only.

### Update and rebuild

Close the running application before rebuilding. From the repository root:

```powershell
git pull --ff-only && npm --prefix ui install && .\scripts\windows\build-run.ps1
```

If frontend dependencies have not changed, the install step can be skipped:

```powershell
.\scripts\windows\build-run.ps1
```

### Troubleshooting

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

### GitHub write access (contributors)

For an HTTPS clone, Git Credential Manager (included with Git for Windows) can authenticate through your browser:

```powershell
git credential-manager github login
```

Configure your Git commit name and email separately using `git config --global user.name` and `git config --global user.email`. Use your own GitHub-associated identity. Verify push access without changing the remote branch using `git push --dry-run origin cross-desktop`.

## macOS build (cross-desktop branch)

The macOS version uses Tauri 2 with a Rust native backend and a Vite JavaScript frontend. No GNOME extension is required. These instructions are for building from source on macOS.

### Install prerequisites (one time)

Install the Xcode Command Line Tools. They provide the compiler, the linker, and the macOS SDK:

```sh
xcode-select --install
```

Install Homebrew from [https://brew.sh](https://brew.sh). On Apple Silicon, add Homebrew to your shell:

```sh
eval "$(/opt/homebrew/bin/brew shellenv)"
```

On an Intel Mac, use `/usr/local/bin/brew` in that command. Add the same line to your shell startup file so new terminals keep it.

Install Git, Node.js, and tmux:

```sh
brew install git node tmux
```

Install Rustup, then the stable toolchain:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y
. "$HOME/.cargo/env"
```

This branch needs **rustc 1.92 or newer**. Tauri 2.13 does not compile with an older compiler. Update the stable toolchain, then check the version:

```sh
rustup update stable
rustc --version
```

The version line must show 1.92 or newer. On Apple Silicon the host must be `aarch64-apple-darwin`. On an Intel Mac the host must be `x86_64-apple-darwin`.

Open a new terminal after installation so that it inherits the updated PATH. Verify the tools:

```sh
git --version; node --version; npm --version; rustc --version; cargo --version; tmux -V
```

If a newly installed command is not found, restart the terminal. The macOS build scripts also look in `$HOME/.cargo/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, and `/Users/Shared/bin`.

See the [Tauri macOS prerequisites](https://v2.tauri.app/start/prerequisites/#macos) for setup details. macOS provides the web view. A separate WebView runtime is not required.

### Clone, build and run

The `&&` operator stops the chain when a command fails. Start in the directory that should contain the repository. Git creates the `context-tap` directory automatically.

```sh
git clone -b cross-desktop https://github.com/gbreland/context-tap.git && cd context-tap && npm --prefix ui install && npm --prefix ui run build && cargo run --manifest-path src-tauri/Cargo.toml
```

All subsequent commands assume the repository root is the current directory (the directory containing both `ui` and `src-tauri`).

- `npm --prefix ui install` installs the frontend dependencies defined in `ui/package.json`.
- `npm --prefix ui run build` builds the frontend into `ui/dist`, which the Tauri configuration uses as its frontend assets.
- `cargo run --manifest-path src-tauri/Cargo.toml` compiles the native Rust application and launches it. The first build downloads and compiles Rust dependencies; later builds are incremental.

Node.js and Cargo are build-time tools, not requirements for running the compiled application.

### Scripts

Close the running application before a build. Run these from the repository root. Each script moves to the repository root from its own path, then stops when a step fails.

| Script | Result |
|---|---|
| `./scripts/macos/build-run.sh` | Debug build, then start `src-tauri/target/debug/context-tap` |
| `./scripts/macos/build-release.sh` | Optimized executable at `src-tauri/target/release/context-tap` |
| `./scripts/macos/build-installer.sh` | Disk image under `src-tauri/target/release/bundle/dmg/` |
| `./scripts/macos/test.sh` | UI tests and Rust tests |

`build-installer.sh` produces a disk image. The disk image is not code-signed. `build-release.sh` produces the executable only.

### Update and rebuild

Close the running application before rebuilding. From the repository root:

```sh
git pull --ff-only && npm --prefix ui install && ./scripts/macos/build-run.sh
```

If frontend dependencies have not changed, the install step can be skipped:

```sh
./scripts/macos/build-run.sh
```

### Troubleshooting

- **npm cannot find package.json:** Check that `test -f ./ui/package.json` succeeds. Do not clone the repository inside an existing checkout.
- **npm or cargo was not found:** Verify installation and open a new terminal. Confirm `command -v npm` and `command -v cargo` print a path.
- **Rust linker errors:** Run `xcode-select --install` again and accept the license with `sudo xcodebuild -license` when a full Xcode install is present.
- **rustc is too old:** An error such as `rustc 1.91.1 is not supported` and `requires rustc 1.92` means the toolchain is below 1.92. Run `rustup update stable`, open a new terminal, and build again.
- **The first build stops because the disk is full:** The first compile needs several gigabytes free. Remove files until `df -h /` shows that space, then run the build script again.
- **Terminal integration:** Start a test session with `tmux new-session -s test`. Restart Context Tap if it was launched before tmux was installed.

### GitHub write access (contributors)

For an HTTPS clone, GitHub CLI can authenticate through your browser:

```sh
brew install gh
gh auth login
```

Configure your Git commit name and email separately using `git config --global user.name` and `git config --global user.email`. Use your own GitHub-associated identity. Verify push access without changing the remote branch using `git push --dry-run origin cross-desktop`.

## Linux / GNOME installation

Context Tap has two parts: the app and a GNOME Shell extension. The app is the same Tauri app and `ui/` frontend as the Windows and macOS versions. The extension docks the window, keeps it on top, reads window focus, and takes screenshots. The app talks to the extension over D-Bus.

### Build prerequisites (one time)

Install Node.js LTS, Rust (rustc 1.92 or newer, from [rustup](https://rustup.rs)), and the Tauri Linux libraries. See the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux) for other distributions.

Fedora:

```sh
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel gcc gcc-c++ make pkgconf-pkg-config nodejs npm
```

Debian or Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config nodejs npm
```

### Build

From the repository root:

```sh
bash scripts/linux/build-release.sh
```

The output is `src-tauri/target/release/context-tap`. The script installs the `ui/` packages the first time. `bash scripts/linux/build-run.sh` builds a debug copy and starts it. `bash scripts/linux/test.sh` runs the UI tests and the Rust tests. Quit the installed Context Tap before you start a debug copy, because only one copy can own the D-Bus name.

### Install

Build first. Then run `shell/install.sh` in one of three modes based on how you want it installed.

For most installations, just installing it for your user if fine so just run the install.sh script without parameters.

| Command | Extension location | App location | In the Extensions app |
|---|---|---|---|
| `shell/install.sh` | `~/.local/share/gnome-shell/extensions/` (copy) | `~/.local/lib/context-tap/` (copy) | On/off and Remove. Remove deletes only the copy. |
| `shell/install.sh --dev` | Link to the repo `shell/` folder | Runs from the repo path | On/off and Remove. **Remove deletes the repo files. (BE CAREFUL)** |
| `sudo shell/install.sh --system` | `/usr/share/gnome-shell/extensions/` | `/usr/share/context-tap/` | On/off only. No Remove. |

### User install (default)

```sh
shell/install.sh
```

- Copies the extension and the app into your home folder.
- Installs the app launcher, the D-Bus service file, and the auto-start entry.
- Turns the extension on for you.
- You MUST Log out and then log back in. GNOME loads the extension and starts Context Tap.

### Developer install

```sh
shell/install.sh --dev
```

- Links the extension to the repo, so your edits go live after the next login without deploying it.
- The app runs from the repo. The launcher starts the newest build in `src-tauri/target` (release or debug).
- **Do not use Remove in the Extensions app with this mode.** GNOME follows the link and deletes the files in the repo `shell/` folder. To turn the extension off, use the on/off switch.

### System install (packages)

```sh
sudo shell/install.sh --system
```

- Installs the extension, the app, the launcher, and the D-Bus service file under `/usr`. The autostart entry goes in `/etc/xdg/autostart/`.
- Does not change any user's settings. Each user turns the extension on in Extensions, then logs out and logs in.
- The Extensions app shows on/off only. To remove Context Tap from the OS, remove the package.
- For package builds, set `PREFIX` (default `/usr`) and `DESTDIR`:

  ```sh
  DESTDIR="$RPM_BUILD_ROOT" PREFIX=/usr shell/install.sh --system
  ```

### Startup behavior

- At login, Context Tap starts only when the extension is on for that user.
- When you turn the extension on in Extensions, Context Tap starts if it is not already running.
- Turning the extension off and then back on will clear ALL settings for your user if you want to reset everything.

### Notes

- If the same extension is installed in your home folder and in `/usr`, GNOME uses the copy in your home folder.
- After you change the extension code, log out and log in. GNOME Shell cannot reload an extension in the same session.
