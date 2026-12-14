#!/usr/bin/env bash
# Install the release app and the extension into your home folder.
# From the repository root: bash scripts/linux/install-release-app-and-extension.sh
# Build the app first: bash scripts/linux/build-release-app.sh
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
export CONTEXT_TAP_BINARY="$PWD/src-tauri/target/release/context-tap"
export CONTEXT_TAP_BUILD_HINT="bash scripts/linux/build-release-app.sh"
# shellcheck source=copy-app-and-extension.sh
. "$(dirname "$0")/copy-app-and-extension.sh"
