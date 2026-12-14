# Linux / GNOME installation

[Context Tap](../README.md)

Context Tap has two parts: the app and a GNOME Shell extension. The app is the same Tauri app and `ui/` frontend as the Windows and macOS versions. The extension docks the window, keeps it on top, reads window focus, and takes screenshots. The app talks to the extension over D-Bus.

## Build prerequisites (one time)

Install Node.js LTS, Rust (rustc 1.92 or newer, from [rustup](https://rustup.rs)), and the Tauri Linux libraries. See the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux) for other distributions.

Fedora:

```sh
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel librsvg2-devel gcc gcc-c++ make pkgconf-pkg-config nodejs npm
```

Debian or Ubuntu:

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config nodejs npm
```

## Scripts

Run these from the repository root. The name says what the script changes. Linux is the only platform with an extension.

| Script | Covers | Result |
|---|---|---|
| `bash scripts/linux/build-debug-app-and-run.sh` | App | Debug build, then start `src-tauri/target/debug/context-tap` |
| `bash scripts/linux/build-debug-app.sh` | App | Debug executable at `src-tauri/target/debug/context-tap` |
| `bash scripts/linux/build-release-app.sh` | App | Release executable at `src-tauri/target/release/context-tap` |
| `bash scripts/linux/build-release-app-and-run.sh` | App | Release build, then start `src-tauri/target/release/context-tap` |
| `bash scripts/linux/install-debug-app-and-extension.sh` | App and extension | Copy the debug app and the extension into your home folder |
| `bash scripts/linux/install-release-app-and-extension.sh` | App and extension | Copy the release app and the extension into your home folder |
| `bash scripts/linux/build-release-rpm.sh` | Release package | RPM at `src-tauri/target/release/bundle/rpm/` |
| `bash scripts/linux/build-release-deb.sh` | Release package | One `.deb` for Debian and Ubuntu at `src-tauri/target/release/bundle/deb/` |
| `bash scripts/linux/build-release-pacman.sh` | Release package | Arch Linux PKGBUILD archive at `src-tauri/target/release/bundle/pacman/` |
| `bash scripts/linux/test-app.sh` | App | UI tests and Rust tests |

The build scripts install the `ui/` packages the first time. They change the app only. Quit any other Context Tap before a run script, because only one copy can own the D-Bus name.

One `.deb` installs on Debian and Ubuntu. Both systems use `dpkg`. Build that `.deb` on Debian 12 or Ubuntu 22.04 when it must run on those releases. A build on a newer system can need a newer glibc.

`build-release-pacman.sh` writes a PKGBUILD archive. On Arch Linux, `makepkg` turns that archive into an installable package.

Each build also writes a `.sha256` file next to the output. GitHub Actions should upload that checksum with the package.

Build scripts source these helper files:

- `scripts/linux/prepare-build-tools.sh` puts Node and Cargo on PATH, checks those programs, checks WebKitGTK, and installs the `ui/` packages when `ui/node_modules` is missing.
- `scripts/linux/set-build-number.sh` adds one to the build number and sets the hamburger label to `version (build)`.
- `scripts/linux/copy-app-and-extension.sh` copies the chosen app and the extension. The install scripts source this file.

## Install

Build the app first. Then run the matching install script.

```sh
bash scripts/linux/install-debug-app-and-extension.sh
bash scripts/linux/install-release-app-and-extension.sh
```

Each script copies the app and the extension into your home folder, installs the launcher, the D-Bus service file, and the auto-start entry, and turns the extension on. Log out, then log in. GNOME loads the extension and starts Context Tap.

The RPM, the `.deb`, and the pacman archive install the app and the extension under `/usr`. Each user turns the extension on in Extensions, then logs out and logs in.

## Startup behavior

- At login, Context Tap starts only when the extension is on for that user.
- When you turn the extension on in Extensions, Context Tap starts if it is not already running.
- Turning the extension off and then back on will clear ALL settings for your user if you want to reset everything.

## Notes

- If the same extension is installed in your home folder and in `/usr`, GNOME uses the copy in your home folder.
- After you change the extension code, log out and log in. GNOME Shell cannot reload an extension in the same session.
