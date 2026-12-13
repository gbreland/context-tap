#!/usr/bin/env bash
# Run the UI tests and the Rust tests.
# From the repository root: bash scripts/linux/test.sh
set -eu
cd "$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tools.sh
. "$(dirname "$0")/tools.sh"

npm run --prefix ui test
npm run --prefix ui build
cargo test --manifest-path src-tauri/Cargo.toml
