#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${TARGET:-release}"
BIN_DIR="$ROOT/apps/host-daemon/target/$TARGET"
DIST="$ROOT/dist/host"
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
VERSION="$(grep '^version = ' "$ROOT/apps/host-daemon/Cargo.toml" | head -1 | cut -d'"' -f2)"

mkdir -p "$DIST"

sign_windows_binary() {
  local bin="$1"
  if [[ -z "${WINDOWS_SIGN_CERT_PFX_B64:-}" || -z "${WINDOWS_SIGN_CERT_PASSWORD:-}" ]]; then
    printf 'Windows signing skipped: WINDOWS_SIGN_CERT_PFX_B64/WINDOWS_SIGN_CERT_PASSWORD unset\n'
    return 0
  fi
  if ! command -v signtool.exe >/dev/null 2>&1 && ! command -v signtool >/dev/null 2>&1; then
    printf 'Windows signing skipped: signtool unavailable\n'
    return 0
  fi
  local cert="$DIST/windows-signing.pfx"
  printf '%s' "$WINDOWS_SIGN_CERT_PFX_B64" | base64 --decode > "$cert"
  local tool="signtool"
  command -v signtool.exe >/dev/null 2>&1 && tool="signtool.exe"
  "$tool" sign /fd SHA256 /td SHA256 /tr http://timestamp.digicert.com \
    /f "$cert" /p "$WINDOWS_SIGN_CERT_PASSWORD" "$bin"
  rm -f "$cert"
}

sign_and_notarize_macos() {
  local bin="$1"
  if [[ -z "${APPLE_DEVELOPER_ID_APPLICATION:-}" ]]; then
    printf 'macOS signing skipped: APPLE_DEVELOPER_ID_APPLICATION unset\n'
    return 0
  fi
  codesign --force --timestamp --options runtime \
    --sign "$APPLE_DEVELOPER_ID_APPLICATION" "$bin"
  if [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" ]]; then
    local zip="$DIST/notarize-$VERSION.zip"
    ditto -c -k --keepParent "$bin" "$zip"
    xcrun notarytool submit "$zip" \
      --apple-id "$APPLE_ID" \
      --team-id "$APPLE_TEAM_ID" \
      --password "$APPLE_APP_SPECIFIC_PASSWORD" \
      --wait
    rm -f "$zip"
  else
    printf 'macOS notarization skipped: APPLE_ID/APPLE_TEAM_ID/APPLE_APP_SPECIFIC_PASSWORD unset\n'
  fi
}

case "$OS" in
  mingw*|msys*|cygwin*) BIN="$BIN_DIR/nexus-host-daemon.exe"; PLATFORM="windows" ;;
  darwin*) BIN="$BIN_DIR/nexus-host-daemon"; PLATFORM="macos" ;;
  linux*) BIN="$BIN_DIR/nexus-host-daemon"; PLATFORM="linux" ;;
  *) BIN="$BIN_DIR/nexus-host-daemon"; PLATFORM="$OS" ;;
esac

if [[ ! -x "$BIN" && "${NEXUS_PACKAGE_DRY_RUN:-0}" != "1" ]]; then
  cargo build --release --manifest-path "$ROOT/apps/host-daemon/Cargo.toml"
fi

STAGE="$DIST/nexus-host-$PLATFORM-$ARCH"
rm -rf "$STAGE"
mkdir -p "$STAGE"
if [[ -f "$BIN" ]]; then
  cp "$BIN" "$STAGE/"
else
  printf 'dry-run placeholder\n' > "$STAGE/nexus-host-daemon"
fi
if [[ "$PLATFORM" == "windows" && -f "$STAGE/$(basename "$BIN")" ]]; then
  sign_windows_binary "$STAGE/$(basename "$BIN")"
fi
if [[ "$PLATFORM" == "macos" && -f "$STAGE/nexus-host-daemon" ]]; then
  sign_and_notarize_macos "$STAGE/nexus-host-daemon"
fi
cp "$ROOT/README.md" "$STAGE/"
cp "$ROOT/docs/CONNECTIVITY.md" "$STAGE/"

tar -C "$DIST" -czf "$DIST/nexus-host-$PLATFORM-$ARCH-$VERSION.tar.gz" "$(basename "$STAGE")"

if [[ "$PLATFORM" == "macos" ]]; then
  PKG_ROOT="$DIST/pkgroot/usr/local/bin"
  rm -rf "$DIST/pkgroot"
  mkdir -p "$PKG_ROOT"
  cp "$STAGE/nexus-host-daemon" "$PKG_ROOT/nexus-host-daemon"
  if command -v pkgbuild >/dev/null 2>&1; then
    pkgbuild --root "$DIST/pkgroot" \
      --identifier com.nexus.remote.host \
      --version "$VERSION" \
      "$DIST/NexusHost-$VERSION.pkg"
  fi
  if command -v hdiutil >/dev/null 2>&1; then
    hdiutil create -volname "Nexus Host" \
      -srcfolder "$STAGE" \
      -ov -format UDZO \
      "$DIST/NexusHost-$VERSION.dmg" >/dev/null
  fi
fi

if [[ "$PLATFORM" == "linux" ]]; then
  DEB_ROOT="$DIST/debroot"
  rm -rf "$DEB_ROOT"
  mkdir -p "$DEB_ROOT/DEBIAN" "$DEB_ROOT/usr/bin"
  cp "$STAGE/nexus-host-daemon" "$DEB_ROOT/usr/bin/nexus-host-daemon"
  cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: nexus-host
Version: $VERSION
Section: net
Priority: optional
Architecture: amd64
Maintainer: Nexus Remote Contributors
Description: Nexus Remote host daemon
EOF
  if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --build "$DEB_ROOT" "$DIST/nexus-host_${VERSION}_amd64.deb" >/dev/null
  fi
  cat > "$DIST/NexusHost.AppImage" <<'EOF'
#!/usr/bin/env bash
DIR="$(cd "$(dirname "$0")" && pwd)"
exec "$DIR/nexus-host-daemon" "$@"
EOF
  chmod +x "$DIST/NexusHost.AppImage"
  mkdir -p "$DIST/flatpak"
  cat > "$DIST/flatpak/com.nexus.RemoteHost.yml" <<EOF
app-id: com.nexus.RemoteHost
runtime: org.freedesktop.Platform
runtime-version: '23.08'
sdk: org.freedesktop.Sdk
command: nexus-host-daemon
modules:
  - name: nexus-host
    buildsystem: simple
    build-commands:
      - install -Dm755 nexus-host-daemon /app/bin/nexus-host-daemon
    sources:
      - type: file
        path: ../nexus-host-linux-$ARCH/nexus-host-daemon
EOF
fi

printf '%s\n' "$DIST"
