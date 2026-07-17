#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

run_case() {
  local name="$1"
  local mode="$2"
  printf 'connectivity case: %s (%s)\n' "$name" "$mode"
  NEXUS_CONNECTIVITY_MODE="$mode" "$ROOT/scripts/connectivity-ci.sh"
}

run_case open-nat p2p
run_case relay-only relay

printf 'connectivity matrix ok\n'
