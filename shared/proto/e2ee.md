# Nexus E2EE Envelope Protocol

Status: Phase 1.1 design spec.
Applies to: host daemon, mobile client, rendezvous lookup contract.
Protocol version: `nexus-e2ee/1`.

This document defines the end-to-end encrypted application envelope for Nexus Remote.
It closes the design gap from `ObjectiveAnalysis.md` flaws F1 and F2: Noise primitives
exist, but live session input and video are not authenticated to the paired peer.

## Current Code Check

Verified before writing this spec:

- `apps/host-daemon/src/security.rs` defines `NoiseHandshake`,
  `SecurityContext::{create_initiator_handshake, create_responder_handshake}`,
  `SecureTransport::{from_handshake, encrypt, decrypt}`, and
  `SecurityContext::verify_pairing_code`.
- Those APIs have no live call site in `session.rs` or `network.rs`; only tests and
  the definitions reference them.
- `session.rs` receives plaintext JSON on the `input` data channel.
- `security.rs::demo_mode_enabled()` returns `true` when `NEXUS_DEMO_MODE` is unset.
- The active media path uses a WebRTC RTP video track with stream ID `nexus-video`;
  a JPEG fallback frame path also exists. The original remediation prompt assumes a
  `nexus-video` data channel, so the application-data rules below explicitly state
  how Enforced mode handles both current and legacy media paths.
- The repository uses `snow = "0.9"`; the local resolved API is snow 0.9.6, where
  `HandshakeState::get_handshake_hash() -> &[u8]` returns the handshake hash.

## Goals

1. Create a reliable, ordered `nexus-secure` data channel owned by the host in the
   answer SDP.
2. Run Noise XX over `nexus-secure`.
3. Bind the session to the paired static key.
4. Prove knowledge of the current pairing code on the session data path.
5. Derive a short authentication string (SAS) from the Noise handshake hash.
6. Encrypt all application payloads in Enforced mode before capture or input begins.
7. Keep Demo mode available only until P1.8, then remove it from release builds.

## Channels

### `nexus-secure`

- Type: WebRTC data channel.
- Reliability: reliable and ordered.
- Created by: host, before `create_answer()`, so the channel is negotiated in the
  answer SDP.
- Purpose: Noise handshake frames, post-handshake auth frame, secure control frames.

### `input`

- Type: existing WebRTC data channel.
- Direction: mobile to host for input JSON; host to mobile for replies/events.
- Demo mode: plaintext behavior may remain until P1.8.
- Enforced mode: payload bytes MUST be encrypted with `SecureTransport` before send
  and decrypted before JSON parsing or event dispatch.

### Video

Current code uses a WebRTC RTP video track whose stream ID is `nexus-video`; older and
fallback paths may use application-defined JPEG/NXVJ-style frame payloads. P1 security
rules are:

- Enforced mode MUST NOT send video bytes that are only protected by WebRTC DTLS.
- Any application-defined video bytes, including fallback JPEG frames and any legacy
  NXVJ chunks, MUST be encrypted with `SecureTransport`.
- Until encrypted RTP encoded-frame transforms or SFrame are implemented on both
  host and mobile, Enforced mode MUST route video frames through an encrypted
  application channel or disable video. Sending unwrapped RTP video in Enforced mode
  violates this spec.
- Demo mode may keep the current RTP track and fallback frame behavior until P1.8.

This compatibility rule preserves the plan's security promise without hiding the code
reality that `nexus-video` is currently an RTP media track, not a data channel.

## Noise Handshake

Pattern:

```text
Noise_XX_25519_ChaChaPoly_BLAKE2s
```

Roles:

- Mobile: initiator. It creates the WebRTC offer and proves the pairing code.
- Host: responder. It creates `nexus-secure` and the WebRTC answer.

Message sequence on `nexus-secure`:

```text
1. mobile -> host: e
2. host   -> mobile: e, ee, s, es
3. mobile -> host: s, se
```

Host flow:

1. `SecurityContext::create_responder_handshake()`.
2. Read frame 1 with `NoiseHandshake::process_message()`.
3. Send frame 2.
4. Read frame 3.
5. Read handshake hash with `HandshakeState::get_handshake_hash()`.
6. Read remote static with `get_remote_static()`.
7. Call `NoiseHandshake::into_transport()`.

