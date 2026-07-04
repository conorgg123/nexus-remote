# Phase 1 — Trust (E2EE + Auth): IDE Prompt Pack (P1.1 → P1.9)

Run these **in order**, one per PR, in an IDE agent (Claude Code / Cursor / Windsurf)
on a machine where `cargo` and `flutter` are installed. Each prompt ends by **building,
testing, and stopping for your review** so the tree stays green as you go.

**Global rules for every prompt (the agent should assume these):**
- Read `ObjectiveAnalysis.md` (§5 flaws) and `NEXUS-REMEDIATION-PLAN.md` (Phase 1) first.
- Follow `CLAUDE.md`: branch `feature/P1x-description`, conventional commits, update
  `changes_summary.md` (timestamped) and `PROGRESS.md` when a task closes.
- **Do not** flip the default security mode to `Enforced` until **P1.8**. Until then,
  the new secure path is opt-in behind a flag so `main` keeps working.
- After changes: run the build + tests shown, report results, and **STOP** for review.
  Do not proceed to the next task automatically.
- Never weaken or delete an existing test to make CI pass.

**The design these prompts assume (ratified in P1.1):**
- New reliable/ordered data channel **`nexus-secure`**, created by the host in the
  answer SDP (mirroring how `nexus-video` is created in `session.rs`).
- **Noise XX** (`Noise_XX_25519_ChaChaPoly_BLAKE2s`, already in `security.rs`).
  **Mobile = initiator** (it is the WebRTC offerer and must prove the pairing code);
  **Host = responder.** Uses the existing `create_initiator_handshake` /
  `create_responder_handshake` / `SecureTransport` in `security.rs`.
- After handshake: derive a **SAS** from the Noise handshake hash; mobile sends a
  **pairing proof** `HMAC-SHA256(key = pairing_code, msg = handshake_hash)`; host verifies.
- Once the transport is up, **all input JSON and all video frames are encrypted**
  through `SecureTransport` before hitting the `input` / `nexus-video` channels.
- Host **pins the peer static key** (`get_remote_static()`); mobile **pins the host
  static key** it fetched at pairing → blocks a malicious rendezvous MITM.

---

## P1.1 — Write the E2EE envelope spec (spec only, no crypto impl)

```
Read ObjectiveAnalysis.md (§5, flaws F1 and F2) and NEXUS-REMEDIATION-PLAN.md (Phase 1).
Then confirm in code that apps/host-daemon/src/security.rs already defines NoiseHandshake,
SecurityContext::{create_initiator_handshake, create_responder_handshake},
SecureTransport::{from_handshake, encrypt, decrypt}, and that NONE of them are called from
session.rs or network.rs (they are dead today). Also confirm demo_mode_enabled() defaults true.

Deliverable: write a design spec at shared/proto/e2ee.md (no implementation yet). It must specify:

1. A new reliable+ordered data channel "nexus-secure", created by the HOST in its answer SDP
   (mirror how session.rs creates the "nexus-video" channel), used for: Noise handshake frames,
   a post-handshake auth message, and control.
2. Noise XX roles: mobile = initiator, host = responder. Pattern Noise_XX_25519_ChaChaPoly_BLAKE2s.
   Give the exact 3-message sequence and which side sends each, and where SecureTransport is derived.
3. A 1-byte message-type tag for nexus-secure frames (handshake / auth / control) and the framing
   (length-prefixed binary).
4. SAS derivation: define exactly how both ends turn the Noise handshake hash into a short
   human-comparable string (e.g., 6 decimal digits or a 4-word list). It MUST be identical on both
   ends. Note the exact snow 0.9 API to read the handshake hash (confirm the method name).
5. Pairing proof: mobile computes HMAC-SHA256(key = pairing_code_utf8, msg = handshake_hash) and
   sends it in the auth message; host recomputes with its stored pairing code and rejects on mismatch.
   Explain why binding to the handshake hash prevents replay.
6. Key pinning: host records/pins the peer static (get_remote_static()); mobile pins the host static
   public key it already fetches at pairing (via rendezvous lookup). Define the abort-on-mismatch flow.
7. Application-data wrapping: after the transport is established, ALL input JSON (mobile→host) and ALL
   video frames incl. NXVJ chunks (host→mobile) are encrypted with SecureTransport before being sent
   on the existing "input" / "nexus-video" channels, and decrypted on receipt. Specify the on-wire
   format and how legacy/demo mode coexists behind a flag.
8. A typed SecurityMode { Demo, Enforced } in Config.security, defaulting to Enforced ONLY after P1.8.
9. Sequence diagrams (ASCII) for: successful session, wrong pairing code, and MITM (swapped static key).

Do NOT write Rust or Dart implementation in this task. Update changes_summary.md and PROGRESS.md.
Then STOP and show me shared/proto/e2ee.md for review.
```

