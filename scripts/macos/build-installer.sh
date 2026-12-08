#!/bin/sh
# Build the macOS disk image.
# From the repository root: ./scripts/macos/build-installer.sh
# Output: src-tauri/target/release/bundle/dmg/
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tools.sh
. "$(dirname "$0")/tools.sh"
# shellcheck source=stamp.sh
. "$(dirname "$0")/stamp.sh"
echo "Hamburger: $ContextTapMenu"

npx --yes @tauri-apps/cli@2 build
echo "Hamburger: $ContextTapMenu"
