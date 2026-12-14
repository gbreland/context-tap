# App only. Run the UI tests and the Rust tests.
# From the repository root: .\scripts\windows\test-app.ps1
$ErrorActionPreference = "Stop"
Set-Location (Resolve-Path (Join-Path $PSScriptRoot "..\.."))

npm run --prefix ui test
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

npm run --prefix ui build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo test --manifest-path src-tauri/Cargo.toml
exit $LASTEXITCODE