Mobile flow:

1. Create Noise XX initiator using the same pattern and mobile static key.
2. Send frame 1.
3. Read frame 2.
4. Send frame 3.
5. Read handshake hash and host remote static.
6. Convert to transport mode.

`SecureTransport` MUST NOT be used before the handshake is finished on both ends.

## `nexus-secure` Frame Format

All frames sent on `nexus-secure` use binary framing:

```text
0                   1                   2                   3
0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+---------------+-----------------------------------------------+
| type (1 byte)  | payload_len (u32 big endian)                 |
+---------------+-----------------------------------------------+
| payload bytes...                                               |
+---------------------------------------------------------------+
```

Frame types:

| Type | Name | Encryption | Payload |
|---:|---|---|---|
| `0x01` | `HANDSHAKE` | No | Raw Noise handshake message |
| `0x02` | `AUTH` | Yes | `AuthPayload` JSON encrypted via `SecureTransport` |
| `0x03` | `CONTROL` | Yes | Control JSON encrypted via `SecureTransport` |
| `0x04` | `ERROR` | No before auth, yes after auth | Error JSON |

`payload_len` is capped at 64 KiB for handshake/control frames. Application video
frames use their channel-specific size caps after P1.2/P1.3 implement the sender.

## Auth Payload

After transport mode is established, mobile sends exactly one `AUTH` frame before
input or video is enabled:

```json
{
  "version": 1,
  "device_id": "mobile-device-id",
  "pairing_proof": "base64(hmac_sha256(pairing_code_utf8, handshake_hash))",
  "mobile_static_public_key": "base64(32 bytes)"
}
```

Host verifies:

1. Pairing code exists and is not expired.
2. Recomputed `HMAC-SHA256(pairing_code_utf8, handshake_hash)` matches
   `pairing_proof`.
3. Comparison is constant-time.
4. `mobile_static_public_key` equals Noise `get_remote_static()`.

Replay resistance:

- `handshake_hash` commits to fresh ephemeral keys, static keys, and all three Noise
  handshake messages.
- A proof from an older session is bound to a different `handshake_hash`; replaying it
  fails against the new hash.
- Expired pairing codes are rejected even if the HMAC shape is valid.

Failure behavior:

- Wrong proof: host sends `ERROR`, closes session, does not start capture, does not
  process input.
- Missing proof: host closes after auth timeout.
- Expired code: same as wrong proof.

## SAS Derivation

Both ends derive the same SAS from the Noise handshake hash:

```text
sas_key = BLAKE2s-256("Nexus Remote SAS v1" || handshake_hash)
sas_num = first 4 bytes of sas_key as big-endian u32
sas = decimal(sas_num % 1_000_000), zero-padded to 6 digits
```

Rendering:

```text
123 456
```

The space is display-only. Storage and comparison use the six digits.

Reasoning:

- `handshake_hash` is byte-identical on both ends after the same Noise transcript.
- A MITM that swaps static keys causes a different transcript and different SAS.
- Six digits are short enough for humans and sufficient as a manual MITM check.

## Key Pinning

### Mobile pins host

Rendezvous lookup returns the host static public key as `public_key`. Mobile MUST store
that value with the device record used for connection.

After Noise completes:

1. Mobile reads host static with Noise `get_remote_static()`.
2. Mobile compares it to the rendezvous lookup `public_key`.
3. Mismatch aborts before auth, input, or video.
4. Error shown: `Host identity mismatch`.

P1.7 persists this binding for TOFU reconnects.

### Host pins mobile

Host reads mobile static with `get_remote_static()` after Noise completes.

P1.2 stores it on the active session. P1.7 may persist it as a known device. In
Enforced mode, `None` or empty remote static is fatal.

## Application Data Wrapping

Application data uses `SecureTransport::{encrypt, decrypt}` after auth succeeds.

Encrypted application frame:

```text
0                   1                   2                   3
0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+---------------+---------------+-------------------------------+
| version (0x01) | kind (1 byte) | ciphertext_len (u32 be)       |
+---------------+---------------+-------------------------------+
| ciphertext bytes...                                             |
+---------------------------------------------------------------+
```

Application kinds:

