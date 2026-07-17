# Nexus E2EE Envelope

Status: P1.1 ratified design. Implementation lands in P1.2-P1.9.

## Current Code Confirmation

- `apps/host-daemon/src/security.rs` defines `NoiseHandshake`,
  `SecurityContext::{create_initiator_handshake, create_responder_handshake}`,
  and `SecureTransport::{from_handshake, encrypt, decrypt}`.
- Repo search confirms those Noise/SecureTransport entry points currently have
  no live call sites outside security tests.
- `demo_mode_enabled()` defaults to demo/plain application payload mode when
  no explicit env/config value is present. P1.8 flips release default after both
  host and mobile secure paths are complete.
- `snow` 0.9.6 exposes the handshake hash as
  `HandshakeState::get_handshake_hash() -> &[u8]`.

## Channel

Host creates a reliable, ordered WebRTC data channel named `nexus-secure` in
its answer SDP, mirroring the existing host-created `nexus-video` channel.

`nexus-secure` carries only:

- Noise handshake frames.
- Post-handshake auth frames.
- Future secure control frames.

Input still uses `input`; video/fallback frames still use `nexus-video`. After
secure transport exists, payload bytes on those channels are ciphertext.

## Noise Roles

Pattern: `Noise_XX_25519_ChaChaPoly_BLAKE2s`.

- Mobile is initiator. It creates WebRTC offer and proves pairing code.
- Host is responder. It creates WebRTC answer and owns `nexus-secure`.

Handshake sequence:

```text
mobile -> host: e
host   -> mobile: e, ee, s, es
mobile -> host: s, se
```

Implementation sequence:

1. Host receives `nexus-secure` open, creates
   `SecurityContext::create_responder_handshake()`.
2. Mobile receives `nexus-secure`, creates
   `SecurityContext::create_initiator_handshake()` equivalent in Dart/FFI.
3. Mobile sends handshake message 1.
4. Host reads message 1, sends message 2.
5. Mobile reads message 2, sends message 3.
6. Both sides confirm `HandshakeState::is_handshake_finished()`.
7. Both sides copy `get_handshake_hash()` for SAS, pairing proof, and audit.
8. Both sides call `NoiseHandshake::into_transport()` /
   `SecureTransport::from_handshake()` and only then allow application data.

## `nexus-secure` Framing

Every `nexus-secure` frame is binary:

```text
u8  type
u32 length_be
u8[length] payload
```

Types:

- `0x01` handshake: raw Noise handshake message.
- `0x02` auth: post-handshake pairing proof message.
- `0x03` control: reserved for secure session control.
- `0x7f` error: terminal auth/identity failure reason.

Receivers must reject frames where declared length differs from received bytes,
where type is unknown, or where auth/control arrives before transport exists.

## SAS Derivation

Source bytes: exact Noise handshake hash from
`HandshakeState::get_handshake_hash()`.

Algorithm:

1. Interpret first 8 bytes as big-endian `u64`.
2. Compute `value = number % 1_000_000`.
3. Render as six zero-padded decimal digits: `"{value:06}"`.
4. Display as two groups: `123 456`.

Both ends must derive SAS from identical handshake hash bytes before
`into_transport()`.

## Pairing Proof

After the Noise transport is established, mobile sends auth frame `0x02` whose
payload is:

```text
u8[32] hmac_sha256(pairing_code_utf8, handshake_hash)
```

Host recomputes using its current, unexpired pairing code and compares in
constant time. Failure closes the secure channel, emits a host error, and
prevents capture/input startup.

Binding proof to the handshake hash prevents replay because each Noise XX run
includes fresh ephemeral keys; a proof from one session does not validate for a
different handshake transcript.

## Key Pinning

Host:

- Reads mobile static key via `HandshakeState::get_remote_static()`.
- In enforced mode, aborts if missing.
- Records peer static key on active session for P1.7 trust store.

Mobile:

- Receives host static public key from rendezvous lookup (`public_key`).
- Compares it to Noise remote static after message 2.
- Aborts with identity mismatch if keys differ.
- Persists accepted host key in P1.7.

## Application Data Wrapping

After secure transport exists:

- Mobile encrypts every input JSON payload before sending on `input`.
- Host decrypts every `input` payload before JSON parsing or injection.
- Host encrypts every video/fallback frame payload before sending on
  `nexus-video`.
- Mobile decrypts every `nexus-video` payload before frame decode/render.

Ciphertext wire format on existing app channels:

```text
u8  version = 1
u8  content_type
u32 ciphertext_len_be
u8[ciphertext_len] ciphertext
```

Content types:

- `0x10` input JSON.
- `0x20` video frame or NXVJ chunk.
- `0x21` video diagnostic/control payload.

Demo mode:

- `SecurityMode::Demo` allows legacy plaintext app-channel payloads while P1 is
  under construction.
- `SecurityMode::Enforced` rejects plaintext and withholds capture/input until
  Noise + auth + pinning succeed.

`Config.security.mode` is typed as `SecurityMode { Demo, Enforced }`. Phase 0
defaults to `Demo`; P1.8 changes fresh release installs to `Enforced`.

## Successful Session

```text
mobile                 rendezvous              host
  | lookup(code) ---------->|                     |
  |<-- host id + static key |                     |
  | WebRTC offer -------------------------------->|
  |<------------------------------- WebRTC answer |
  |<================ nexus-secure opened ========>|
  | -- Noise msg 1 -----------------------------> |
  | <----------------------------- Noise msg 2 -- |
  | -- Noise msg 3 -----------------------------> |
  | derive hash/SAS + transport                   |
  | -- auth HMAC(pairing_code, hash) ----------> |
  |                      verify code + pin key    |
  |<================ encrypted app data =========>|
```

## Wrong Pairing Code

```text
mobile                              host
  | -- Noise XX completes ---------> |
  | -- auth HMAC(wrong, hash) -----> |
  |                                  | constant-time compare fails
  | <------------- error 0x7f ------ |
  |             secure channel closed|
  |                                  | no capture, no input injection
```

## MITM Static-Key Swap

```text
mobile             malicious rendezvous              host
  | lookup(code) ---------->|                          |
  |<-- attacker static key -|                          |
  | WebRTC/Noise via attacker                          |
  | sees Noise remote static != lookup-pinned key      |
  | abort identity mismatch                            |
  | no pairing proof, no app data                      |
```
