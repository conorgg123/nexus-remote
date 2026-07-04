# Nexus Remote — Remediation & "Best-in-Category" Execution Plan

**Companion to:** `ObjectiveAnalysis.md` (read that first — this plan mitigates every item in its **§5 The Flaws: Critical Areas for Improvement**).
**Audience:** Software engineers (implementation-ready tasks with files, steps, acceptance criteria) **and** product managers (goals, sequencing, risk, effort, metrics).
**Owners:** **Dev A** = Rust host daemon + Go servers + infra. **Dev B** = Flutter mobile + UX. **Both** = shared/integration.
**Team velocity assumed:** 2 full-time devs. Estimates are in **engineer-days (ed)**; a "week" ≈ 5 ed per dev.
**Status legend:** ☐ not started · ◐ in progress · ☑ done.

---

## 0. How to read this plan

Every phase has: a **PM summary** (why now, what "done" means, business risk), an **exit gate** (measurable), and a **task table**. Every task has a stable ID (`P<phase>.<n>`), owner, the **files it touches**, concrete **implementation steps**, **acceptance criteria** (AC), **dependencies**, and an **estimate**. The **traceability matrix in §12** proves each flaw F1–F12 is covered.

**Non-negotiable ordering rule:** *Make the promises true (Phase 1–2), then make it perform (Phase 3), then broaden and harden (Phase 4–6), then differentiate (Phase 7–8), then polish and launch (Phase 9–10).* Do not reorder Phase 1/2 behind features — the product is unshippable and unsafe until they land.

---

## 1. Overall review notes (carried from the analysis)

- **Foundation is strong; the promises are not yet true.** Noise E2EE and pairing verification exist as code but are **never invoked** on the live path (`security.rs` symbols have zero external call sites; `demo_mode_enabled()` defaults `true`). The relay returns `ws://localhost` and ICE never uses it. These three (F1, F2, F3) are existential and come first.
- **The media path is a demo, not a product** (JPEG + CPU nearest-neighbor scaling; `RegionDiffer` unused; `hardware_encoding`/`max_bitrate_kbps` cosmetic).
- **Servers are dev-grade** (no auth/TLS/rate-limit, in-memory, `TokenSecret` unused).
- **Windows-only host** caps the developer TAM.
- **Docs overclaim** current security — fix the code, then the words.
- **Differentiation is the endgame:** a self-hostable relay mesh (**Fabric**) + a natural-language agent (**Copilot**) turn a me-too into a category. Build Fabric while fixing connectivity; layer Copilot as the flagship.

---

## 2. Phase 0 — Guardrails, branching, and a test harness that can catch the scary bugs

**PM summary:** Before touching security, put the scaffolding in place so fixes are verifiable and reversible. Small phase, high leverage. **Business risk if skipped:** you fix E2EE and have no automated way to prove it stays fixed.
**Exit gate:** CI runs a headless host↔client loopback that asserts session state, and a feature-flag system exists to gate demo mode.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P0.1** | Establish remediation branch model + `CHANGELOG` discipline | Both | `CONTRIBUTING.md`, `changes_summary.md`, `PROGRESS.md` | Create `epic/trust`, `epic/connectivity`, `epic/media` long-lived branches; enforce conventional commits per `CLAUDE.md`; require PR + green CI to merge. | Branch protection on; every PR updates `changes_summary.md`. | 0.5 |
| **P0.2** | Headless loopback E2E harness | Dev A | new `apps/host-daemon/tests/loopback_session.rs`, `scripts/e2e-local.ps1` | Spin rendezvous+relay in-process (or docker), run host in a non-Windows generic-capture mode, drive a synthetic offerer, assert `answer` + data-channel open + first frame. | `cargo test loopback_session` green in CI on Linux runner. | 3 |
| **P0.3** | Flutter integration test scaffold | Dev B | `apps/mobile/integration_test/session_test.dart` | Use `integration_test` + a mock signaling server to assert state transitions `connecting→signaling→connected`, and video-frame render path. | Runs in CI headless; asserts frame widget paints. | 2 |
| **P0.4** | Feature-flag + config surface for security modes | Dev A | `config.rs`, `dashboard.rs`, `security.rs` | Replace ad-hoc `NEXUS_DEMO_MODE` with a typed `SecurityMode { Demo, Enforced }` in `Config.security`; default **Enforced** after Phase 1; expose in dashboard read-only until then. | Dashboard shows current mode; default flips in one place. | 1 |
| **P0.5** | Threat model doc (living) | Both | new `docs/THREAT-MODEL.md` | Document assets, adversaries (malicious rendezvous, LAN attacker, stolen device_id, evil relay), and the trust boundaries each Phase-1 task closes. | Reviewed; linked from README. | 1 |

