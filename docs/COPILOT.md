# Nexus Copilot

Copilot runs inside existing E2EE session.

Current shipped guardrails:

- Host action API accepts structured actions only.
- Destructive text/chords require explicit confirmation.
- Mobile preview plan marks destructive steps.
- Audit entries record action type, allow/deny, confirmation need.
- BYO/local model endpoint is configurable in Settings.

Initial mode is read-only: inspect visible windows, summarize context, then ask
before any host action.
