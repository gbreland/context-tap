#!/usr/bin/env bash
# App only. Run the UI tests and the Rust tests.
# From the repository root: bash scripts/linux/test-app.sh
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=prepare-build-tools.sh
. "$(dirname "$0")/prepare-build-tools.sh"

npm run --prefix ui test
npm run --prefix ui build
cargo test --manifest-path src-tauri/Cargo.toml
