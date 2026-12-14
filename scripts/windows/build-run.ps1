# Build the UI, compile the debug app, and start it.
# From the repository root: .\scripts\windows\build-run.ps1
$ErrorActionPreference = "Stop"
Set-Location (Resolve-Path (Join-Path $PSScriptRoot "..\.."))
. (Join-Path $PSScriptRoot "set-build-number.ps1")
Write-Output "Hamburger: $ContextTapMenu"

npm run --prefix ui build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo build --manifest-path src-tauri/Cargo.toml
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output "Hamburger: $ContextTapMenu"

& ".\src-tauri\target\debug\context-tap.exe"
exit $LASTEXITCODE
