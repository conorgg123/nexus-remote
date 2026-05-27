@echo off
setlocal
net session >nul 2>&1
if %errorLevel% equ 0 goto :run
powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
exit /b 0

:run
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0add-ios-dev-firewall.ps1"
echo.
pause
