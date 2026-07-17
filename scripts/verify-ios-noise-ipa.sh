#!/usr/bin/env bash
set -euo pipefail

IPA="${1:-apps/mobile/build/ios/ipa/nexus_mobile.ipa}"
if [[ ! -f "$IPA" ]]; then
  echo "IPA not found: $IPA" >&2
  exit 2
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/nexus-noise-ipa.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
unzip -q "$IPA" -d "$WORK"

APP="$(find "$WORK/Payload" -maxdepth 1 -name '*.app' -print -quit)"
if [[ -z "$APP" ]]; then
  echo "No app bundle found in IPA: $IPA" >&2
  exit 1
fi

NOISE_INFO="$APP/Frameworks/nexus_noise.framework/Info.plist"
if [[ ! -f "$NOISE_INFO" ]]; then
  echo "Nexus Noise framework is not embedded in the IPA" >&2
  exit 1
fi
minimum_os="$(/usr/libexec/PlistBuddy -c 'Print :MinimumOSVersion' "$NOISE_INFO" 2>/dev/null || true)"
if [[ -z "$minimum_os" ]]; then
  echo "Nexus Noise framework is missing MinimumOSVersion" >&2
  exit 1
fi

symbols="$(
  find "$APP" -type f -print0 |
    xargs -0 -I{} sh -c '/usr/bin/nm -gU "$1" 2>/dev/null || true' sh "{}"
)"

required=(
  nexus_noise_buffer_free
  nexus_noise_initiator_new
  nexus_noise_responder_new
  nexus_noise_free
  nexus_noise_write_handshake
  nexus_noise_read_handshake
  nexus_noise_handshake_hash
  nexus_noise_remote_static
  nexus_noise_is_transport
  nexus_noise_encrypt
  nexus_noise_decrypt
)

missing=0
for symbol in "${required[@]}"; do
  if ! grep -Eq "[[:space:]]_?${symbol}$" <<<"$symbols"; then
    echo "Missing iOS FFI symbol: $symbol" >&2
    missing=1
  fi
done

if (( missing )); then
  exit 1
fi

echo "PASS: Nexus Noise framework and FFI symbols are valid in $(basename "$IPA")"
