#!/usr/bin/env bash
# Build the UI, compile the debug app, and start it.
# From the repository root: bash scripts/linux/build-run.sh
# The GNOME extension must be on. Quit any other Context Tap first.
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tools.sh
. "$(dirname "$0")/tools.sh"
# shellcheck source=stamp.sh
. "$(dirname "$0")/stamp.sh"
echo "Hamburger: $ContextTapMenu"

npm run --prefix ui build
cargo build --manifest-path src-tauri/Cargo.toml
echo "Hamburger: $ContextTapMenu"

exec ./src-tauri/target/debug/context-tap
