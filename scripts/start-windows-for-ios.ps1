# Nexus Remote - start Windows host stack for iOS/Mac simulator testing on LAN
# Run in PowerShell on the Windows PC (Admin recommended for firewall rules):
#   Set-ExecutionPolicy -Scope Process Bypass; .\scripts\start-windows-for-ios.ps1

param(
    [switch]$SkipFirewall,
    [switch]$SkipDocker,
    [string]$LanIp = "",
    [string]$PublicIp = "",
    [int]$RendezvousPort = 18080,
    [int]$RelayPort = 18081,
    [int]$TurnPort = 3478,
    [string]$TurnSecret = "dev-secret-change-me"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

function Get-LanIPv4 {
    if ($LanIp) { return $LanIp }
    $candidates = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object {
            $_.IPAddress -notlike "127.*" -and
            $_.IPAddress -notlike "169.254.*" -and
            $_.PrefixOrigin -ne "WellKnown" -and
            $_.InterfaceAlias -notlike "Tailscale*" -and
            $_.InterfaceAlias -notlike "vEthernet*" -and
            $_.InterfaceAlias -notlike "WSL*"
        } |
        Sort-Object InterfaceMetric
    $preferred = $candidates | Where-Object {
        $_.InterfaceAlias -match "Ethernet|Wi-?Fi|WLAN"
    } | Select-Object -First 1
    if ($preferred) { return $preferred.IPAddress }
    $addr = $candidates | Select-Object -ExpandProperty IPAddress -First 1
    if (-not $addr) {
        throw "Could not detect LAN IP. Pass -LanIp explicitly."
    }
    return $addr
}

function Ensure-FirewallRule($Name, $Protocol, $Port) {
    $existing = Get-NetFirewallRule -DisplayName $Name -ErrorAction SilentlyContinue
    if (-not $existing) {
        Write-Host "Adding firewall rule: $Name ($Protocol $Port)" -ForegroundColor Yellow
        New-NetFirewallRule -DisplayName $Name -Direction Inbound -Action Allow -Protocol $Protocol -LocalPort $Port | Out-Null
    }
}

function Ensure-FirewallRules {
    if ($SkipFirewall) { return }
    Ensure-FirewallRule "Nexus Remote Rendezvous $RendezvousPort" "TCP" $RendezvousPort
    Ensure-FirewallRule "Nexus Remote Relay HTTP $RelayPort" "TCP" $RelayPort
    Ensure-FirewallRule "Nexus Remote TURN TCP $TurnPort" "TCP" $TurnPort
    Ensure-FirewallRule "Nexus Remote TURN UDP $TurnPort" "UDP" $TurnPort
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

function Test-PortFree($Port) {
    $inUse = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
    return -not $inUse
}

$ip = Get-LanIPv4
$turnPublicIp = if ($PublicIp) { $PublicIp } else { $ip }
Write-Host ""
Write-Host "Nexus Remote - Windows host for iOS testing" -ForegroundColor Cyan
Write-Host "============================================" -ForegroundColor Cyan
Write-Host "LAN IP (use on Mac): $ip" -ForegroundColor Green
Write-Host "Public/TURN IP: $turnPublicIp" -ForegroundColor Green
Write-Host "Ports: rendezvous $RendezvousPort, relay HTTP $RelayPort, TURN $TurnPort TCP/UDP" -ForegroundColor Green
Write-Host ""

if (-not (Test-PortFree $RendezvousPort)) {
    Write-Host "WARNING: port $RendezvousPort is already in use." -ForegroundColor Yellow
}
if (-not (Test-PortFree $RelayPort)) {
    Write-Host "WARNING: port $RelayPort is already in use." -ForegroundColor Yellow
}

Ensure-FirewallRules

$env:NEXUS_PUBLIC_IP = $turnPublicIp
$env:NEXUS_TURN_SECRET = $TurnSecret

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
    $rendezvousCmd = "Set-Location '$Root\servers\rendezvous'; `$env:PORT='$RendezvousPort'; Write-Host 'Rendezvous :$RendezvousPort'; go run ."
    $relayCmd = "Set-Location '$Root\servers\relay'; `$env:PORT='$RelayPort'; `$env:NEXUS_PUBLIC_IP='$turnPublicIp'; `$env:NEXUS_TURN_SECRET='$TurnSecret'; Write-Host 'Relay HTTP :$RelayPort / TURN $turnPublicIp`:$TurnPort'; go run ."
    Start-Process powershell -ArgumentList "-NoExit", "-Command", $rendezvousCmd
    Start-Process powershell -ArgumentList "-NoExit", "-Command", $relayCmd
    Start-Sleep -Seconds 3
}

Wait-Health "http://127.0.0.1:$RendezvousPort/health" "rendezvous"
Wait-Health "http://127.0.0.1:$RelayPort/health" "relay"

Write-Host "Starting host daemon in a new window..." -ForegroundColor Yellow
$hostCmd = @(
    "Set-Location '$Root\apps\host-daemon'"
    "`$env:NEXUS_RENDEZVOUS_URL='http://127.0.0.1:$RendezvousPort'"
    "`$env:NEXUS_RELAY_URL='http://127.0.0.1:$RelayPort'"
    "Write-Host 'Host daemon dashboard: http://127.0.0.1:9080'"
    "cargo run"
) -join "; "
Start-Process powershell -ArgumentList "-NoExit", "-Command", $hostCmd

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
Write-Host "TestFlight build endpoints:" -ForegroundColor Cyan
Write-Host "  RENDEZVOUS_URL=http://$turnPublicIp`:$RendezvousPort" -ForegroundColor White
Write-Host "  RELAY_URL=http://$turnPublicIp`:$RelayPort" -ForegroundColor White
Write-Host ""
Write-Host "On your Mac, run:" -ForegroundColor Cyan
Write-Host "  ./scripts/run-ios-simulator.sh $ip" -ForegroundColor White
Write-Host ""
Write-Host "Or manually:" -ForegroundColor Cyan
Write-Host "  cd apps/mobile" -ForegroundColor White
$flutterCmd = "flutter run -d ios --dart-define=RENDEZVOUS_URL=http://$ip`:$RendezvousPort --dart-define=RELAY_URL=http://$ip`:$RelayPort"
Write-Host "  $flutterCmd" -ForegroundColor White
Write-Host ""

$ipFile = Join-Path $Root "scripts/.windows-lan-ip"
Set-Content -Path $ipFile -Value $ip -NoNewline
$portsFile = Join-Path $Root "scripts/.windows-dev-ports"
@(
    "RENDEZVOUS_PORT=$RendezvousPort"
    "RELAY_PORT=$RelayPort"
) | Set-Content -Path $portsFile
Write-Host "Wrote $ipFile and $portsFile (sync repo to Mac or copy values above)." -ForegroundColor DarkGray