**Phase 0 total ≈ 7.5 ed.**

---

## 3. Phase 1 — TRUST: real, authenticated, default-on E2EE (fixes F1, F2, F9-security)

**PM summary:** This is the phase that makes "secure" true. It converts the existing Noise primitives into an authenticated end-to-end layer bound to the paired device, enforces the pairing code on the data path, and gives users a way to *verify* there's no man-in-the-middle. **Nothing ships to the public before this gate.** **Business risk if skipped:** the product's entire reason to exist is false and one writeup kills it.
**Exit gate (all must hold):**
1. With `SecurityMode::Enforced` (the new default), **every** input/video byte is Noise-encrypted end to end and decryptable only by the paired peer.
2. A session **cannot start** unless the client proves knowledge of the current pairing code (or a previously paired long-term credential).
3. Host and phone display a matching **SAS** (short authentication string); mismatch aborts the session.
4. An automated test asserts 1–3; a tampered SDP fingerprint is detected and rejected.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P1.1** | Define the E2EE envelope over the data channels | Dev A | `security.rs`, `session.rs`, new `shared/proto/e2ee.md` | Specify a framing: after DTLS, run Noise XX to establish a `SecureTransport`; wrap **all** `input` and `nexus-video` payloads as `encrypt(plaintext)`; define handshake messages carried on a dedicated `nexus-secure` control channel. | Written spec + message diagrams; reviewed. | 2 |
| **P1.2** | Wire Noise handshake into the host session | Dev A | `session.rs`, `security.rs` | On new session, create responder handshake (`create_responder_handshake`), exchange handshake msgs over `nexus-secure`, call `into_transport()`, and route input/video through `SecureTransport::{encrypt,decrypt}`. Remove the plaintext path when `Enforced`. | Host refuses to stream until handshake completes; `into_transport` reached in live path (call site exists). | 5 |
| **P1.3** | Implement Noise initiator + envelope on mobile | Dev B | `webrtc_service.dart`, new `lib/services/noise_service.dart` | Add a Dart Noise XX (via FFI to a small Rust `nexus-noise` cdylib **or** a vetted Dart package); perform handshake on `nexus-secure`; encrypt outbound input, decrypt inbound frames before JPEG/þ decode. | Phone completes handshake; frames only render after transport established. | 6 |
| **P1.4** | Bind session to the paired static key (anti-MITM) | Dev A | `security.rs`, `session.rs`, `rendezvous/main.go` | The pairing exchange (code lookup) must deliver the **host static public key** to the client; client pins it and aborts if the Noise `get_remote_static()` ≠ pinned key. | Swapped host key ⇒ client aborts with "identity mismatch". | 3 |
| **P1.5** | Enforce pairing code at session start | Dev A | `session.rs`, `security.rs`, `rendezvous/main.go` | Client includes a proof-of-code (e.g., HMAC over handshake hash keyed by the pairing code) in the first secure message; host calls `verify_pairing_code()` and drops the session on failure. | Wrong/expired code ⇒ session rejected pre-capture; `verify_pairing_code` now has a live call site. | 3 |
| **P1.6** | Short Authentication String (SAS) UX | Both | `session.rs`, `dashboard.rs`, `webrtc_service.dart`, `session_screen.dart` | Derive a 4–6 "word"/digit SAS from the Noise handshake hash; show on host dashboard + phone; require a tap-to-confirm on first pairing; store trust for re-pairs. | Matching SAS shown both ends; mismatch path tested. | 3 |
| **P1.7** | Persistent trust store (known devices) | Both | `security.rs`, `config.rs`, mobile `recent_devices_provider.dart` | After first SAS confirm, persist peer static key ↔ device; subsequent connects skip SAS unless key changes (TOFU, like SSH). | Re-connect to known host is 1-tap; changed key re-prompts. | 2 |
| **P1.8** | Flip default to `Enforced`; kill demo path in release | Dev A | `security.rs`, `config.rs`, `dashboard.rs` | Default `SecurityMode::Enforced`; `Demo` only via explicit env for local dev; dashboard shows a green "E2EE active" with SAS. | Fresh install is encrypted+authenticated with zero config. | 1 |
| **P1.9** | Security regression tests | Both | `apps/host-daemon/tests/e2ee_session.rs`, mobile integ test | Assert: (a) captured data-channel bytes are ciphertext; (b) tampered fingerprint aborts; (c) wrong code rejected; (d) SAS derivation deterministic across ends. | All four tests green in CI; gate blocks merge on failure. | 3 |
| **P1.10** | Rewrite user-facing security docs to match reality | Both | `README.md`, `docs/USER-GUIDE.md`, `docs/SECURITY-REVIEW.md` | Replace absolute claims with verifiable specifics (Noise XX, SAS, TOFU, self-host); fix pairing-expiry inconsistency (canonical **600s / 10 min**). | Docs match code; no unqualified "complete privacy". | 1.5 |

