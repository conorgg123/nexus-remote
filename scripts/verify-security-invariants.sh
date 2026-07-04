#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

grep -R "mode: SecurityMode::Enforced" "$repo_root/apps/host-daemon/src/config.rs" >/dev/null
grep -R "return MobileSecurityMode.enforced" "$repo_root/apps/mobile/lib/services/noise_service.dart" >/dev/null
grep -R "release_builds_cannot_downgrade_to_plaintext_demo_mode" "$repo_root/apps/host-daemon/tests/e2ee_session.rs" >/dev/null
grep -R "flutter test integration_test -d flutter-tester" "$repo_root/.github/workflows/ci.yml" >/dev/null

echo "security invariants ok"
