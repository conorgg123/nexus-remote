# Add inbound firewall rules for Nexus iOS dev (run elevated).
param(
    [int]$RendezvousPort = 18080,
    [int]$RelayPort = 18081
)

$ErrorActionPreference = "Stop"

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
if (-not $isAdmin) {
    Write-Error "Run as Administrator (right-click PowerShell -> Run as administrator)."
    exit 1
}

$ports = @($RendezvousPort, $RelayPort, ($RelayPort + 1))
foreach ($port in $ports) {
    $name = "Nexus Remote Dev $port"
    $existing = Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue
    if ($existing) {
        Write-Host "OK: firewall rule already exists — $name" -ForegroundColor Green
    } else {
        Write-Host "Adding firewall rule: $name (TCP $port inbound)" -ForegroundColor Yellow
        New-NetFirewallRule -DisplayName $name -Direction Inbound -Action Allow -Protocol TCP -LocalPort $port | Out-Null
        Write-Host "Added: $name" -ForegroundColor Green
    }
}

Write-Host ""
Write-Host "Firewall ready for ports $RendezvousPort, $RelayPort, and $($RelayPort + 1)." -ForegroundColor Cyan
