# Set the build number and the hamburger text.
# Dot-source this file from a build script. Do not run it alone.
$cargoToml = Join-Path $PSScriptRoot "..\..\src-tauri\Cargo.toml"
$text = Get-Content $cargoToml -Raw
if ($text -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "Cargo.toml has no version."
}
$version = $Matches[1]
$buildFile = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\..\src-tauri\.build-number"))
$build = 0
if (Test-Path $buildFile) {
    $raw = (Get-Content $buildFile -Raw).Trim()
    if ($raw -match '^\d+$') { $build = [int]$raw }
}
$build++
[System.IO.File]::WriteAllText($buildFile, "$build")
$env:CONTEXT_TAP_BUILD = "$build"
$ContextTapMenu = "$version ($build)"