**Phase 1 total ≈ 32.5 ed (~3–4 weeks for 2 devs).** *This is the most important phase in the plan.*

---

## 4. Phase 2 — CONNECTIVITY: real TURN, working relay, hardened servers (fixes F3, F5)

**PM summary:** Makes "from anywhere" true. Add a real TURN so symmetric/carrier-grade NAT works, make the relay's token actually authorize ICE, and harden both servers for the public internet. **Business risk if skipped:** the flagship phone-on-cellular demo fails for most users.
**Exit gate:** A host behind symmetric NAT and a phone on cellular establish a session via relay; servers require auth+TLS and survive restart.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P2.1** | Stand up a real TURN service | Dev A | `docker/`, `servers/relay/`, `docker-compose.prod.yml` | Deploy **coturn** *or* embed **Pion TURN** in the relay; expose `turn:`/`turns:` on 3478/5349; document firewall/ports. | `turnutils_uclient` succeeds against the deployment. | 3 |
| **P2.2** | Issue time-limited HMAC TURN credentials (use `TokenSecret`) | Dev A | `relay/main.go` | Implement RFC-5766 long-term cred: `username = expiry:deviceId`, `password = base64(HMAC-SHA1(TokenSecret, username))`; return real `turn:` URL + creds from `/relay/token`. | Creds validate on TURN; `TokenSecret` now required (warn→fatal in prod). | 3 |
| **P2.3** | Make the client actually use relay ICE | Dev B | `webrtc_service.dart` | Accept `turn:`/`turns:` + username/credential from token response and add to `iceServers` (current code only adds if URL starts with `turn:` — now it will); force-relay test mode for QA. | Forcing relay-only ICE still connects. | 2 |
| **P2.4** | Real NAT-type detection + relay decision | Dev A | `network.rs` | Replace the simplified `detect_nat_type` with a proper multi-probe test; on `Symmetric`, go straight to relay. | Symmetric NAT detected ⇒ relay path chosen automatically. | 3 |
| **P2.5** | Rendezvous hardening: auth, TLS, rate-limit, origins | Dev A | `rendezvous/main.go`, `docker/` | Add TLS (or document TLS-terminating proxy), per-IP rate limits on register/lookup/signaling, real `CheckOrigin` allowlist, request size caps, structured logging. | Load test: brute-force lookup throttled; wss:// works. | 4 |
| **P2.6** | Pairing-code brute-force protection | Dev A | `rendezvous/main.go` | Per-IP and per-code attempt limits + exponential lockout; optional 8-char codes for internet-exposed hosts. | >N failed lookups/min ⇒ 429; audited. | 2 |
| **P2.7** | Persistence for servers | Dev A | `rendezvous/main.go`, `relay/main.go`, `docker/` | Back device/session/token maps with Redis (ephemeral) or Postgres; survive restart; TTL via store. | Restart mid-session doesn't drop registration/tokens. | 4 |
| **P2.8** | Signaling authorization | Dev A | `rendezvous/main.go`, `session.rs`, `webrtc_service.dart` | Require a signed signaling token (issued at pairing) to open the signaling socket for a device_id, so a bare UUID is insufficient. | Unauthorized device_id socket rejected. | 3 |
| **P2.9** | Connectivity integration tests | Both | `scripts/`, CI | Dockerized symmetric-NAT simulation (netns/iptables) asserting relay-path success; assert P2P on open NAT. | CI job "connectivity" green. | 3 |

