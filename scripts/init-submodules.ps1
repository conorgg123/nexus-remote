# Initialize git submodules (RustDesk vendor reference)
param(
    [switch]$SkipGitCheck
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

if (-not (Test-Path ".git")) {
    if ($SkipGitCheck) {
        Write-Host "No .git — cloning RustDesk directly into vendor/rustdesk..." -ForegroundColor Yellow
        $vendor = Join-Path $Root "vendor"
        if (-not (Test-Path $vendor)) { New-Item -ItemType Directory -Path $vendor | Out-Null }
        $dest = Join-Path $vendor "rustdesk"
        if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
        git clone --depth 1 https://github.com/rustdesk/rustdesk.git $dest
        exit 0
    }
    Write-Host "Not a git repository. Run from a cloned repo or use -SkipGitCheck." -ForegroundColor Red
    exit 1
}

Write-Host "Initializing submodules (shallow)..." -ForegroundColor Cyan
git submodule update --init --depth 1 vendor/rustdesk

$commit = git -C vendor/rustdesk rev-parse --short HEAD
Write-Host "vendor/rustdesk @ $commit" -ForegroundColor Green
