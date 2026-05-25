#!/usr/bin/env bash
# Run Nexus Remote iOS simulator against a Windows host on the LAN.
# Usage: ./scripts/run-ios-simulator.sh [WINDOWS_LAN_IP]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MOBILE="$ROOT/apps/mobile"
IP="${1:-}"

if [[ -z "$IP" && -f "$ROOT/scripts/.windows-lan-ip" ]]; then
  IP="$(tr -d '[:space:]' < "$ROOT/scripts/.windows-lan-ip")"
fi

if [[ -z "$IP" ]]; then
  echo "Discovering Nexus rendezvous on local subnet..."
  SUBNET="$(ipconfig getifaddr en0 2>/dev/null | sed 's/\.[0-9]*$/.0/')" || true
  if [[ -n "${SUBNET:-}" ]]; then
    base="${SUBNET%.0}"
    for last in $(seq 1 254); do
      candidate="${base}.${last}"
      if curl -sf -m 1 "http://${candidate}:8080/health" 2>/dev/null | grep -qx OK; then
        IP="$candidate"
        break
      fi
    done
  fi
fi

if [[ -z "$IP" ]]; then
  echo "ERROR: Windows LAN IP not found."
  echo "On Windows run:  .\\scripts\\start-windows-for-ios.ps1"
  echo "Then on Mac:     ./scripts/run-ios-simulator.sh <WINDOWS_LAN_IP>"
  exit 1
fi

echo "==> Windows host IP: $IP"
echo "==> Checking rendezvous..."
if ! curl -sf -m 5 "http://${IP}:8080/health" | grep -qx OK; then
  echo "ERROR: Cannot reach http://${IP}:8080/health"
  echo "Ensure Windows firewall allows TCP 8080/8081 and both PCs are on the same Wi‑Fi."
  exit 1
fi
echo "==> Rendezvous OK"

if ! curl -sf -m 5 "http://${IP}:8081/health" >/dev/null 2>&1; then
  echo "WARNING: Relay http://${IP}:8081/health not reachable (sessions may fail)."
fi

SIM_ID="${IOS_SIMULATOR_ID:-}"
if [[ -z "$SIM_ID" ]]; then
  SIM_ID="$(xcrun simctl list devices booted -j 2>/dev/null | python3 -c "
import json,sys
d=json.load(sys.stdin)
for rt, devs in d.get('devices',{}).items():
  if 'iOS' not in rt: continue
  for x in devs:
    if x.get('state')=='Booted':
      print(x['udid']); raise SystemExit
" 2>/dev/null || true)"
fi
if [[ -z "$SIM_ID" ]]; then
  SIM_ID="$(xcrun simctl list devices available -j | python3 -c "
import json,sys
d=json.load(sys.stdin)
for rt, devs in d.get('devices',{}).items():
  if 'iOS' not in rt: continue
  for x in devs:
    if 'iPhone' in x.get('name','') and x.get('isAvailable'):
      print(x['udid']); raise SystemExit
" 2>/dev/null || true)"
  if [[ -n "$SIM_ID" ]]; then
    xcrun simctl boot "$SIM_ID" 2>/dev/null || true
    open -a Simulator
    sleep 3
  fi
fi

ARGS=(
  run
  --dart-define="RENDEZVOUS_URL=http://${IP}:8080"
  --dart-define="RELAY_URL=http://${IP}:8081"
)
if [[ -n "$SIM_ID" ]]; then
  ARGS+=(-d "$SIM_ID")
fi

echo "==> flutter ${ARGS[*]}"
cd "$MOBILE"
exec flutter "${ARGS[@]}"
