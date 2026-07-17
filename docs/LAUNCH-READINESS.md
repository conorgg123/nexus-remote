# Launch Readiness

Launch gate:

- Host CI green: format, tests, clippy, release build.
- Mobile CI green: analyze, tests, native Noise library available.
- Go servers green: rendezvous, relay, fabric.
- Security invariant suite green.
- Connectivity matrix green.
- `scripts/verify-claims.sh` green.
- Signed Windows and macOS packages generated when secrets exist.
- Linux archive, `.deb`, AppImage wrapper, and Flatpak manifest generated.
- Release integrity doc, threat model, Fabric guide, Copilot guide, telemetry doc published.
- Trust Center available in mobile app.

Hero demo checklist:

1. Phone on cellular pairs with host.
2. Trust Center shows E2EE and transport.
3. Session displays live video.
4. Clipboard/file transfer works.
5. Copilot read-only preview runs, then confirmed action executes.
