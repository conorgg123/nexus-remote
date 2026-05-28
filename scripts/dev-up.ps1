# Nexus Remote - local development startup
param(
    [switch]$SkipDocker,
    [string]$LanIp = "127.0.0.1"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

Write-Host "Nexus Remote - Development Environment" -ForegroundColor Cyan
Write-Host "======================================" -ForegroundColor Cyan

if (-not $SkipDocker) {
    Write-Host "Starting rendezvous + relay (docker compose)..." -ForegroundColor Yellow
    docker compose -f docker-compose.dev.yml up -d --build
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Docker failed. Start servers manually or use -SkipDocker." -ForegroundColor Red
        exit 1
    }
}

$env:NEXUS_RENDEZVOUS_URL = "http://${LanIp}:18080"
$env:NEXUS_RELAY_URL = "http://${LanIp}:18081"
$env:NEXUS_SIGNALING_URL = "ws://${LanIp}:18080/api/v1/signaling"

Write-Host ""
Write-Host "Environment:" -ForegroundColor Green
Write-Host "  NEXUS_RENDEZVOUS_URL  = $env:NEXUS_RENDEZVOUS_URL"
Write-Host "  NEXUS_RELAY_URL       = $env:NEXUS_RELAY_URL"
Write-Host "  NEXUS_SIGNALING_URL   = $env:NEXUS_SIGNALING_URL"
Write-Host ""
Write-Host "Host daemon:" -ForegroundColor Green
Write-Host "  cd apps/host-daemon"
Write-Host "  cargo run"
Write-Host ""
Write-Host "Mobile client (Android device on same LAN):" -ForegroundColor Green
Write-Host "  cd apps/mobile"
    Write-Host "  flutter run --dart-define=RENDEZVOUS_URL=http://${LanIp}:18080 --dart-define=SIGNALING_URL=ws://${LanIp}:18080/api/v1/signaling"
Write-Host ""
