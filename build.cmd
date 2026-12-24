@echo off
pushd "%~dp0"
pwsh.exe -NoProfile -File ".\scripts\build.ps1" -StaticCrt
if errorlevel 1 (
    popd
    pause
    exit /b 1
)
popd
echo Built release\p3\StockFlow.exe
if /i not "%~1"=="--no-pause" pause
