# Nexus Remote - local E2E smoke test (rendezvous + host registration)
param(
    [string]$RendezvousUrl = "http://127.0.0.1:18080"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)

Write-Host "E2E smoke test: infrastructure" -ForegroundColor Cyan

# Start docker if not running
Set-Location $Root
docker compose -f docker-compose.dev.yml up -d --build | Out-Null

Start-Sleep -Seconds 3

$health = Invoke-WebRequest -Uri "$RendezvousUrl/health" -UseBasicParsing
if ($health.Content -ne "OK") {
    Write-Host "FAIL: rendezvous health check" -ForegroundColor Red
    exit 1
}
Write-Host "OK: rendezvous health" -ForegroundColor Green

$registerBody = @{
    device_id  = "e2e-test-host"
    public_key = "dGVzdC1wdWJsaWMta2V5LWJhc2U2NA=="
    name       = "E2E Test Host"
    platform   = "windows"
    local_ip   = "127.0.0.1"
} | ConvertTo-Json

$reg = Invoke-RestMethod -Uri "$RendezvousUrl/api/v1/devices/register" -Method Post -Body $registerBody -ContentType "application/json"
if (-not $reg.pairing_code) {
    Write-Host "FAIL: registration missing pairing_code" -ForegroundColor Red
    exit 1
}
Write-Host "OK: host registered, code=$($reg.pairing_code)" -ForegroundColor Green

$lookup = Invoke-RestMethod -Uri "$RendezvousUrl/api/v1/devices/lookup/$($reg.pairing_code)" -Method Get
if ($lookup.id -ne "e2e-test-host") {
    Write-Host "FAIL: lookup returned wrong device" -ForegroundColor Red
    exit 1
}
Write-Host "OK: pairing lookup" -ForegroundColor Green

Write-Host ""
Write-Host "E2E infrastructure smoke test passed." -ForegroundColor Green
Write-Host "Next: run host daemon + mobile app for full session test."
