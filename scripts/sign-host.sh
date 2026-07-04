#!/usr/bin/env bash
set -euo pipefail

platform="${1:?usage: scripts/sign-host.sh <macos|windows> <artifact>}"
artifact="${2:?usage: scripts/sign-host.sh <macos|windows> <artifact>}"

case "$platform" in
  macos|darwin)
    identity="${APPLE_DEVELOPER_ID_APPLICATION:-}"
    installer_identity="${APPLE_DEVELOPER_ID_INSTALLER:-}"
    apple_id="${APPLE_NOTARIZATION_APPLE_ID:-}"
    team_id="${APPLE_TEAM_ID:-}"
    password="${APPLE_NOTARIZATION_PASSWORD:-}"

    if [[ -z "$identity" && -z "$installer_identity" ]]; then
      echo "macOS signing skipped: APPLE_DEVELOPER_ID_APPLICATION/INSTALLER not set"
      exit 0
    fi

    case "$artifact" in
      *.app)
        codesign --force --timestamp --options runtime --sign "$identity" "$artifact"
        ;;
      *.pkg)
        if [[ -n "$installer_identity" ]]; then
          signed_pkg="${artifact%.pkg}-signed.pkg"
          productsign --sign "$installer_identity" "$artifact" "$signed_pkg"
          mv "$signed_pkg" "$artifact"
        fi
        ;;
      *.dmg)
        codesign --force --timestamp --sign "$identity" "$artifact"
        ;;
      *)
        echo "unsupported macOS artifact: $artifact" >&2
        exit 2
        ;;
    esac

    if [[ -n "$apple_id" && -n "$team_id" && -n "$password" ]]; then
      xcrun notarytool submit "$artifact" \
        --apple-id "$apple_id" \
        --team-id "$team_id" \
        --password "$password" \
        --wait
      if [[ "$artifact" == *.pkg || "$artifact" == *.dmg ]]; then
        xcrun stapler staple "$artifact"
      fi
    else
      echo "notarization skipped: Apple notarization env not fully set"
    fi
    ;;
  windows)
    cert_path="${WINDOWS_CODESIGN_CERT_PATH:-}"
    cert_password="${WINDOWS_CODESIGN_CERT_PASSWORD:-}"
    timestamp_url="${WINDOWS_CODESIGN_TIMESTAMP_URL:-http://timestamp.digicert.com}"
    if [[ -z "$cert_path" || -z "$cert_password" ]]; then
      echo "Windows signing skipped: WINDOWS_CODESIGN_CERT_PATH/PASSWORD not set"
      exit 0
    fi
    powershell.exe -NoProfile -Command \
      "signtool sign /fd SHA256 /tr '$timestamp_url' /td SHA256 /f '$cert_path' /p '$cert_password' '$artifact'"
    ;;
  *)
    echo "unsupported signing platform: $platform" >&2
    exit 2
    ;;
esac
