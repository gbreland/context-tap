#!/usr/bin/env bash
# App only. Build the UI and the optimized executable.
# From the repository root: bash scripts/linux/build-release-app.sh
# Output: src-tauri/target/release/context-tap
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
echo "Hamburger: $ContextTapMenu"

npm run --prefix ui build
cargo build --release --manifest-path src-tauri/Cargo.toml
echo "Hamburger: $ContextTapMenu"
