# Telemetry

Telemetry is off by default.

Allowed event schema:

- event name
- schema version
- app/host version
- coarse success/failure state
- timing bucket

Disallowed:

- session content
- clipboard content
- screen/frame pixels
- typed text
- exact IP address retention
- filenames or file contents

Users can disable telemetry in mobile Settings. Host events must use privacy-safe
schema helpers before any upload code is enabled.
