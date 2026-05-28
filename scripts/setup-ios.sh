#!/usr/bin/env bash
# Bootstrap or refresh the iOS Xcode project for Nexus Remote.
# Requires: macOS, Xcode, CocoaPods, Flutter SDK
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MOBILE="$ROOT/apps/mobile"

cd "$MOBILE"

echo "==> flutter pub get"
flutter pub get

echo "==> Regenerate iOS platform files (safe merge)"
flutter create --platforms=ios --org com.nexus .

echo "==> pod install"
cd ios
pod install --repo-update
cd ..

echo ""
echo "Done. Open ios/Runner.xcworkspace in Xcode, or run:"
echo "  flutter run -d ios --dart-define=RENDEZVOUS_URL=http://YOUR_LAN_IP:18080"
