@echo off
pushd "%~dp0"
if not exist frontend\node_modules\vite\bin\vite.js (
    call npm.cmd --prefix frontend ci --strict-peer-deps || goto failed
)
if not exist frontend\dist\index.html (
    call npm.cmd --prefix frontend run build || goto failed
)
node frontend\dev.mjs
if errorlevel 1 goto failed
popd
exit /b 0
:failed
popd
pause
exit /b 1
