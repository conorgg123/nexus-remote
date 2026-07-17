#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CRATE="$ROOT/shared/nexus-noise"
ANDROID_OUT="$ROOT/apps/mobile/android/app/src/main/jniLibs"
IOS_OUT="$ROOT/apps/mobile/ios/Frameworks/nexus_noise.framework"
CARGO_BIN="${CARGO_BIN:-rustup run stable cargo}"
RUSTUP_BIN="${RUSTUP_BIN:-rustup}"
export RUSTC="${RUSTC:-$($RUSTUP_BIN which rustc)}"

find_android_ndk() {
  if [[ -n "${ANDROID_NDK_HOME:-}" && -d "$ANDROID_NDK_HOME" ]]; then
    echo "$ANDROID_NDK_HOME"
    return
  fi
  if [[ -n "${ANDROID_NDK_LATEST_HOME:-}" && -d "$ANDROID_NDK_LATEST_HOME" ]]; then
    echo "$ANDROID_NDK_LATEST_HOME"
    return
  fi
  if [[ -n "${ANDROID_HOME:-}" && -d "$ANDROID_HOME/ndk" ]]; then
    find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d | sort | tail -1
    return
  fi
  if [[ -d "$HOME/Library/Android/sdk/ndk" ]]; then
    find "$HOME/Library/Android/sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort | tail -1
    return
  fi
}

configure_android_linker() {
  local ndk
  ndk="$(find_android_ndk || true)"
  if [[ -z "$ndk" ]]; then
    echo "Android NDK not found. Install NDK or set ANDROID_NDK_HOME." >&2
    exit 1
  fi
  local host_tag
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) host_tag="darwin-arm64" ;;
    Darwin-*) host_tag="darwin-x86_64" ;;
    Linux-*) host_tag="linux-x86_64" ;;
    *) echo "Unsupported Android NDK host: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
  if [[ ! -d "$ndk/toolchains/llvm/prebuilt/$host_tag" && "$(uname -s)-$(uname -m)" == "Darwin-arm64" && -d "$ndk/toolchains/llvm/prebuilt/darwin-x86_64" ]]; then
    host_tag="darwin-x86_64"
  fi
  local clang="$ndk/toolchains/llvm/prebuilt/$host_tag/bin/aarch64-linux-android23-clang"
  if [[ ! -x "$clang" ]]; then
    echo "Android linker not found: $clang" >&2
    exit 1
  fi
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
}

build_android() {
  local target="$1"
  local abi="$2"
  configure_android_linker
  $RUSTUP_BIN target add "$target" >/dev/null
  $CARGO_BIN build --manifest-path "$CRATE/Cargo.toml" --release --target "$target"
  mkdir -p "$ANDROID_OUT/$abi"
  cp "$CRATE/target/$target/release/libnexus_noise.so" "$ANDROID_OUT/$abi/libnexus_noise.so"
}

build_ios_framework() {
  local target="$1"
  $RUSTUP_BIN target add "$target" >/dev/null
  $CARGO_BIN build --manifest-path "$CRATE/Cargo.toml" --release --target "$target"
  mkdir -p "$IOS_OUT"
  cp "$CRATE/target/$target/release/libnexus_noise.dylib" "$IOS_OUT/nexus_noise"
  chmod 755 "$IOS_OUT/nexus_noise"
  install_name_tool -id '@rpath/nexus_noise.framework/nexus_noise' "$IOS_OUT/nexus_noise"
  cat >"$IOS_OUT/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>nexus_noise</string>
  <key>CFBundleIdentifier</key><string>com.nexus.remote.nexus-noise</string>
  <key>CFBundleName</key><string>nexus_noise</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>MinimumOSVersion</key><string>13.0</string>
</dict></plist>
PLIST
}

case "${1:-all}" in
  android)
    build_android aarch64-linux-android arm64-v8a
    ;;
  ios-sim)
    build_ios_framework aarch64-apple-ios-sim
    ;;
  ios-device)
    build_ios_framework aarch64-apple-ios
    ;;
  all)
    build_android aarch64-linux-android arm64-v8a
    build_ios_framework aarch64-apple-ios
    ;;
  *)
    echo "usage: $0 [all|android|ios-sim|ios-device]" >&2
    exit 2
    ;;
esac
