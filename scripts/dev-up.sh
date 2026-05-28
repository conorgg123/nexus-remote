#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

LAN_IP="${LAN_IP:-127.0.0.1}"
SKIP_DOCKER="${SKIP_DOCKER:-0}"

echo "Nexus Remote - Development Environment"
echo "======================================"

if [[ "$SKIP_DOCKER" != "1" ]]; then
  echo "Starting rendezvous + relay (docker compose)..."
  docker compose -f docker-compose.dev.yml up -d --build
fi

export NEXUS_RENDEZVOUS_URL="http://${LAN_IP}:18080"
export NEXUS_RELAY_URL="http://${LAN_IP}:18081"
export NEXUS_SIGNALING_URL="ws://${LAN_IP}:18080/api/v1/signaling"

echo ""
echo "Environment:"
echo "  NEXUS_RENDEZVOUS_URL=$NEXUS_RENDEZVOUS_URL"
echo "  NEXUS_RELAY_URL=$NEXUS_RELAY_URL"
echo "  NEXUS_SIGNALING_URL=$NEXUS_SIGNALING_URL"
echo ""
echo "Host:  cd apps/host-daemon && cargo run"
echo "Mobile: cd apps/mobile && flutter run --dart-define=RENDEZVOUS_URL=http://${LAN_IP}:18080 --dart-define=SIGNALING_URL=ws://${LAN_IP}:18080/api/v1/signaling"