---

## P1.2 — Wire the Noise handshake + encrypted transport into the host (Rust)

```
Implement, on the HOST only, the design in shared/proto/e2ee.md. Scope to Rust; the mobile side is P1.3.

Files: apps/host-daemon/src/session.rs, apps/host-daemon/src/security.rs, apps/host-daemon/src/config.rs.

Steps:
1. Add SecurityMode { Demo, Enforced } to Config.security (config.rs). Default stays Demo for now
   (P1.8 flips it). Add a helper Config::security_mode().
2. In session.rs start_session, create a host-owned "nexus-secure" data channel in the answer SDP
   (same pattern as the existing nexus-video channel). On that channel:
   - Build a responder handshake via SecurityContext::create_responder_handshake().
   - Drive the XX handshake frames per the spec; on completion call NoiseHandshake::into_transport()
     to get a SecureTransport, and read the handshake hash for SAS + proof verification.
3. Gate streaming on security: in Enforced mode, DO NOT start the capture/video loop or process input
   until (a) the handshake completed AND (b) the pairing proof verified via
   SecurityContext::verify_pairing_code-style check against HMAC(pairing_code, handshake_hash).
   In Demo mode, keep today's plaintext behavior so main still works.
4. Wrap application data: when a SecureTransport exists, encrypt outgoing video frames
   (in send_jpeg_chunked / the video loop) and decrypt incoming input bytes before process_json().
   Keep a clean abstraction so Demo mode bypasses it.
5. Store the verified peer static key (get_remote_static()) on the ActiveSession for P1.4/P1.7.
6. Add rustdoc explaining the flow.

Constraints: reuse the existing snow-based types in security.rs; do not hand-roll crypto. Keep the
nexus-video timing fix and reconnect logic intact.

Build & verify:
  cd apps/host-daemon && cargo build && cargo test && cargo clippy -- -D warnings && cargo fmt
Add a Rust unit/integration test that runs a full XX handshake between an initiator and this responder
in-process and asserts encrypt→decrypt round-trips and that a wrong pairing proof is rejected.

Update changes_summary.md + PROGRESS.md. Then STOP and show me the diff + test output.
```

---

## P1.3 — Noise initiator + encrypted envelope on mobile (Flutter/Dart)

