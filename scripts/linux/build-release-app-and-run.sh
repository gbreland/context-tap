#!/usr/bin/env bash
# App only. Build the UI, compile the release app, and start it.
# From the repository root: bash scripts/linux/build-release-app-and-run.sh
# The GNOME extension must be on. Quit any other Context Tap first.
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
npm run --prefix ui build
cargo build --release --manifest-path src-tauri/Cargo.toml
report_build "$PWD/src-tauri/target/release/context-tap"

exec ./src-tauri/target/release/context-tap
