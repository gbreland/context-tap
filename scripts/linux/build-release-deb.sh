#!/usr/bin/env bash
# Release package. Build one .deb for Debian and Ubuntu.
# From the repository root: bash scripts/linux/build-release-deb.sh
# Output: src-tauri/target/release/bundle/deb/
# Build this package on Debian 12 or Ubuntu 22.04 when it must run on those releases.
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
echo "Hamburger: $ContextTapMenu"

npx --yes @tauri-apps/cli@2 build --bundles deb
echo "Hamburger: $ContextTapMenu"
