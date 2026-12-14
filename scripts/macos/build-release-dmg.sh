#!/usr/bin/env bash
# Release package. Build a disk image.
# From the repository root: bash scripts/macos/build-release-dmg.sh
# Output: src-tauri/target/release/bundle/dmg/
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
npx --yes @tauri-apps/cli@2 build --bundles dmg
report_build "$PWD/src-tauri/target/release/bundle/dmg"