**Phase 2 total ≈ 27 ed (~3 weeks).**

---

## 5. Phase 3 — MEDIA: real codec, hardware encode, damage-aware, honest stats (fixes F4, F8)

**PM summary:** Makes it *feel* local. Replace JPEG-over-datachannel with a real WebRTC video track using VP8/VP9/H.264 and hardware encoders, wire the bitrate controls that are currently cosmetic, use the existing damage-diff, and fix the reconnect thrash. **Business risk if skipped:** high CPU/bandwidth/battery cap adoption and word-of-mouth.
**Exit gate:** ≤50ms added latency LAN / ≤120ms WAN at 1080p30, host CPU <15% on a mid-range machine, correct live latency/FPS/bitrate stats, and ICE-restart recovery instead of session cycling.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P3.1** | Introduce a real WebRTC video track | Dev A | `session.rs`, `Cargo.toml` | Add an RTP video track via `webrtc` crate; feed encoded frames instead of JPEG chunks; keep the input data channel. | Phone renders via `onTrack` (already stubbed in `webrtc_service.dart`). | 5 |
| **P3.2** | Hardware-accelerated encoder pipeline | Dev A | new `capture`/`encode` module | Integrate NVENC/AMF/QSV with Media Foundation/`openh264`/`libvpx` fallback; select at runtime; expose codec in dashboard. | Encodes 1080p60 < 8ms/frame on HW; SW fallback works. | 8 |
| **P3.3** | Wire adaptive bitrate + `max_bitrate_kbps` | Dev A | `session_control.rs`, `config.rs`, `dashboard.rs` | Connect dashboard bitrate/FPS + mobile `bandwidth_mbps` to encoder target bitrate/QP; react to RTCP loss/RTT (REMB/TWCC). | Bitrate visibly adapts to throttled network; setting has effect. | 4 |
| **P3.4** | Damage-aware encoding using existing `RegionDiffer` | Dev A | `capture.rs`, encode module | Use `RegionDiffer.find_changes()` to skip/downscale static regions; long-key-frame intervals when idle. | Static desktop ≈ near-zero bandwidth; motion crisp. | 3 |
| **P3.5** | Remove/retire the JPEG demo path behind a flag | Dev A | `session.rs` | Keep JPEG path only as a `LowCompat` fallback for platforms lacking HW; default to track. | Track path default; fallback tested. | 2 |
| **P3.6** | Honest client stats | Dev B | `webrtc_service.dart`, `quality_indicator.dart` | Read RTP inbound stats (jitter, loss, decode time, FPS, bitrate); stop reporting "0ms" when idle; show transport (P2P/relay). | Stats reflect reality under load; no misleading zeros. | 2 |
| **P3.7** | Reconnect: prefer ICE restart over full re-offer (fix F8) | Both | `session.rs`, `webrtc_service.dart` | On transient `Disconnected`, attempt `restartIce()` and renegotiate in place; only tear down on `Failed`; keep capturer warm. | Flaky-network session recovers without cycling; incident symptom gone. | 4 |
| **P3.8** | Media perf tests + baselines | Dev A | `tests/benchmarks.rs`, `docs/WINDOWS-COMPAT.md` | Fill the empty perf baselines (startup, mem, CPU idle/stream, frame latency) with measured numbers per codec. | Baseline table populated; regressions flagged in CI. | 2 |

**Phase 3 total ≈ 30 ed (~3 weeks).**

---

## 6. Phase 4 — Cross-platform host: macOS + Linux (fixes F6)

