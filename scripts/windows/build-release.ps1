# Build the UI and the optimized executable.
# From the repository root: .\scripts\windows\build-release.ps1
# Output: src-tauri\target\release\context-tap.exe
$ErrorActionPreference = "Stop"
Set-Location (Resolve-Path (Join-Path $PSScriptRoot "..\.."))
. (Join-Path $PSScriptRoot "set-build-number.ps1")
Write-Output "Hamburger: $ContextTapMenu"

npm run --prefix ui build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo build --release --manifest-path src-tauri/Cargo.toml
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output "Hamburger: $ContextTapMenu"
