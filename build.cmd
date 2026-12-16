@echo off
setlocal
cd /d "%~dp0"
cargo build --release --locked
if errorlevel 1 exit /b %errorlevel%
copy /y "target\release\shader-switcher.exe" "ShaderSwitcher.exe" >nul
exit /b %errorlevel%
