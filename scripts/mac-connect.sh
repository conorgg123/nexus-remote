#!/usr/bin/env bash
# Mac: clone (if needed), checkout video-fix branch, launch iOS client against Windows host.
# Usage:
#   ./scripts/mac-connect.sh [WINDOWS_LAN_IP]
# Example:
#   ./scripts/mac-connect.sh 10.95.16.165
set -euo pipefail

WIN_IP="${1:-10.95.16.165}"
RENDEZVOUS_PORT="${RENDEZVOUS_PORT:-18080}"
RELAY_PORT="${RELAY_PORT:-18081}"
BRANCH="${NEXUS_BRANCH:-cursor/cloud-agent-1779903497182-tu0dl}"
REPO_DIR="${NEXUS_REPO:-$HOME/nexus-remote-main}"
REPO_URL="${NEXUS_REPO_URL:-https://github.com/conorgg123/nexus-remote.git}"

command -v flutter >/dev/null || {
  echo "ERROR: Flutter not on PATH. Install from https://docs.flutter.dev/get-started/install/macos"
  exit 1
}

if [[ ! -d "$REPO_DIR/.git" ]]; then
  echo "==> Cloning Nexus Remote to $REPO_DIR"
  git clone "$REPO_URL" "$REPO_DIR"
fi

cd "$REPO_DIR"
echo "==> Repo: $REPO_DIR"
git fetch origin
git stash push -u -m "mac-connect $(date +%s)" 2>/dev/null || true
git checkout "$BRANCH" 2>/dev/null || git checkout -b "$BRANCH" "origin/$BRANCH"
git pull --ff-only origin "$BRANCH" || git pull origin "$BRANCH"

echo "==> Branch: $(git branch --show-current)"
git log --oneline -3

echo "==> Probing Windows rendezvous at http://${WIN_IP}:${RENDEZVOUS_PORT}/health ..."
if ! curl -sf -m 5 "http://${WIN_IP}:${RENDEZVOUS_PORT}/health" | grep -qx OK; then
  echo "ERROR: Cannot reach http://${WIN_IP}:${RENDEZVOUS_PORT}/health"
  echo "  - Is Windows running start-windows-for-ios.ps1 or rendezvous on :${RENDEZVOUS_PORT}?"
  echo "  - Same Wi‑Fi / Tailscale? Try Tailscale IP instead of LAN IP."
  exit 1
fi
echo "==> Rendezvous OK"

cd apps/mobile
flutter config --no-enable-swift-package-manager
flutter clean
flutter pub get
echo "==> Installing iOS CocoaPods (flutter_webrtc requires Pods, not SPM)..."
cd ios
pod install --repo-update
cd ..

ARGS=(
  run
  --dart-define="RENDEZVOUS_URL=http://${WIN_IP}:${RENDEZVOUS_PORT}"
  --dart-define="SIGNALING_URL=ws://${WIN_IP}:${RENDEZVOUS_PORT}/api/v1/signaling"
  --dart-define="RELAY_URL=http://${WIN_IP}:${RELAY_PORT}"
)

# Prefer booted iOS simulator when available.
if xcrun simctl list devices booted -j 2>/dev/null | grep -q '"state" : "Booted"'; then
  SIM_ID="$(xcrun simctl list devices booted -j | python3 -c "
import json,sys
d=json.load(sys.stdin)
for rt, devs in d.get('devices',{}).items():
  if 'iOS' not in rt: continue
  for x in devs:
    if x.get('state')=='Booted':
      print(x['udid']); raise SystemExit
" 2>/dev/null || true)"
  if [[ -n "${SIM_ID:-}" ]]; then
    ARGS+=(-d "$SIM_ID")
  fi
fi

echo "==> flutter ${ARGS[*]}"
echo "==> Enter the pairing code from Windows dashboard http://127.0.0.1:9080"
exec flutter "${ARGS[@]}"
