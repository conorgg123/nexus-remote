#!/usr/bin/env bash
# Build dist/Nexus Host.app — release host binary, bundled + signed.
# Prefer a stable Apple codesigning identity so macOS Screen Recording /
# Accessibility grants survive rebuilds. Falls back to ad-hoc only when no local
# signing identity exists.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"
export PATH="$HOME/.cargo/bin:$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
APP="dist/Nexus Host.app"

echo "==> cargo build --release"
( cd apps/host-daemon && cargo build --release 2>&1 | tail -1 )

echo "==> assembling $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp apps/host-daemon/target/release/nexus-host-daemon "$APP/Contents/MacOS/nexus-host-daemon"
# Info.plist is committed under dist/.keep or regenerated here if missing:
if [[ ! -f "$APP/Contents/Info.plist" ]]; then
cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.nexus.remote.host</string>
  <key>CFBundleName</key><string>Nexus Host</string>
  <key>CFBundleDisplayName</key><string>Nexus Host</string>
  <key>CFBundleExecutable</key><string>nexus-host-daemon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
  <key>NSScreenCaptureUsageDescription</key><string>Nexus streams this Mac's screen to your paired iPhone.</string>
  <key>NSAppleEventsUsageDescription</key><string>Nexus activates apps you switch to from your iPhone.</string>
</dict></plist>
PLIST
fi

signing_identity="${NEXUS_HOST_CODESIGN_IDENTITY:-}"
if [[ -z "$signing_identity" ]]; then
  signing_identity="$(
    security find-identity -v -p codesigning 2>/dev/null \
      | awk -F'"' '/Apple Development:/ { print $2; exit }'
  )"
fi
if [[ -z "$signing_identity" ]]; then
  signing_identity="$(
    security find-identity -v -p codesigning 2>/dev/null \
      | awk -F'"' '/Apple Distribution:/ { print $2; exit }'
  )"
fi
if [[ -z "$signing_identity" ]]; then
  signing_identity="-"
  echo "==> codesign: ad-hoc fallback"
else
  echo "==> codesign: $signing_identity"
fi
codesign --force --deep --sign "$signing_identity" "$APP"
codesign --verify --verbose=2 "$APP"
xattr -dr com.apple.quarantine "$APP" 2>/dev/null || true
echo "==> built: $ROOT/$APP"
