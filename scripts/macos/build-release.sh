#!/bin/sh
# Build the UI and the optimized executable.
# From the repository root: ./scripts/macos/build-release.sh
# Output: src-tauri/target/release/context-tap
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tools.sh
. "$(dirname "$0")/tools.sh"
# shellcheck source=stamp.sh
. "$(dirname "$0")/stamp.sh"
echo "Hamburger: $ContextTapMenu"

npm run --prefix ui build
cargo build --release --manifest-path src-tauri/Cargo.toml
echo "Hamburger: $ContextTapMenu"
