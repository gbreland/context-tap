#!/bin/sh
# Build the macOS disk image.
# From the repository root: ./scripts/macos/build-installer.sh
# Output: src-tauri/target/release/bundle/dmg/
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
echo "Hamburger: $ContextTapMenu"

npx --yes @tauri-apps/cli@2 build
echo "Hamburger: $ContextTapMenu"
