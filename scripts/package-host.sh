#!/usr/bin/env bash
set -euo pipefail

platform="${1:-$(uname -s | tr '[:upper:]' '[:lower:]')}"
out_dir="${2:-dist/host}"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
host_dir="$repo_root/apps/host-daemon"
version="$(grep '^version = ' "$host_dir/Cargo.toml" | head -1 | cut -d '"' -f2)"

mkdir -p "$out_dir"

(
  cd "$host_dir"
  cargo build --release
)

case "$platform" in
  macos|darwin)
    pkg_root="$out_dir/pkgroot"
    app_root="$pkg_root/Applications/Nexus Host.app/Contents/MacOS"
    mkdir -p "$app_root"
    cp "$host_dir/target/release/nexus-host-daemon" "$app_root/nexus-host-daemon"
    if command -v pkgbuild >/dev/null 2>&1; then
      pkgbuild \
        --root "$pkg_root" \
        --identifier "com.nexus.remote.host" \
        --version "$version" \
        "$out_dir/NexusHost-macOS.pkg"
    fi
    if command -v hdiutil >/dev/null 2>&1; then
      dmg_src="$out_dir/dmgroot"
      rm -rf "$dmg_src"
      mkdir -p "$dmg_src"
      cp -R "$pkg_root/Applications/Nexus Host.app" "$dmg_src/"
      hdiutil create -volname "Nexus Host" -srcfolder "$dmg_src" -ov -format UDZO "$out_dir/NexusHost-macOS.dmg"
    fi
    ;;
  linux)
    deb_root="$out_dir/debroot"
    rm -rf "$deb_root"
    mkdir -p "$deb_root/DEBIAN" "$deb_root/usr/bin"
    cp "$host_dir/target/release/nexus-host-daemon" "$deb_root/usr/bin/nexus-host-daemon"
    cat > "$deb_root/DEBIAN/control" <<CONTROL
Package: nexus-host
Version: $version
Section: net
Priority: optional
Architecture: amd64
Maintainer: Nexus Remote Contributors
Description: Nexus Remote host daemon
CONTROL
    if command -v dpkg-deb >/dev/null 2>&1; then
      dpkg-deb --build "$deb_root" "$out_dir/nexus-host_${version}_amd64.deb"
    fi

    appdir="$out_dir/NexusHost.AppDir"
    rm -rf "$appdir"
    mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications"
    cp "$host_dir/target/release/nexus-host-daemon" "$appdir/usr/bin/nexus-host-daemon"
    cat > "$appdir/AppRun" <<'APPRUN'
#!/usr/bin/env bash
exec "$(dirname "$0")/usr/bin/nexus-host-daemon" "$@"
APPRUN
    chmod +x "$appdir/AppRun"
    cat > "$appdir/usr/share/applications/nexus-host.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Nexus Host
Exec=nexus-host-daemon
Categories=Network;RemoteAccess;
DESKTOP
    tar -C "$out_dir" -czf "$out_dir/NexusHost.AppDir.tar.gz" "NexusHost.AppDir"

    cat > "$out_dir/com.nexus.remote.host.flatpak.json" <<'FLATPAK'
{
  "app-id": "com.nexus.remote.host",
  "runtime": "org.freedesktop.Platform",
  "runtime-version": "24.08",
  "sdk": "org.freedesktop.Sdk",
  "command": "nexus-host-daemon",
  "finish-args": [
    "--share=network",
    "--socket=wayland",
    "--socket=x11",
    "--device=all"
  ],
  "modules": []
}
FLATPAK
    ;;
  windows|mingw*|msys*)
    cp "$host_dir/target/release/nexus-host-daemon.exe" "$out_dir/nexus-host-daemon.exe"
    ;;
  *)
    echo "unknown platform: $platform" >&2
    exit 2
    ;;
esac
