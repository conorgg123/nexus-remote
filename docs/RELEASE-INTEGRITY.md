# Release Integrity

Phase 5 release hardening is enforced in packaging and update verification:

- Windows packages are Authenticode-signed when `WINDOWS_SIGN_CERT_PFX_B64` and `WINDOWS_SIGN_CERT_PASSWORD` are present.
- macOS packages are Developer ID signed when `APPLE_DEVELOPER_ID_APPLICATION` is present, then notarized when Apple notarization secrets are present.
- Auto-update manifests carry `version`, `url`, `sha256`, and an Ed25519 `signature`.
- Host update verification rejects any artifact whose SHA-256 or signature does not match.
- Failed update verification leaves the current binary untouched; apply/rollback code must only move staged binaries after verification succeeds.

Expected CI secrets:

- `WINDOWS_SIGN_CERT_PFX_B64`
- `WINDOWS_SIGN_CERT_PASSWORD`
- `APPLE_DEVELOPER_ID_APPLICATION`
- `APPLE_ID`
- `APPLE_TEAM_ID`
- `APPLE_APP_SPECIFIC_PASSWORD`

Local dry run:

```bash
NEXUS_PACKAGE_DRY_RUN=1 scripts/package-host.sh
```
