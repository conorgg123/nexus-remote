#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

cd "$ROOT/apps/host-daemon"
cargo test --test loopback_session
cargo test --test e2ee_session
cargo test security::tests::pairing_proof_binds_code_to_handshake_hash
cargo test security::tests::trusted_peer_store_rejects_changed_static_key
cargo test security::tests::app_data_frame_round_trips_ciphertext_envelope
cargo test security::tests::enforced_session_authenticates_encrypts_and_rejects_downgrade_or_tamper

cd "$ROOT/shared/nexus-noise"
cargo test
cargo build --release

case "$(uname -s)" in
  Darwin) LIB="$ROOT/shared/nexus-noise/target/release/libnexus_noise.dylib" ;;
  Linux) LIB="$ROOT/shared/nexus-noise/target/release/libnexus_noise.so" ;;
  *) LIB="" ;;
esac

cd "$ROOT/apps/mobile"
flutter analyze --no-fatal-infos --no-fatal-warnings
if [[ -n "$LIB" && -f "$LIB" ]]; then
  NEXUS_NOISE_LIBRARY_PATH="$LIB" flutter test test/noise_ffi_test.dart
else
  flutter test test/noise_ffi_test.dart
fi
flutter test test/noise_service_test.dart test/device_test.dart
if command -v xcrun >/dev/null 2>&1; then
  "$ROOT/scripts/build-nexus-noise-mobile.sh" ios-sim
  DEVICE_ID="$(xcrun simctl list devices available 'iPhone 16' | awk -F'[()]' '/Booted|Shutdown/ { print $2; exit }')"
  if [[ -n "$DEVICE_ID" ]]; then
    xcrun simctl boot "$DEVICE_ID" 2>/dev/null || true
    xcrun simctl bootstatus "$DEVICE_ID" -b
    flutter test integration_test/e2ee_test.dart -d "$DEVICE_ID"
  fi
fi

cd "$ROOT/servers/rendezvous"
go test ./...
go vet ./...
