@echo off
setlocal
net session >nul 2>&1
if %errorLevel% equ 0 goto :run
powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
exit /b 0

:run
echo Stopping existing host daemon...
taskkill /F /IM nexus-host-daemon.exe >nul 2>&1
timeout /t 2 /nobreak >nul

set ROOT=%~dp0..
set RENDEZVOUS=http://127.0.0.1:18080
set RELAY=http://127.0.0.1:18081

echo Starting host daemon...
start "Nexus Host Daemon" powershell -NoExit -Command ^
  "Set-Location '%ROOT%\apps\host-daemon';" ^
  "$env:NEXUS_RENDEZVOUS_URL='%RENDEZVOUS%';" ^
  "$env:NEXUS_RELAY_URL='%RELAY%';" ^
  "Write-Host 'Dashboard: http://127.0.0.1:9080' -ForegroundColor Cyan;" ^
  "cargo run"

timeout /t 12 /nobreak >nul
powershell -NoProfile -Command "try { $s = Invoke-RestMethod 'http://127.0.0.1:9080/api/status' -TimeoutSec 5; Write-Host ('Pairing code: ' + $s.pairing_code) -ForegroundColor Green; Start-Process 'http://127.0.0.1:9080' } catch { Write-Host 'Dashboard not ready yet - open http://127.0.0.1:9080' -ForegroundColor Yellow }"
