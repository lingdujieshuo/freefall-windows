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
[CmdletBinding()]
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
    if (Test-Path -LiteralPath $Given -PathType Leaf) { return (Resolve-Path -LiteralPath $Given).Path }
    $cmd = Get-Command $Given -CommandType Application -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    throw "Cannot find -HostPython '$Given'. Specify python.exe or omit -HostPython for auto-detection."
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
  & $HostPython -I -c "import sys, struct; sys.exit(0 if sys.version_info[:2] == (3, 13) and struct.calcsize('P') == 8 else 1)"
  if ($LASTEXITCODE -ne 0) { throw "The build requires 64-bit Python 3.13." }
  & (Join-Path $Here "build-brain.ps1") -HostPython $HostPython
  if (-not (Test-Path -LiteralPath $Python)) { throw "build-brain.ps1 did not stage brain\python\python.exe" }
}

# Long checkout paths break the MSVC linker (260 characters): build in a short folder.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "C:\ff-target" }
$env:CARGO_TARGET_DIR = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($env:CARGO_TARGET_DIR)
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
$Config = Get-Content -LiteralPath (Join-Path $App "tauri.conf.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$Installer = Join-Path $Bundle "$($Config.productName)_$($Config.version)_x64-setup.exe"
if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) { throw "Installer not found: $Installer" }
$Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Installer).Hash
Write-Host "built $Installer"
Write-Host "sha256 $Hash"
Write-Host "Not signed. To sign it, use your own certificate (signtool / Azure Trusted Signing)."