**PM summary:** Unlocks the developer core (many devs are on macOS/Linux). **Business risk if skipped:** the strongest advocacy cohort can't run the host.
**Exit gate:** Feature-parity host on macOS and Linux for capture + input + tray + pairing, passing the Phase 1–3 gates.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P4.1** | macOS capture (ScreenCaptureKit) | Dev A | new `capture_macos.rs` | Implement `ScreenCapturer` backend via ScreenCaptureKit; handle Screen Recording permission prompt + multi-display. | 1080p60 capture on macOS; permission UX documented. | 6 |
| **P4.2** | macOS input (CGEvent) + permissions | Dev A | new `input_macos.rs` | Mouse/keyboard/scroll via CGEvent; Accessibility permission flow; clipboard via NSPasteboard. | Input parity; permission gating clear. | 5 |
| **P4.3** | Linux capture (PipeWire/portal, X11 fallback) | Dev A | new `capture_linux.rs` | PipeWire screencast via xdg-desktop-portal (Wayland) + X11 (XSHM) fallback. | Capture on GNOME/KDE Wayland + X11. | 7 |
| **P4.4** | Linux input (uinput/XTest) | Dev A | new `input_linux.rs` | Input via `uinput` (Wayland-friendly) with XTest fallback; clipboard via wl-clipboard/xclip. | Input parity on both stacks. | 5 |
| **P4.5** | Tray/auto-start abstraction | Dev A | `tray.rs`, `config.rs` | Abstract tray + auto-start behind a trait; implement per-OS (launchd/systemd user service). | Tray + auto-start work on all three OSes. | 3 |
| **P4.6** | Cross-platform CI matrix + installers | Dev A | `.github/workflows/ci.yml`, `docker/`, packaging | Build/test host on win/mac/linux; produce `.dmg`/`.pkg`, `.deb`/AppImage/Flatpak. | CI matrix green; artifacts published. | 4 |

**Phase 4 total ≈ 30 ed (~3 weeks; can overlap Phase 3 partly).**

---

## 7. Phase 5 — Host hardening, packaging integrity, and parity features (fixes F7, F10, F11)

**PM summary:** Make the host safe to run on untrusted networks, remove install friction, and reach feature parity so switchers aren't blocked. **Business risk if skipped:** AV/SmartScreen friction kills consumer installs; abuse vectors deter security-minded users; missing table stakes block adoption.
**Exit gate:** Signed binaries + verified updates; per-session input/clipboard limits + view-only/confirm modes; file transfer + audio + persistent clipboard shipped.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P5.1** | Input rate-limiting + clipboard caps (fix F7) | Dev A | `input.rs`, `session_control.rs` | Token-bucket per session for input events; max clipboard size; drop/log floods. | Flood test throttled; host stays responsive. | 2 |
| **P5.2** | View-only + require-confirmation + session TTL modes | Both | `config.rs`, `session.rs`, `settings_screen.dart` | Host policy: view-only, ask-before-control, idle/absolute session timeout (`session_timeout_mins` finally used). | Modes enforced host-side; surfaced in UI. | 3 |
| **P5.3** | Code signing (Win/mac) + notarization (fix F10) | Dev A | packaging, CI secrets | Authenticode sign Windows binaries; Apple Developer ID sign + notarize macOS. | Clean SmartScreen/Gatekeeper install. | 3 |
| **P5.4** | Signed + hashed auto-update | Dev A | update module, `dashboard.rs` | HTTPS update feed; verify signature + SHA-256 before apply; rollback on failure. | Tampered update rejected; happy path works. | 3 |
| **P5.5** | File transfer channel | Both | `session.rs`, mobile UI | Chunked, resumable, E2EE file send/receive over a dedicated secure channel; progress UI. | 1GB file transfers reliably both directions. | 6 |
| **P5.6** | Audio streaming (host → phone) | Dev A/B | encode module, mobile | Capture system audio (WASAPI/CoreAudio/PipeWire), Opus encode, sync to video track. | A/V acceptably in sync; toggle in UI. | 6 |
| **P5.7** | Persistent bi-directional clipboard | Both | `input.rs`, `webrtc_service.dart` | Auto-sync clipboard both ways with size/type guards + user toggle. | Copy on host appears on phone and vice-versa. | 2 |

**Phase 5 total ≈ 25 ed (~2.5 weeks).**

---

## 8. Phase 6 — QA depth, observability, and doc truth (fixes F12, F9-completion)

