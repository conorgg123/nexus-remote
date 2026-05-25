# Nexus Remote — start Windows host stack for iOS/Mac simulator testing on LAN
# Run in PowerShell on the Windows PC (Admin recommended for firewall rules):
#   Set-ExecutionPolicy -Scope Process Bypass; .\scripts\start-windows-for-ios.ps1

param(
    [switch]$SkipFirewall,
    [switch]$SkipDocker,
    [string]$LanIp = ""
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

function Get-LanIPv4 {
    if ($LanIp) { return $LanIp }
    $addr = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object {
            $_.IPAddress -notlike "127.*" -and
            $_.IPAddress -notlike "169.254.*" -and
            $_.PrefixOrigin -ne "WellKnown"
        } |
        Sort-Object InterfaceMetric |
        Select-Object -ExpandProperty IPAddress -First 1
    if (-not $addr) {
        throw "Could not detect LAN IP. Pass -LanIp explicitly."
    }
    return $addr
}

function Ensure-FirewallRules {
    if ($SkipFirewall) { return }
    $ports = @(8080, 8081, 8082)
    foreach ($port in $ports) {
        $name = "Nexus Remote Dev $port"
        $existing = Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue
        if (-not $existing) {
            Write-Host "Adding firewall rule: $name (TCP $port)" -ForegroundColor Yellow
            New-NetFirewallRule -DisplayName $name -Direction Inbound -Action Allow -Protocol TCP -LocalPort $port | Out-Null
        }
    }
}

function Wait-Health($Url, $Label, $Seconds = 60) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $r = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 3
            if ($r.StatusCode -eq 200) {
                Write-Host "OK: $Label" -ForegroundColor Green
                return
            }
        } catch { }
        Start-Sleep -Seconds 2
    }
    throw "Timed out waiting for $Label at $Url"
}

$ip = Get-LanIPv4
Write-Host ""
Write-Host "Nexus Remote — Windows host for iOS testing" -ForegroundColor Cyan
Write-Host "============================================" -ForegroundColor Cyan
Write-Host "LAN IP (use on Mac): $ip" -ForegroundColor Green
Write-Host ""

Ensure-FirewallRules

$useDocker = (-not $SkipDocker) -and (Get-Command docker -ErrorAction SilentlyContinue)
if ($useDocker) {
    Write-Host "Starting rendezvous + relay (Docker)..." -ForegroundColor Yellow
    docker compose -f docker-compose.dev.yml up -d --build
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Docker failed; falling back to Go servers in new windows." -ForegroundColor Yellow
        $useDocker = $false
    }
}

if (-not $useDocker) {
    Write-Host "Starting rendezvous + relay (Go) in new PowerShell windows..." -ForegroundColor Yellow
    Start-Process powershell -ArgumentList @(
        "-NoExit", "-Command",
        "Set-Location '$Root\servers\rendezvous'; `$env:PORT='8080'; Write-Host 'Rendezvous :8080'; go run ."
    )
    Start-Process powershell -ArgumentList @(
        "-NoExit", "-Command",
        "Set-Location '$Root\servers\relay'; `$env:PORT='8081'; Write-Host 'Relay :8081'; go run ."
    )
    Start-Sleep -Seconds 3
}

Wait-Health "http://127.0.0.1:8080/health" "rendezvous"
Wait-Health "http://127.0.0.1:8081/health" "relay"

Write-Host "Starting host daemon in a new window..." -ForegroundColor Yellow
Start-Process powershell -ArgumentList @(
    "-NoExit", "-Command",
    @"
Set-Location '$Root\apps\host-daemon'
`$env:NEXUS_RENDEZVOUS_URL='http://127.0.0.1:8080'
`$env:NEXUS_RELAY_URL='http://127.0.0.1:8081'
Write-Host 'Host daemon — dashboard: http://127.0.0.1:9080'
cargo run
"@
)

Write-Host ""
Write-Host "Waiting for host dashboard..." -ForegroundColor Yellow
Start-Sleep -Seconds 8
try {
    $status = Invoke-RestMethod -Uri "http://127.0.0.1:9080/api/status" -TimeoutSec 5
    if ($status.pairing_code) {
        Write-Host "Pairing code: $($status.pairing_code)" -ForegroundColor Green
    }
} catch {
    Write-Host "Open http://127.0.0.1:9080 on this PC for the pairing code." -ForegroundColor Yellow
}

Write-Host ""
Write-Host "On your Mac, run:" -ForegroundColor Cyan
Write-Host "  ./scripts/run-ios-simulator.sh $ip" -ForegroundColor White
Write-Host ""
Write-Host "Or manually:" -ForegroundColor Cyan
Write-Host "  cd apps/mobile" -ForegroundColor White
Write-Host "  flutter run -d ios ``" -ForegroundColor White
Write-Host "    --dart-define=RENDEZVOUS_URL=http://${ip}:8080 ``" -ForegroundColor White
Write-Host "    --dart-define=RELAY_URL=http://${ip}:8081" -ForegroundColor White
Write-Host ""

# Write IP for Mac-side script (if repo is synced via cloud folder / git pull)
$ipFile = Join-Path $Root "scripts/.windows-lan-ip"
Set-Content -Path $ipFile -Value $ip -NoNewline
Write-Host "Wrote $ipFile (sync repo to Mac or copy IP above)." -ForegroundColor DarkGray
