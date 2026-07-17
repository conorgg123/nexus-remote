#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

(cd "$ROOT/apps/host-daemon" && cargo fmt --check && cargo test && cargo clippy -- -D warnings && cargo build --release)
(cd "$ROOT/servers/rendezvous" && go test ./...)
(cd "$ROOT/servers/relay" && go test ./...)
(cd "$ROOT/servers/fabric" && go test ./...)
(cd "$ROOT/apps/mobile" && flutter analyze --no-fatal-infos --no-fatal-warnings && flutter test)
"$ROOT/scripts/verify-claims.sh"
NEXUS_PACKAGE_DRY_RUN=1 "$ROOT/scripts/package-host.sh" >/dev/null

printf 'launch readiness ok\n'
