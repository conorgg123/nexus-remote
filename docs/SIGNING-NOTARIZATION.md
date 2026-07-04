# Host Signing and Notarization

P5.3 signing is driven by `scripts/sign-host.sh`.

Required CI secrets:

- `APPLE_DEVELOPER_ID_APPLICATION`
- `APPLE_DEVELOPER_ID_INSTALLER`
- `APPLE_NOTARIZATION_APPLE_ID`
- `APPLE_NOTARIZATION_PASSWORD`
- `APPLE_TEAM_ID`
- `WINDOWS_CODESIGN_CERT_PATH`
- `WINDOWS_CODESIGN_CERT_PASSWORD`
- `WINDOWS_CODESIGN_TIMESTAMP_URL`

Unsigned local builds remain supported. The script exits successfully and prints a skip reason when signing secrets are absent.
