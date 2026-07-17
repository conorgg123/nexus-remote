#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

"$ROOT/scripts/e2e-local.sh"

cd "$ROOT/servers/relay"
go test ./...
go vet ./...

cd "$ROOT/servers/rendezvous"
go test ./...
go vet ./...

cd "$ROOT/apps/host-daemon"
cargo test network::tests::classify_nat_type_marks_changed_mapping_symmetric

cd "$ROOT/apps/mobile"
flutter test test/device_test.dart test/relay_ice_test.dart