**PM summary:** Make the risky paths the *tested* paths and give the team eyes in production. **Business risk if skipped:** security/connectivity regressions ship silently.
**Exit gate:** CI asserts encrypted+authenticated+relay-connected on every run; opt-in, privacy-respecting crash/telemetry; docs verified against code by a checker.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P6.1** | "Security invariants" CI suite | Both | tests, CI | Consolidate P1.9 + tamper/downgrade tests; fail build if a session can be established unencrypted or unauthenticated. | Red build on any downgrade. | 3 |
| **P6.2** | Connectivity matrix in CI (P2P/relay/symmetric) | Dev A | CI, `scripts/` | Nightly job across simulated NAT types; publish success-rate dashboard. | ≥95% success across matrix tracked over time. | 3 |
| **P6.3** | Opt-in telemetry + crash reporting | Both | host + mobile | Privacy-first, off by default, documented schema (no session content, no IP retention). | Users can see/disable; docs match `SECURITY-REVIEW.md` privacy rows. | 3 |
| **P6.4** | Docs-vs-code verifier | Dev B | `scripts/verify-claims.*`, docs | A checker that greps docs for security claims and asserts corresponding enforced flags/constants (e.g., default `Enforced`, pairing TTL 600s). | CI fails if docs overclaim. | 2 |
| **P6.5** | External penetration test (deferred item, now scheduled) | Both | — | Engage a third party post-Phase 1–2; publish summary + fixes. | Findings triaged; high/criticals closed. | (vendor) |

**Phase 6 total ≈ 11 ed + external.**

---

## 9. Phase 7 — Nexus Fabric: self-hostable, code-free device mesh (differentiator + completes F3)

**PM summary:** The infra half of the "radical addition." A Tailscale-style always-on encrypted graph of *your* devices so they reach each other with **no pairing codes**, latency-routed over the relay mesh you already need. Lower risk than Copilot, and it doubles as the definitive connectivity fix. **Business value:** removes onboarding friction entirely and becomes the backbone of the paid hosted-relay tier.
**Exit gate:** A user links devices to a self-hostable "tailnet-like" account; any device reaches any other by name over E2EE, choosing best path (P2P→relay) automatically.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P7.1** | Device-graph identity model | Dev A | new `servers/fabric/`, `security.rs` | Long-term device keypairs enrolled to an account; signed device roster; revocation. | Enroll/revoke device; roster signed. | 5 |
| **P7.2** | Coordination server (self-hostable) | Dev A | `servers/fabric/` | Roster distribution, endpoint exchange, key rotation; runs from one `docker compose`. | Self-host in <10 min from docs. | 6 |
| **P7.3** | Path selection + relay routing | Dev A | `network.rs`, relay | Try direct (STUN) → relay (TURN mesh); pick lowest-latency; seamless failover mid-session. | Live path switch without drop. | 5 |
| **P7.4** | "No-code" connect UX | Dev B | mobile screens | Devices appear by name; tap to connect; pairing codes become optional for one-off/guest access. | Zero-code connect to owned devices. | 4 |
| **P7.5** | One-command self-host stack | Dev A | `docker/`, docs | `docker compose up` brings rendezvous+TURN+fabric with sane TLS defaults; publish guide. | Fresh VPS → working private mesh from docs. | 3 |

**Phase 7 total ≈ 23 ed (~2.5 weeks).**

---

## 10. Phase 8 — Nexus Copilot: the flagship differentiator (the "single smartest addition")

**PM summary:** Turn the phone from a bad mouse into an **intent console**. Reuse `window_list.rs` (UI inventory), `input.rs` (hands), and the frame stream (eyes) so users type/speak goals and the agent executes them on the host — behind a mandatory preview/confirm gate and a panic stop, inside the E2EE session. This is the paid-tier anchor and the story no incumbent can tell. **Build only after Phases 1–3** (it must run inside real E2EE with a real media/input path).
**Exit gate:** From the phone, a user issues a natural-language goal; the agent proposes a step plan, executes on confirm, and verifies via frames; all actions logged; destructive actions always require confirm.

| ID | Task | Owner | Files | Steps | AC | Est |
|---|---|---|---|---|---|---|
| **P8.1** | Host "action API" over the secure channel | Dev A | `input.rs`, `window_list.rs`, `session.rs` | Expose structured, permissioned actions: focus window, click element/coord, type, run whitelisted command, read screen region — all E2EE, all rate-limited (reuses P5.1). | Actions callable + audited; permission-gated. | 5 |
| **P8.2** | Screen understanding | Dev B/A | mobile or host worker | Feed current frame + window list to a vision-capable model; return element candidates + coordinates. | "What's on my screen?" returns accurate summary. | 5 |
| **P8.3** | Planner + preview/confirm gate | Dev B | mobile | Convert intent → ordered step plan rendered for review; **Run**/**Edit**/**Cancel**; auto-run only for a low-risk allowlist; always-visible **Stop**. | No action without preview (except allowlist); stop halts mid-plan. | 5 |
| **P8.4** | Guardrails + audit log | Both | host + mobile | Destructive-action classifier forces explicit confirm; per-session action log; "read-only Copilot" mode ships first. | Guardrail tests pass; log immutable per session. | 3 |
| **P8.5** | BYO/local model option (privacy) | Dev B | mobile settings | Allow user-supplied API key or local model endpoint; document data flow. | Works with at least one hosted + one local backend. | 3 |
| **P8.6** | Voice intent (optional) | Dev B | mobile | On-device speech-to-text → intent box. | Spoken command executes end-to-end. | 3 |

