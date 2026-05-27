#!/usr/bin/env bash
# Run Nexus Remote iOS simulator against a Windows host on the LAN.
# Usage: ./scripts/run-ios-simulator.sh [WINDOWS_LAN_IP]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MOBILE="$ROOT/apps/mobile"
IP="${1:-}"
RENDEZVOUS_PORT="${RENDEZVOUS_PORT:-18080}"
RELAY_PORT="${RELAY_PORT:-18081}"

if [[ -f "$ROOT/scripts/.windows-dev-ports" ]]; then
  # shellcheck disable=SC1090
  source "$ROOT/scripts/.windows-dev-ports"
fi

if [[ -z "$IP" && -f "$ROOT/scripts/.windows-lan-ip" ]]; then
  IP="$(tr -d '[:space:]' < "$ROOT/scripts/.windows-lan-ip")"
fi

probe_rendezvous() {
  local host="$1"
  local port="$2"
  curl -sf -m 2 "http://${host}:${port}/health" 2>/dev/null | grep -qx OK
}

if [[ -z "$IP" ]]; then
  echo "Discovering Nexus rendezvous on local subnet..."
  SUBNET="$(ipconfig getifaddr en0 2>/dev/null | sed 's/\.[0-9]*$/.0/')" || true
  if [[ -n "${SUBNET:-}" ]]; then
    base="${SUBNET%.0}"
    for last in $(seq 1 254); do
      candidate="${base}.${last}"
      for port in "$RENDEZVOUS_PORT" 8080; do
        if probe_rendezvous "$candidate" "$port"; then
          IP="$candidate"
          RENDEZVOUS_PORT="$port"
          if [[ "$port" == "8080" ]]; then
            RELAY_PORT=8081
          fi
          break 2
        fi
      done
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
echo "==> Checking rendezvous on port $RENDEZVOUS_PORT..."
if ! probe_rendezvous "$IP" "$RENDEZVOUS_PORT"; then
  if [[ "$RENDEZVOUS_PORT" != "8080" ]] && probe_rendezvous "$IP" 8080; then
    RENDEZVOUS_PORT=8080
    RELAY_PORT=8081
    echo "==> Found rendezvous on fallback port 8080"
  else
    echo "ERROR: Cannot reach http://${IP}:${RENDEZVOUS_PORT}/health"
    echo "Ensure Windows firewall allows TCP ${RENDEZVOUS_PORT}/${RELAY_PORT} and both PCs share a network."
    exit 1
  fi
fi
echo "==> Rendezvous OK"

# Stale lock when a previous flutter run was killed (common after Cursor/Xcode failures).
if ! pgrep -f "flutter_tools.snapshot" >/dev/null 2>&1; then
  FLUTTER_BIN="$(command -v flutter 2>/dev/null || true)"
  if [[ -n "$FLUTTER_BIN" ]]; then
    FLUTTER_ROOT="$(cd "$(dirname "$FLUTTER_BIN")/.." && pwd)"
    rm -f "${FLUTTER_ROOT}/bin/cache/lockfile" 2>/dev/null || true
  fi
fi

if ! curl -sf -m 5 "http://${IP}:${RELAY_PORT}/health" >/dev/null 2>&1; then
  echo "WARNING: Relay http://${IP}:${RELAY_PORT}/health not reachable (sessions may fail)."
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
  --dart-define="RENDEZVOUS_URL=http://${IP}:${RENDEZVOUS_PORT}"
  --dart-define="RELAY_URL=http://${IP}:${RELAY_PORT}"
)
if [[ -n "$SIM_ID" ]]; then
  ARGS+=(-d "$SIM_ID")
fi

echo "==> flutter ${ARGS[*]}"
cd "$MOBILE"
exec flutter "${ARGS[@]}"
