@echo off
setlocal
rem Let Windows PowerShell load its own modules even when launched from PowerShell 7.
set "PSModulePath="
pushd "%~dp0" || exit /b 1
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File ".\clients\windows-app\scripts\build.ps1" %*
set "result=%errorlevel%"
popd
if not "%result%"=="0" echo Build failed. See the errors above.
exit /b %result%
