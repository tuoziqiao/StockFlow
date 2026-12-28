@echo off
setlocal
set "build_shell=pwsh.exe"
where.exe /q pwsh.exe
if errorlevel 1 set "build_shell=%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"

pushd "%~dp0" || exit /b 1
"%build_shell%" -NoProfile -File ".\scripts\build.ps1" -StaticCrt
set "build_exit=%errorlevel%"
popd
if "%build_exit%"=="0" echo Built release\StockFlow-Setup.exe
if /i not "%~1"=="--no-pause" pause
exit /b %build_exit%
