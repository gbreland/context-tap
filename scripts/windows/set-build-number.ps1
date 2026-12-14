# Build scripts source this file.
# It adds one to the build number and sets the hamburger label to version (build).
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

function Test-Package($file) {
    $name = [System.IO.Path]::GetFileName($file)
    return $name -match '\.(dmg|pkg|deb|rpm|exe|msi|AppImage|apk|tar\.gz|tar\.zst)$'
}

function Write-Hash($file) {
    if (-not (Test-Path $file -PathType Leaf)) {
        return
    }
    $hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower()
    $name = [System.IO.Path]::GetFileName($file)
    [System.IO.File]::WriteAllText("$file.sha256", "$hash  $name`n")
    Write-Output "SHA256: $hash"
    Write-Output "Wrote: $file.sha256"
}

function Report-File($file) {
    Write-Output "Wrote: $file"
    Write-Hash $file
}

function Report-Build($path) {
    Write-Output "Context-Tap: $ContextTapMenu"
    if (Test-Path $path -PathType Container) {
        $packages = Get-ChildItem $path -File -ErrorAction SilentlyContinue | Where-Object { Test-Package $_.FullName }
        if ($packages) {
            foreach ($file in $packages) {
                Report-File $file.FullName
            }
            return
        }
    }
    Report-File $path
}
