# Bootstrap or refresh Flutter platform folders (Android + iOS)
param(
    [string]$Org = "com.nexus"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Mobile = Join-Path $Root "apps\mobile"

if (-not (Get-Command flutter -ErrorAction SilentlyContinue)) {
    Write-Host "Flutter not found on PATH. Install from https://flutter.dev/docs/get-started/install/windows" -ForegroundColor Red
    exit 1
}

Set-Location $Mobile

Write-Host "==> flutter pub get" -ForegroundColor Cyan
flutter pub get

Write-Host "==> flutter create --platforms=android,ios --org $Org ." -ForegroundColor Cyan
flutter create --platforms=android,ios --org $Org .

Write-Host ""
Write-Host "Done. Run Android:" -ForegroundColor Green
Write-Host "  flutter run --dart-define=RENDEZVOUS_URL=http://YOUR_LAN_IP:18080"
Write-Host ""
Write-Host "For iOS on Mac, also run: ./scripts/setup-ios.sh" -ForegroundColor Green