| Kind | Name | Plaintext before encryption |
|---:|---|---|
| `0x01` | `INPUT_JSON` | UTF-8 JSON from mobile input path |
| `0x02` | `HOST_EVENT_JSON` | UTF-8 JSON from host input/event replies |
| `0x03` | `VIDEO_FRAME` | Complete encoded frame or frame chunk |
| `0x04` | `VIDEO_CONTROL` | Frame metadata/control JSON |

Rules:

- Decrypt before JSON parsing.
- Encrypt after JSON serialization or video frame encoding.
- Reject plaintext in Enforced mode.
- Reject unknown versions and kinds.
- Close session on repeated decrypt failures.
- Do not log plaintext input or decrypted frame bytes.

## Security Mode

P1.2 adds:

```rust
pub enum SecurityMode {
    Demo,
    Enforced,
}
```

`Config.security.mode` controls session behavior.

Until P1.8:

- Default is `Demo`.
- Enforced mode is opt-in for development and tests.
- Dashboard shows Demo vs Enforced truthfully.

At P1.8:

- Default changes to `Enforced`.
- Demo requires explicit local development opt-in.
- Release builds cannot stream plaintext input or video.

## Session Gates

In Enforced mode, host starts capture and accepts input only after:

1. WebRTC connection is established.
2. `nexus-secure` opens.
3. Noise XX completes.
4. Pairing proof verifies.
5. Remote static key is present and pinned/recorded.
6. SAS is derived and available to dashboard/mobile.

Any failure before step 6 aborts the session.

## Sequence Diagrams

### Successful Session

```text
Mobile                                Host
  |                                    |
  | SDP offer                          |
  |----------------------------------->|
  |                                    | create nexus-secure data channel
  |                                    | create answer
  | SDP answer                         |
  |<-----------------------------------|
  |                                    |
  | nexus-secure HANDSHAKE msg1 (e)    |
  |----------------------------------->|
  | nexus-secure HANDSHAKE msg2        |
  |<-----------------------------------| (e, ee, s, es)
  | nexus-secure HANDSHAKE msg3        |
  |----------------------------------->| (s, se)
  |                                    |
  | derive transport, SAS, remote key  | derive transport, SAS, remote key
  | verify host static key             |
  |                                    |
  | AUTH: HMAC(pairing_code, hash)     |
  |----------------------------------->|
  |                                    | verify code, expiry, peer static
  | CONTROL: e2ee_ready                |
  |<-----------------------------------|
  |                                    |
  | encrypted INPUT_JSON               |
  |----------------------------------->|
  | encrypted VIDEO_FRAME / media path |
  |<-----------------------------------|
```

### Wrong Pairing Code

```text
Mobile                                Host
  |                                    |
  | Noise XX completes                 |
  |<---------------------------------->|
  | AUTH with wrong HMAC               |
  |----------------------------------->|
  |                                    | constant-time compare fails
  | ERROR: pairing_proof_invalid       |
  |<-----------------------------------|
  | close                              | close before capture/input
```

### MITM / Swapped Static Key

```text
Mobile             Malicious Rendezvous/Peer             Host
  |                           |                            |
  | lookup code               |                            |
  |-------------------------->|                            |
  | receives attacker key     |                            |
  |<--------------------------|                            |
  | Noise XX with attacker    |                            |
  |<------------------------->|                            |
  | remote static != pinned host key                       |
  | abort: identity mismatch |                            |
  | no AUTH, no input, no video                            |
```

If the attacker forwards Noise messages but swaps SDP/DTLS fingerprints only, the
Noise static key pin still binds the application session to the paired host identity.
If the attacker swaps the Noise static key, mobile detects the mismatch.

## Implementation Notes for Later Tasks

- P1.2 adds host-side channel creation, responder flow, auth verification, and
  Enforced-mode gates.
- P1.3 adds mobile initiator flow and encryption/decryption wrappers.
- P1.4 hardens static-key mismatch errors and negative tests.
- P1.5 makes pairing proof a live session gate.
- P1.6 exposes SAS in dashboard/mobile.
- P1.7 persists known device trust.
- P1.8 flips Enforced default and removes plaintext release paths.
- P1.9 wires downgrade/tamper regression tests into CI.

No Rust or Dart implementation is part of P1.1.
