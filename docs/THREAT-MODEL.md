# Nexus Remote Threat Model

Living document for remediation Phases 0-10. Scope: host daemon, mobile client,
rendezvous server, relay/TURN server, and self-hosted deployments.

## Assets

- Desktop control: mouse, keyboard, clipboard, file transfer, audio, and future
  Copilot actions.
- Session media: screen frames, window titles, cursor position, latency and
  transport stats.
- Pairing secrets: short pairing code, host static public key, client static key,
  trust-store pins, TURN credentials, and signaling tokens.
- Host availability: capture loop, input injector, dashboard, and update path.
- User privacy: device names, LAN IPs, public relay IPs, telemetry, crash logs.

## Adversaries

- Malicious rendezvous: swaps SDP, device IDs, host public keys, or signaling
  messages to attempt MITM or session takeover.
- LAN attacker: observes or tampers with local HTTP/WebSocket traffic, races
  pairing, or replays stale session messages.
- Stolen device ID attacker: learns a host UUID from logs, dashboard, or server
  state and attempts to control the host without the pairing code.
- Evil relay/TURN: forwards, drops, delays, or inspects traffic metadata.
- Malicious or compromised client: floods input, reads clipboard, sends unsafe
  file/audio requests, or abuses Copilot action APIs.
- Compromised update channel: serves a tampered host binary or rollback build.

## Trust Boundaries

- Host local dashboard is localhost-only and trusted only from the host user
  account.
- Rendezvous is untrusted for confidentiality and identity. Phase 1 binds the
  session to Noise static keys, pairing proof, SAS, and pinned trust.
- Relay/TURN is untrusted for content. Phase 1 wraps input/video in Noise E2EE;
  Phase 2 limits relay access with time-limited credentials.
- Mobile local storage is trusted only after device unlock; stored host keys are
  used as TOFU pins and must trigger warning on change.
- Update feeds are untrusted until signature and SHA-256 verification pass.

## Phase-1 Closures

- P1.1 defines the `nexus-secure` channel, Noise XX roles, auth message, SAS,
  key pinning, and encrypted application data envelope.
- P1.2 wires the host responder and blocks capture/input until secure transport
  and pairing proof succeed in enforced mode.
- P1.3 wires the mobile initiator and pins the host static key received during
  pairing lookup.
- P1.4 makes swapped host/client static keys abort, blocking rendezvous MITM.
- P1.5 makes the pairing code gate the data path, not just device lookup.
- P1.6 exposes SAS on host and mobile for human MITM verification.
- P1.7 persists trusted host/client keys and warns on identity changes.
- P1.8 flips fresh installs to enforced E2EE and disables plaintext release
  streaming.
- P1.9 adds regression tests for ciphertext, tampered fingerprints, wrong code,
  and deterministic SAS derivation.

## Open Risks

- Hardware and cellular NAT proof requires external devices and infra; code-side
  tests must not be recorded as real-world acceptance.
- macOS/Linux capture/input parity can widen the attack surface and requires
  platform-specific permission reviews.
- Copilot actions must ship read-only first, with preview/confirm, audit log,
  panic stop, allowlists, and destructive-action confirmation.
