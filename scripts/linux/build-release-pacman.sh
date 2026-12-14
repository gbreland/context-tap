#!/usr/bin/env bash
# Release package. Build the Arch Linux pacman archive.
# The archive contains a PKGBUILD. makepkg on Arch turns that file into an installable package.
# From the repository root: bash scripts/linux/build-release-pacman.sh
# Output: src-tauri/target/release/bundle/pacman/
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"
# shellcheck source=set-build-number.sh
. "$(dirname "$0")/set-build-number.sh"
echo "Hamburger: $ContextTapMenu"

npx --yes @tauri-apps/cli@2 build --bundles pacman
echo "Hamburger: $ContextTapMenu"