**Phase 8 total ≈ 24 ed (~2.5 weeks). Ship P8.2/P8.3 read-only first; graduate to actions.**

---

## 11. Phase 9 — Efficiency, aesthetics, and intuitive UX polish; then Phase 10 launch

**PM summary (Phase 9):** Make it fast, beautiful, and obvious. Most items are small but compounding.
**Exit gate:** A first-run user connects and controls a PC in <60s without docs; a "Trust Center" makes security legible; 60fps UI, reduced-motion + accessibility pass.

| ID | Task | Owner | Files | Focus |
|---|---|---|---|---|
| **P9.1** | **Trust Center** screen | Dev B | new mobile screen + `dashboard.rs` | One place showing: E2EE active, SAS, transport (P2P/relay), host identity, permissions. Turns security into a visible feature. |
| **P9.2** | First-run onboarding rework | Dev B | pairing/onboarding | 3-step: install host → scan QR → connect; live connectivity check; copyable diagnostics. |
| **P9.3** | Frame pacing + input latency polish | Both | render + input | Pace to device refresh; coalesce mouse moves; predictive cursor; haptics on click. |
| **P9.4** | Remaining CPU scaling → GPU/SIMD | Dev A | encode module | Eliminate any nearest-neighbor CPU resize; use encoder scaling or SIMD. |
| **P9.5** | Visual system pass | Dev B | theme, widgets | Skeleton loaders, empty/error states, reduced-motion, light theme parity, dynamic type, contrast/AA. |
| **P9.6** | Battery/data saver profiles | Dev B | settings | "Data saver", "Balanced", "Crisp" presets mapping to codec/bitrate/FPS. |
| **P9.7** | Accessibility + localization scaffold | Dev B | mobile | Screen-reader labels, focus order; i18n-ready strings. |

**Phase 9 total ≈ 18 ed.**

**Phase 10 — Launch readiness (Both, ≈ 12 ed):** finalize signed releases (win/mac/linux) + Play/F-Droid + winget/Homebrew/Flatpak; publish threat model + audit summary + Trust Center; record the hero demo (cellular connect → Copilot action); one-command self-host guide; monitoring dashboards (deferred Tasks 134/135); staged rollout + feedback loop.

---

## 12. Traceability: every flaw → the tasks that fix it

| Flaw (from analysis §5) | Severity | Mitigated by |
|---|---|---|
| **F1** E2EE not wired / demo default | Blocker | P0.4, P1.1–P1.3, P1.8, P1.9 |
| **F2** Pairing not enforced on data path | Blocker | P1.4, P1.5, P2.8 |
| **F3** No working relay/TURN | Blocker | P2.1–P2.4, P2.9, P7.3 |
| **F4** JPEG/CPU media pipeline | High | P3.1–P3.5, P3.8, P9.4 |
| **F5** Servers: no auth/TLS/limits/persistence | High | P2.5–P2.7 |
| **F6** Windows-only host | High | P4.1–P4.6 |
| **F7** No input/clipboard abuse guards | Medium | P5.1, P5.2, P8.1 |
| **F8** Reconnect thrash | Medium | P3.7 |
| **F9** Docs overclaim security | Medium | P1.10, P6.4 |
| **F10** No code signing / update integrity | Medium | P5.3, P5.4 |
| **F11** Missing parity (files/audio/clipboard) | Low/Med | P5.5, P5.6, P5.7 |
| **F12** Risky paths untested | Medium | P0.2, P0.3, P1.9, P6.1, P6.2 |

**Coverage: 12 / 12 flaws mapped.** No flaw is left unaddressed.

---

## 13. Sequencing, effort, and a realistic timeline