```
Implement the mobile (initiator) side of shared/proto/e2ee.md so it interoperates with the host from P1.2.

First decide and document the crypto approach in a short note in the PR description:
  Option A (preferred for parity): expose the Rust `snow` handshake/transport to Dart via a small
    `nexus-noise` crate + flutter_rust_bridge, so both ends use identical crypto.
  Option B: a vetted pure-Dart Noise implementation (confirm it supports 25519 + ChaChaPoly + BLAKE2s
    and the XX pattern). If chosen, you MUST add an interop test vector in P1.9.
Pick one, justify briefly, and implement it.

Files: apps/mobile/lib/services/webrtc_service.dart, new apps/mobile/lib/services/noise_service.dart
(+ FFI/bridge glue if Option A).

Steps:
1. When the host's "nexus-secure" channel arrives via onDataChannel, run the XX handshake as INITIATOR.
2. On completion, derive the SAS (identical algorithm to the host) and compute the pairing proof
   HMAC-SHA256(pairing_code, handshake_hash); send the auth message.
3. Pin the host static public key: compare the Noise remote-static to the host public key already
   obtained at pairing (device lookup). Abort with a clear "identity mismatch" error on mismatch.
4. Encrypt all outgoing input JSON (_sendInputEvent path) and decrypt incoming video before
   _handleVideoBinary(); keep Demo-mode fallback behind the same flag the host uses.
5. Surface SAS + "E2EE active" to the UI layer (the actual screen is P1.6).

Build & verify:
  cd apps/mobile && flutter pub get && flutter analyze && flutter test
If Option A, also build the Android/iOS native artifacts and confirm the app compiles for a device.

Manual interop check (document results in the PR): run the host from P1.2 and this build; confirm the
handshake completes, SAS matches on both ends, and encrypted video renders. Update changes_summary.md +
PROGRESS.md. Then STOP and show me the diff + analyze/test output.
```

---

## P1.4 — Bind the session to the paired static key (anti-MITM)

```
Harden the identity binding from P1.2/P1.3 so a malicious/compromised rendezvous cannot MITM by
swapping DTLS/SDP or Noise static keys.

Files: apps/host-daemon/src/{security.rs,session.rs}, servers/rendezvous/main.go,
apps/mobile/lib/services/{device_service.dart,webrtc_service.dart}.

Steps:
1. Ensure the rendezvous lookup response already returns the host static public key (it returns
   PublicKey today) and that the mobile client pins exactly that key against the Noise remote-static
   (from P1.3). Add an explicit abort + user-visible reason on mismatch.
2. On the host, reject a session whose Noise remote-static is empty/None in Enforced mode.
3. Add a negative test: simulate a swapped static key and assert BOTH ends abort the session
   (Rust test on the host path; Dart test/mocked handshake on the mobile path).

Build & verify: cargo build && cargo test (host); flutter analyze && flutter test (mobile).
Update changes_summary.md + PROGRESS.md. Then STOP and show me the diff + test output.
```

---

## P1.5 — Enforce the pairing code on the session data path

```
Make the pairing code actually gate control (fixes F2). Today verify_pairing_code() exists but is never
called on the live path.

Files: apps/host-daemon/src/{session.rs,security.rs}.

Steps:
1. In the host session, after the Noise handshake, require the mobile auth message containing the
   HMAC(pairing_code, handshake_hash) proof. Verify it against the host's current pairing code using a
   constant-time comparison. On failure: log, push a host_error to the client, and CLOSE the session
   BEFORE any capture or input injection starts.
2. Respect the existing pairing expiry (canonical 600s / 10 min) — an expired code must fail here too.
3. In Enforced mode, a session that never presents a valid proof within a short timeout is dropped.
4. Tests: valid proof → session proceeds; wrong code, expired code, and missing proof → rejected with
   no input injected. Assert verify_pairing_code (or its HMAC equivalent) now has a live call site.

Build & verify: cargo build && cargo test && cargo clippy -- -D warnings.
Update changes_summary.md + PROGRESS.md. Then STOP and show me the diff + test output.
```

---

## P1.6 — Short Authentication String (SAS) UX on both ends

```
Show the SAS so users can verify no MITM, and add a first-pairing confirm step.

Files: apps/host-daemon/src/dashboard.rs (+ its HTML), apps/mobile/lib/screens/session_screen.dart,
apps/mobile/lib/services/webrtc_service.dart.

Steps:
1. Host: expose the current session SAS in the dashboard (the local :9080 UI) and in logs.
2. Mobile: display the SAS on the session screen; on FIRST connection to a given host, require a
   one-tap "These match" confirmation before enabling input. On subsequent connections to a known host
   (see P1.7), skip the prompt unless the key changed.
3. Make the SAS legible: e.g., 6 digits or a short word list; identical rendering both ends.

Build & verify: flutter analyze && flutter test; cargo build (dashboard compiles). Manually confirm the
same SAS shows on phone and dashboard for one session. Update changes_summary.md + PROGRESS.md.
Then STOP and show me screenshots/paths + diff.
```

