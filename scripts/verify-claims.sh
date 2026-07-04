#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

grep -R "E2EE" "$repo_root/PROGRESS.md" >/dev/null
grep -R "SecurityMode::Enforced" "$repo_root/apps/host-daemon/src/config.rs" >/dev/null
grep -R "session_timeout_mins" "$repo_root/apps/host-daemon/src/config.rs" >/dev/null
grep -R "signaling token" "$repo_root/changes_summary.md" >/dev/null

echo "docs claims ok"
