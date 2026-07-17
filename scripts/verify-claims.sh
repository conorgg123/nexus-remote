#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

require_grep() {
  local pattern="$1"
  local file="$2"
  if ! grep -Eq "$pattern" "$ROOT/$file"; then
    printf 'claim check failed: %s missing %s\n' "$file" "$pattern" >&2
    exit 1
  fi
}

require_grep 'mode: SecurityMode::Enforced' 'apps/host-daemon/src/config.rs'
require_grep 'PAIRING_CODE_EXPIRY_SECS: u64 = 600' 'apps/host-daemon/src/security.rs'
require_grep 'NEXUS_SECURE_CHANNEL: &str = "nexus-secure"' 'apps/host-daemon/src/security.rs'
require_grep 'verify_pairing_proof' 'apps/host-daemon/src/session.rs'
require_grep 'APP_FRAME_INPUT_JSON|APP_FRAME_VIDEO' 'apps/host-daemon/src/security.rs'
require_grep 'Noise XX|SAS|10 min|600s|600 seconds' 'README.md'
require_grep 'Noise XX|SAS|10 min|600s|600 seconds' 'docs/SECURITY-REVIEW.md'

printf 'claims ok\n'
