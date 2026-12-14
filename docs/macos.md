# macOS build (cross-desktop branch)

[Context Tap](../README.md)

The macOS version uses Tauri 2 with a Rust native backend and a Vite JavaScript frontend. No GNOME extension is required. These instructions are for building from source on macOS.

## Install prerequisites (one time)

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

## Clone, build and run

The `&&` operator stops the chain when a command fails. Start in the directory that should contain the repository. Git creates the `context-tap` directory automatically.

```sh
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
| `./scripts/macos/build-run.sh` | Debug build, then start `src-tauri/target/debug/context-tap` |
| `./scripts/macos/build-release.sh` | Optimized executable at `src-tauri/target/release/context-tap` |
| `./scripts/macos/build-installer.sh` | Disk image under `src-tauri/target/release/bundle/dmg/` |
| `./scripts/macos/test-app.sh` | App tests: UI tests and Rust tests |

`build-installer.sh` produces a disk image. The disk image is not code-signed. `build-release.sh` produces the executable only.

Build scripts source two helper files:

- `scripts/macos/prepare-build-tools.sh` puts Node and Cargo on PATH and checks those programs.
- `scripts/macos/set-build-number.sh` adds one to the build number and sets the hamburger label to `version (build)`.

## Update and rebuild

Close the running application before rebuilding. From the repository root:

```sh
git pull --ff-only && npm --prefix ui install && ./scripts/macos/build-run.sh
```

If frontend dependencies have not changed, the install step can be skipped:

```sh
./scripts/macos/build-run.sh
```

## Troubleshooting

- **npm cannot find package.json:** Check that `test -f ./ui/package.json` succeeds. Do not clone the repository inside an existing checkout.
- **npm or cargo was not found:** Verify installation and open a new terminal. Confirm `command -v npm` and `command -v cargo` print a path.
- **Rust linker errors:** Run `xcode-select --install` again and accept the license with `sudo xcodebuild -license` when a full Xcode install is present.
- **rustc is too old:** An error such as `rustc 1.91.1 is not supported` and `requires rustc 1.92` means the toolchain is below 1.92. Run `rustup update stable`, open a new terminal, and build again.
- **The first build stops because the disk is full:** The first compile needs several gigabytes free. Remove files until `df -h /` shows that space, then run the build script again.
- **Terminal integration:** Start a test session with `tmux new-session -s test`. Restart Context Tap if it was launched before tmux was installed.

## GitHub write access (contributors)

See [GitHub write access](github.md).