---

## P1.7 — Persistent trust store (TOFU / known devices)

```
Add trust-on-first-use so re-connecting to a known host is one tap, and a changed key re-prompts (like SSH).

Files: apps/host-daemon/src/{security.rs,config.rs}, apps/mobile/lib/providers/recent_devices_provider.dart,
apps/mobile/lib/services/webrtc_service.dart.

Steps:
1. Mobile: after a confirmed SAS, persist { hostDeviceId -> hostStaticPublicKey } in local storage.
   On later connects, auto-verify the pinned key; if it differs, block and show a prominent
   "host identity changed" warning requiring explicit re-confirm.
2. Host (optional but recommended): persist the set of known/paired client static keys so a paired
   client can reconnect without re-entering a code, if the user enabled "remember this device".
3. Tests: known device connects without SAS prompt; changed key forces re-confirm.

Build & verify: cargo build && cargo test; flutter analyze && flutter test.
Update changes_summary.md + PROGRESS.md. Then STOP and show me the diff + test output.
```

---

## P1.8 — Flip default to Enforced; remove the plaintext path from release builds

```
Now that E2EE + pairing enforcement + SAS + pinning all work, make secure the default.

Files: apps/host-daemon/src/{config.rs,security.rs,session.rs,dashboard.rs},
apps/mobile/lib/services/webrtc_service.dart.

Steps:
1. Default Config.security.mode = Enforced. Demo mode is reachable only via an explicit env var for
   local development and is compiled out / hard-disabled in release builds.
2. Remove or guard the plaintext data path so a release host cannot stream unencrypted.
3. Dashboard: replace the "demo mode" indicator with a green "E2EE active" + SAS + transport (P2P/relay).
4. Mobile: refuse to send input / render frames if the secure transport is not established in Enforced mode.

Build & verify: cargo build --release && cargo test; flutter build (debug) && flutter test. Manually
confirm a FRESH install (no env vars) connects fully encrypted and authenticated. Update changes_summary.md
+ PROGRESS.md. Then STOP and show me the diff + verification notes.
```

---

## P1.9 — Security regression suite (make the scary paths the tested paths)

```
Lock the guarantees in so they can't regress (fixes F12 for the security path).

Files: apps/host-daemon/tests/e2ee_session.rs (new), apps/mobile/integration_test/e2ee_test.dart (new),
.github/workflows/ci.yml, plus a cross-language interop vector if P1.3 chose the pure-Dart option.

Add tests asserting:
1. Captured data-channel bytes for input and video are CIPHERTEXT (not parseable as the old plaintext
   JSON / raw NXVJ) once a session is established in Enforced mode.
2. A tampered/swapped host static key aborts the session on both ends.
3. A wrong or expired pairing code is rejected with zero input injected.
4. SAS derivation is deterministic and identical across host and mobile for the same handshake
   (use a shared test vector if crypto is not shared via FFI).
5. Enforced mode cannot be downgraded to plaintext at runtime.

Wire these into CI so the build goes RED if any guarantee fails. Build & verify:
  cd apps/host-daemon && cargo test
  cd apps/mobile && flutter test && flutter test integration_test
Update changes_summary.md + PROGRESS.md. Then STOP and show me the CI config + test output.

Exit gate for Phase 1 (state it in the PR): fresh install is encrypted + pairing-authenticated + SAS-
verified + key-pinned by default, and CI fails on any downgrade. When green, Phase 1 is complete.
```

---

*After P1.9 is green, move to Phase 2 client-side (P2.3 — consume the `turn_*` fields the relay now
returns) and P2.8 (signaling authorization), then Phase 3 media. See NEXUS-REMEDIATION-PLAN.md.*
