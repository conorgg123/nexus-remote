#!/usr/bin/env bash
# Wait for Windows Nexus stack, then launch iOS simulator client.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IP="${1:-}"

if [[ -z "$IP" && -f "$ROOT/scripts/.windows-lan-ip" ]]; then
  IP="$(tr -d '[:space:]' < "$ROOT/scripts/.windows-lan-ip")"
fi
IP="${IP:-10.95.16.98}"

echo "Waiting for Windows Nexus at http://${IP}:18080/health ..."
echo "(Start on Windows: scripts\\start-windows-for-ios.bat)"
echo ""

for i in $(seq 1 120); do
  if curl -sf -m 2 "http://${IP}:18080/health" 2>/dev/null | grep -qx OK; then
    echo "Windows rendezvous is up."
    exec "$ROOT/scripts/run-ios-simulator.sh" "$IP"
  fi
  sleep 5
done

echo "Timed out after 10 minutes. Is the Windows PC on the same Wi‑Fi?"
exit 1
