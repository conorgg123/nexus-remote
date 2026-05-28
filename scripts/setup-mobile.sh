#!/usr/bin/env bash
# Bootstrap or refresh Flutter platform folders (Android + iOS)
set -euo pipefail

ORG="${ORG:-com.nexus}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MOBILE="$ROOT/apps/mobile"

command -v flutter >/dev/null || {
  echo "Flutter not found on PATH. See https://docs.flutter.dev/get-started/install"
  exit 1
}

cd "$MOBILE"

echo "==> flutter pub get"
flutter pub get

echo "==> flutter create --platforms=android,ios --org $ORG ."
flutter create --platforms=android,ios --org "$ORG" .

echo ""
echo "Done. Android:"
echo "  flutter run --dart-define=RENDEZVOUS_URL=http://YOUR_LAN_IP:18080"
echo "iOS (Mac): ./scripts/setup-ios.sh"
