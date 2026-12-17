<#
.SYNOPSIS
  Build the Freefall for Windows installer (NSIS .exe) on this machine.

.DESCRIPTION
  1. Stage the bundled brain (build-brain.ps1), unless -SkipBrain and it is
     already there.
  2. cargo tauri build with the brain as a resource.

  Needs: Rust (MSVC toolchain), the Visual Studio C++ build tools, WebView2
  (built into Windows 10/11), Python 3.13 from python.org as -HostPython,
  and tauri-cli 2 (installed here with cargo if missing).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File clients\windows-app\scripts\build.ps1
  powershell -ExecutionPolicy Bypass -File clients\windows-app\scripts\build.ps1 -SkipBrain
#>
param(
  # Empty: find Python 3.13 by itself (py launcher, then the usual folders).
  [string] $HostPython = "",
  [switch] $SkipBrain
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Here = $PSScriptRoot
$App = (Resolve-Path -LiteralPath (Join-Path $Here "..\src-tauri")).Path
$Python = Join-Path $App "brain\python\python.exe"

# A full python.org Python 3.13 that runs pip (the bundled one is 3.13 too).
function Find-HostPython([string] $Given) {
  if ($Given) {
    if (Test-Path -LiteralPath $Given) { return $Given }
    $cmd = Get-Command $Given -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    Write-Host "not found: $Given; looking for Python 3.13 elsewhere"
  }
  $py = Get-Command py -ErrorAction SilentlyContinue
  if ($py) {
    try {
      $ErrorActionPreference = "Continue"
      $exe = (& py -3.13 -c "import sys; print(sys.executable)" 2>$null | Out-String).Trim()
    } catch { $exe = "" } finally { $ErrorActionPreference = "Stop" }
    if ($exe -and (Test-Path -LiteralPath $exe)) { return $exe }
  }
  foreach ($c in @(
      (Join-Path $env:LOCALAPPDATA "Programs\Python\Python313\python.exe"),
      "C:\Program Files\Python313\python.exe",
      "C:\Python313\python.exe")) {
    if (Test-Path -LiteralPath $c) { return $c }
  }
  throw "Python 3.13 not found. Install it with:  winget install -e --id Python.Python.3.13   then run this script again."
}

if ($SkipBrain -and (Test-Path -LiteralPath $Python)) {
  Write-Host "brain: using the staged one in $App\brain"
} else {
  $HostPython = Find-HostPython $HostPython
  Write-Host "host Python: $HostPython"
  & (Join-Path $Here "build-brain.ps1") -HostPython $HostPython
  if (-not (Test-Path -LiteralPath $Python)) { throw "build-brain.ps1 did not stage brain\python\python.exe" }
}

# Long checkout paths break the MSVC linker (260 characters): build in a short folder.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "C:\ff-target" }
Write-Host "cargo target: $env:CARGO_TARGET_DIR"

# Windows PowerShell 5.1 turns a native command's redirected stderr into an
# error under "Stop": ask with errors allowed.
$tauri = ""
try {
  $ErrorActionPreference = "Continue"
  $tauri = (& cargo tauri --version 2>&1 | Out-String).Trim()
} catch {
  $tauri = ""
} finally {
  $ErrorActionPreference = "Stop"
}
if (-not $tauri.StartsWith("tauri-cli 2")) {
  Write-Host "installing tauri-cli 2"
  cargo install tauri-cli --version "^2" --locked
  if ($LASTEXITCODE -ne 0) { throw "cannot install tauri-cli" }
}

Push-Location -LiteralPath $App
try {
  cargo tauri build --config tauri.release.json
  if ($LASTEXITCODE -ne 0) { throw "cargo tauri build failed" }
} finally {
  Pop-Location
}

$Bundle = Join-Path $env:CARGO_TARGET_DIR "release\bundle\nsis"
Get-ChildItem -LiteralPath $Bundle -Filter "*.exe" | ForEach-Object {
  $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash
  Write-Host "built $($_.FullName)"
  Write-Host "sha256 $hash"
}
Write-Host "Not signed. To sign it, use your own certificate (signtool / Azure Trusted Signing)."
