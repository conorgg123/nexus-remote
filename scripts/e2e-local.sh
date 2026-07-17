#!/usr/bin/env bash
# Nexus Remote - local loopback E2E smoke test (rendezvous + relay/TURN token).

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
COMPOSE_FILE="${NEXUS_E2E_COMPOSE_FILE:-docker-compose.dev.yml}"
RENDEZVOUS_URL="${NEXUS_E2E_RENDEZVOUS_URL:-http://127.0.0.1:18080}"
RELAY_URL="${NEXUS_E2E_RELAY_URL:-http://127.0.0.1:18081}"
TIMEOUT_SECONDS="${NEXUS_E2E_TIMEOUT_SECONDS:-60}"
BUILD_STACK=1
KEEP_STACK=0

usage() {
  cat <<'USAGE'
Usage: scripts/e2e-local.sh [options]

Options:
  --rendezvous-url URL   Rendezvous base URL (default: http://127.0.0.1:18080)
  --relay-url URL        Relay base URL (default: http://127.0.0.1:18081)
  --compose-file PATH    Docker Compose file (default: docker-compose.dev.yml)
  --timeout SECONDS      Health wait timeout (default: 60)
  --no-build             Start compose services without rebuilding images
  --keep-stack           Leave compose services running after the smoke test
  -h, --help             Show this help
USAGE
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --rendezvous-url)
      RENDEZVOUS_URL="$2"
      shift 2
      ;;
    --relay-url)
      RELAY_URL="$2"
      shift 2
      ;;
    --compose-file)
      COMPOSE_FILE="$2"
      shift 2
      ;;
    --timeout)
      TIMEOUT_SECONDS="$2"
      shift 2
      ;;
    --no-build)
      BUILD_STACK=0
      shift
      ;;
    --keep-stack)
      KEEP_STACK=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Missing required command: $1" >&2
    exit 127
  fi
}

wait_http() {
  local url="$1"
  local name="$2"
  local deadline=$((SECONDS + TIMEOUT_SECONDS))

  until curl -fsS --max-time 2 "$url" >/dev/null 2>&1; do
    if (( SECONDS >= deadline )); then
      echo "FAIL: timed out waiting for $name at $url" >&2
      docker compose -f "$COMPOSE_FILE" logs "$name" >&2 || true
      exit 1
    fi
    sleep 2
  done
  echo "OK: $name health"
}

json_field() {
  local field="$1"
  python3 -c 'import json,sys; data=json.load(sys.stdin); print(data.get(sys.argv[1], ""))' "$field"
}

require_cmd curl
require_cmd docker
require_cmd python3

cd "$ROOT"

cleanup() {
  if [[ "$KEEP_STACK" -eq 0 ]]; then
    docker compose -f "$COMPOSE_FILE" down -v --remove-orphans >/dev/null
  fi
}
trap cleanup EXIT

echo "E2E loopback smoke: compose=$COMPOSE_FILE rendezvous=$RENDEZVOUS_URL relay=$RELAY_URL"

if [[ "$BUILD_STACK" -eq 1 ]]; then
  docker compose -f "$COMPOSE_FILE" up -d --build
else
  docker compose -f "$COMPOSE_FILE" up -d
fi

wait_http "$RENDEZVOUS_URL/health" rendezvous
wait_http "$RELAY_URL/health" relay

register_body='{"device_id":"e2e-loopback-host","public_key":"dGVzdC1wdWJsaWMta2V5LWJhc2U2NA==","name":"E2E Loopback Host","platform":"ci","local_ip":"127.0.0.1"}'
registration="$(curl -fsS --max-time 5 -X POST "$RENDEZVOUS_URL/api/v1/devices/register" \
  -H "Content-Type: application/json" \
  -d "$register_body")"
pairing_code="$(printf '%s' "$registration" | json_field pairing_code)"
host_signaling_token="$(printf '%s' "$registration" | json_field signaling_token)"
if [[ -z "$pairing_code" || -z "$host_signaling_token" ]]; then
  echo "FAIL: registration response missing pairing_code or signaling_token" >&2
  echo "$registration" >&2
  exit 1
fi
echo "OK: host registered"

lookup="$(curl -fsS --max-time 5 "$RENDEZVOUS_URL/api/v1/devices/lookup/$pairing_code?client_id=e2e-loopback-mobile")"
lookup_id="$(printf '%s' "$lookup" | json_field id)"
mobile_signaling_token="$(printf '%s' "$lookup" | json_field signaling_token)"
if [[ "$lookup_id" != "e2e-loopback-host" || -z "$mobile_signaling_token" ]]; then
  echo "FAIL: lookup returned id '$lookup_id' or missing signaling_token" >&2
  echo "$lookup" >&2
  exit 1
fi
echo "OK: pairing lookup"

relay_token="$(curl -fsS --max-time 5 -X POST "$RELAY_URL/api/v1/relay/token" \
  -H "Content-Type: application/json" \
  -d '{"device_id":"e2e-loopback-host"}')"
turn_url_count="$(printf '%s' "$relay_token" | python3 -c 'import json,sys; data=json.load(sys.stdin); urls=data.get("urls") or []; print(len([u for u in urls if isinstance(u, str) and u.startswith("turn:")]))')"
credential="$(printf '%s' "$relay_token" | json_field credential)"
if [[ "$turn_url_count" -lt 1 || -z "$credential" ]]; then
  echo "FAIL: relay token missing turn: urls or credential" >&2
  echo "$relay_token" >&2
  exit 1
fi
echo "OK: relay TURN token"

echo "E2E loopback smoke test passed."
