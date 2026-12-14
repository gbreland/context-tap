# Build the Windows NSIS installer.
# From the repository root: .\scripts\windows\build-installer.ps1
# Output: src-tauri\target\release\bundle\nsis\
$ErrorActionPreference = "Stop"
Set-Location (Resolve-Path (Join-Path $PSScriptRoot "..\.."))
. (Join-Path $PSScriptRoot "set-build-number.ps1")
npx --yes @tauri-apps/cli@2 build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Report-Build (Join-Path (Get-Location) "src-tauri\target\release\bundle\nsis")