| Phase | Theme | Est (ed) | Gate before proceeding |
|---|---|---:|---|
| 0 | Guardrails + harness | 7.5 | CI loopback + flags exist |
| 1 | **Trust (E2EE + auth)** | 32.5 | Encrypted+authenticated+SAS proven |
| 2 | **Connectivity (TURN + hardening)** | 27 | Relay works on symmetric NAT |
| 3 | Media (codec/HW/adaptive) | 30 | Latency/CPU targets met |
| 4 | Cross-platform host | 30 | mac/linux parity |
| 5 | Hardening + parity | 25 | Signed + limited + files/audio |
| 6 | QA depth + doc truth | 11 (+ext) | Security/connectivity CI green |
| 7 | Fabric (mesh) | 23 | Code-free connect works |
| 8 | Copilot (flagship) | 24 | Guard-railed agent actions |
| 9 | Efficiency/aesthetic/UX | 18 | <60s first-run; Trust Center |
| 10 | Launch | 12 | Signed multi-platform + demo + monitoring |
| **Total** | | **≈240 ed** | ≈ **24 calendar weeks** for 2 FT devs with overlap |

**Recommended release cadence:**
- **Milestone A — "Trustworthy Alpha" (Phases 0–2):** private testers only. This is the *minimum* honest shippable — secure + connects anywhere. ~13 weeks.
- **Milestone B — "Great Product Beta" (Phases 3–6):** public beta; feels local, cross-platform, hardened, tested. ~+9 weeks.
- **Milestone C — "Category Leader 1.0" (Phases 7–10):** Fabric + Copilot + polish + signed launch. ~+overlap to ~24 weeks.

**Overlap guidance:** Dev B can progress Phase 3 stats/UX and Phase 9 polish while Dev A finishes Phase 2/4 backend; Phase 4 (cross-platform) can start once Phase 1 lands since it reuses the same secure session.

---

## 14. Metrics that define success

| Metric | Target | Source |
|---|---|---|
| Sessions established encrypted+authenticated | 100% | P6.1 CI + runtime assert |
| Connection success across NAT matrix | ≥95% | P6.2 nightly |
| Added latency (LAN / WAN, 1080p30) | ≤50ms / ≤120ms | P3.8 baselines |
| Host CPU while streaming (mid-range) | <15% | P3.8 |
| First-run time-to-control | <60s | P9.2 onboarding analytics (opt-in) |
| Trust Center comprehension (user test) | ≥90% correctly identify E2EE state | usability test |
| Paid conversion (active→paid) | Base 3% (see ARR model) | billing |

---

## 15. Top risks & mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Dart Noise interop friction (P1.3) | Slips Phase 1 | Ship a tiny Rust `nexus-noise` cdylib via FFI rather than a pure-Dart port; reuse the audited `snow` crate. |
| HW encoder fragmentation (P3.2) | Slips Phase 3 | Ship SW (openh264/libvpx) first behind the real track; add HW per-vendor incrementally. |
| Scope creep from Copilot | Delays trust work | Hard rule: Phase 8 cannot start before Phase 1–3 gates pass; ship read-only Copilot first. |
| Two-dev bandwidth | Timeline slips | Cut Phase 5 audio (P5.6) and Phase 8.6 voice to post-1.0 if needed; they are not on the critical trust/connectivity path. |
| Security audit finds design gaps (P6.5) | Rework | Schedule audit right after Phase 2 so findings land while the architecture is still malleable. |

---

## 16. Immediate next actions (first 2 weeks)

1. **P0.1–P0.5** — branch model, loopback + Flutter integ harness, security-mode flag, threat model. *(Both)*
2. **P1.1** — write the E2EE envelope spec and get it reviewed before coding. *(Dev A)*
3. **P1.2 + P1.3 kickoff** — host handshake wiring + the `nexus-noise` FFI decision. *(Dev A → Dev B)*
4. Stand up a **coturn** instance in staging (P2.1) in parallel so Phase 2 isn't blocked on infra. *(Dev A)*
5. Draft the **docs-vs-code** honesty pass list (P1.10) so marketing language stops overclaiming today. *(Dev B)*

> **The one sentence to tape to the monitor:** *Make "secure" and "from anywhere" true before making anything else better.* Everything in this plan is ordered around that.

---

*Plan authored to be executed task-by-task. Each `P<phase>.<n>` is scoped to a single PR with its own acceptance criteria; keep `changes_summary.md` and `PROGRESS.md` updated per `CLAUDE.md` house rules as tasks close.*
