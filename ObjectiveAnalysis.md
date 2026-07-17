# Nexus Remote — Objective Analysis & Category Verdict

**Reviewer:** Independent engineering + product review
**Date:** 2026-07-03
**Repo state reviewed:** `apps/host-daemon` (Rust), `apps/mobile` (Flutter), `servers/{rendezvous,relay}` (Go), `docs/`
**Scope of review:** Architecture, security-as-built, streaming pipeline, input, NAT traversal, mobile UX, servers, code quality, docs, testing, packaging, go-to-market, and a 3-scenario ARR model.
**Positioning assumed (per product owner):** #1 for **developers & power users**, **self-hostable / privacy-first**, monetized as **freemium subscription over an open-source core** (free self-host; paid hosted relay network + Pro + Team).

> **Reviewer's stance:** This is a rigorous, code-grounded review, not a pitch. Every flaw below cites the actual file/line evidence. The tone is deliberately blunt because the product owner asked for honesty. Where the code is genuinely good, it is credited; where the marketing claims outrun the code, that gap is named plainly.

---

## 1. One-paragraph verdict

Nexus Remote is a **well-architected, surprisingly complete MVP skeleton** with a clean multi-language monorepo, a thoughtful Rust host daemon, a polished Flutter client, and honest internal documentation. It is roughly **75–80% of the way to a working demo** and maybe **35–40% of the way to a trustworthy product.** The bones are good enough that it *could* become a real contender in the self-hosted remote-desktop niche — the same lane as RustDesk — **but only if three architectural truths are fixed before any launch:** (1) the advertised end-to-end encryption is **not actually wired into the live session** and is off by default; (2) the pairing code that supposedly gates access is **never verified on the signaling/session data path**, so anyone who learns a host's device UUID can drive the machine; and (3) there is **no working relay/TURN**, so any connection that isn't on the same LAN or a friendly NAT will simply fail. Until those are closed, the product's core promises — *secure* and *from anywhere* — are marketing, not engineering. Fix them and Nexus has a credible, defensible wedge. Ship as-is and the first serious security writeup ends the project.

**Successor potential:** **Medium-high, conditional.** It will not displace TeamViewer/AnyDesk (attended enterprise) or Parsec (game-grade low-latency). It *can* become a leading **open-source, self-hostable, mobile-first** remote desktop — the "Tailscale-flavored RustDesk" — if it out-executes RustDesk on trust, connectivity, and mobile UX. That is a winnable fight.

---

## 2. Category landscape & where Nexus fits

| Competitor | Strength | Weakness Nexus can exploit |
|---|---|---|
| **RustDesk** | OSS, self-hostable, cross-platform, real relay (`hbbr`/`hbbs`) | Utilitarian mobile UX, rough onboarding, trust perception |
| **TeamViewer / AnyDesk** | Mature, reliable, enterprise features | Expensive, proprietary, cloud-mandatory, privacy concerns |
| **Chrome Remote Desktop** | Free, dead-simple | Google-locked, no self-host, weak power-user controls |
| **Parsec** | Ultra-low-latency, GPU-grade video | Gaming-focused, not privacy/self-host, weak mobile control |
| **Tailscale + VNC/RDP** | Real mesh networking, strong crypto | DIY, no polished mobile remote-control UX |

**Nexus's honest lane:** *the privacy-first, self-hostable, mobile-first remote desktop for developers* — RustDesk's openness + Tailscale's trust story + a materially better phone experience. Nothing in the current codebase makes that impossible; several things currently make it untrue.

---

## 3. Feature & aspect ratings

Scores are **as-built today**, 1–10, where 10 = production-grade best-in-class. "Potential" is the realistic ceiling after the Section 6 fixes.

| # | Aspect | Score | Potential | One-line rationale |
|---|---|:---:|:---:|---|
| 1 | Overall architecture / monorepo | **8** | 9 | Clean separation (Rust host / Flutter client / Go servers); sensible module boundaries. |
| 2 | Rust host daemon code quality | **7.5** | 9 | Idiomatic, good error diagnostics (`diagnose_dxgi_error`), thoughtful session teardown. |
| 3 | Screen capture (DXGI/scrap) | **7** | 8.5 | Real Desktop Duplication, multi-monitor, DPI-aware; idle/`WouldBlock` handled well. |
| 4 | Video pipeline (encode/transport) | **3** | 8 | JPEG-over-datachannel with CPU nearest-neighbor scaling; **no VP8/H.264, no HW encode, region-diffing unused.** |
| 5 | Input injection (mouse/kbd/clipboard) | **7** | 8.5 | Solid `SendInput`, virtual-desktop mapping, modifiers, unicode typing. Missing rate-limit/gamepad. |
| 6 | E2E encryption (**as-built**) | **2** | 9 | Noise XX code exists but is **never called live**; demo mode on by default → **advertised E2EE is off.** |
| 7 | Access control / pairing enforcement | **2** | 9 | `verify_pairing_code()` exists but is **never invoked** on signaling/session; device UUID = full control. |
| 8 | NAT traversal / connectivity | **3** | 8.5 | STUN only; "relay" returns `ws://localhost` and ICE never uses it → **symmetric/CGNAT fails.** |
| 9 | Reconnect / session resilience | **6.5** | 8 | Good backoff + video-channel timing fix; still restart-loop-prone under flaky ICE. |
| 10 | Mobile client UX | **7.5** | 9 | Genuinely nice: gestures, scaling modes, dev keyboard, quality indicator, honest "waiting for video" state. |
| 11 | Visual design / theme | **8** | 9 | Cohesive dark design tokens, tasteful gradients; on par with commercial apps. |
| 12 | Host dashboard (local :9080) | **7** | 8.5 | Useful control surface; localhost-bound (good). No auth (acceptable only because localhost). |
| 13 | Rendezvous server | **5** | 8 | Works; **no auth, `CheckOrigin:true`, no TLS, no rate limit, in-memory only.** |
| 14 | Relay server | **3** | 8 | WebSocket byte-forwarder; not a TURN; `TokenSecret` unused; `relay_url` hardcoded localhost. |
| 15 | Cross-platform coverage | **4** | 8 | Host is **Windows-only**; macOS/Linux host and iOS deferred; big TAM cap. |
| 16 | Documentation (internal) | **8.5** | 9 | Unusually honest (`PROGRESS.md`, incident report); a real asset for a small team. |
| 17 | Documentation (accuracy vs reality) | **4** | 9 | README/User Guide claim E2EE + "from anywhere" the code does not yet deliver. |
| 18 | Testing / CI | **5.5** | 8 | Unit tests for crypto/state; CI present; **no live E2E encryption/connectivity coverage.** |
| 19 | Packaging / updates | **5** | 8 | NSIS installer + auto-update claimed; no code signing → AV false positives likely. |
| 20 | Onboarding (pairing UX) | **6.5** | 9 | QR + 6-char code is good; undermined by connectivity failures off-LAN. |

**Weighted composite (as-built): ≈ 5.2 / 10.** **Potential after fixes: ≈ 8.4 / 10.**
Translation: *good engineering, dangerous gaps, high ceiling.*

---

## 4. The Perks: what is genuinely strong

- **Clean, believable architecture.** The Rust/Flutter/Go split is the right one. Modules (`capture`, `input`, `network`, `session`, `security`) are cohesive and readable. A new engineer could onboard in a day.
- **Host-side robustness details that show real care.** `diagnose_dxgi_error()` maps raw HRESULTs to human causes (OBS/ShadowPlay contention, secure desktop, TDR). The idle-frame refresh to keep SCTP alive on a static screen, the DXGI release/re-init on monitor switch, and the video-channel-in-answer-SDP fix are all the kind of hard-won fixes that usually take months to discover.
- **The mobile client is legitimately good.** Trackpad/absolute modes, four scaling modes, a developer keyboard, host clipboard sync, monitor picker, and — importantly — a **UI that honestly distinguishes "WebRTC connected" from "video actually arriving."** Most teams fake this.
- **Design language is commercial-grade.** `nexus_theme.dart` is a coherent, modern token set. This does not look like a hobby project.
- **Intellectually honest documentation.** `PROGRESS.md` grades components at 60–80% instead of claiming done; the incident report (`INC-VIDEO-2026-05-28`) is a model root-cause writeup. This culture is worth more than most features.
- **Security *primitives* are the right choices.** Noise XX (`Noise_XX_25519_ChaChaPoly_BLAKE2s`), DPAPI key storage, X25519/ChaCha20-Poly1305. The building blocks are correct — they are simply not connected to the live data path yet.

---

## 5. The Flaws: Critical Areas for Improvement

Each flaw is tagged with **severity** (Blocker / High / Medium / Low), the **evidence** in-code, and the **impact**. The mitigation plan (separate file `NEXUS-REMEDIATION-PLAN.md`) addresses every item here, in order.

### F1 — Advertised E2EE is not wired into the live session (demo mode on by default) — **BLOCKER**
- **Evidence:** `security.rs` defines `NoiseHandshake`, `create_responder_handshake`, `SecureTransport::{encrypt,decrypt}`, but a repo-wide search shows **zero call sites** for any of them outside `security.rs`/`security_tests.rs`. `session.rs` moves input/video over raw WebRTC data channels with no Noise layer. `demo_mode_enabled()` returns **`true` when `NEXUS_DEMO_MODE` is unset** (`security.rs:452`), i.e. the default ships with E2EE deferred, and the dashboard reports `demo_mode: true`.
- **Nuance (stated fairly):** WebRTC data channels are DTLS-encrypted in transit, so this is not "plaintext on the wire." The real defects are (a) **no end-to-end authentication binding the stream to the paired device's static key**, so a malicious/compromised rendezvous can swap DTLS fingerprints in the SDP and MITM undetected, and (b) the product **markets "End-to-End Encryption"** (README, User Guide) while shipping it **off**. That is both a security gap and a truth-in-advertising gap.
- **Impact:** The single most important promise of the product is currently false. One credible security writeup ("Nexus's E2EE is disabled by default and unauthenticated") is an extinction-level PR event for a *privacy-first* brand.

### F2 — Pairing code is never enforced on the signaling/session data path — **BLOCKER**
- **Evidence:** `security.rs` has `verify_pairing_code()` — **never called** in `session.rs` or `network.rs`. The rendezvous `SignalingWebSocket` (`rendezvous/main.go`) forwards any message to any `to` device ID. The host `run_session_loop` accepts **any** `offer` from **any** peer and immediately starts capture + input injection. The pairing code only gates the *lookup* (code → device_id); once the UUID is known, no code is required to connect.
- **Impact:** **Remote takeover.** Anyone who learns/guesses a host `device_id` (a UUID, also exposed in logs/dashboard/registration) can open a session and control mouse/keyboard/clipboard. Combined with `CheckOrigin: true` and no rendezvous auth, this is an unauthenticated RCE-equivalent on the desktop.

### F3 — No working relay / TURN; "connect from anywhere" is untrue off-LAN — **BLOCKER (for the core promise)**
- **Evidence:** The relay server (`relay/main.go`) is a WebSocket **byte-forwarder** and returns `"relay_url": "ws://localhost:PORT"` (`RequestRelayToken`). The mobile `_tryRelayFallback` only adds an ICE server **if `relay_url` starts with `turn:`/`turns:`** (`webrtc_service.dart`), which it never does — so the relay is **never used for ICE**. There is no TURN server anywhere in the repo (only STUN: `stun.l.google.com`).
- **Impact:** Symmetric NAT and carrier-grade NAT (i.e., **most cellular networks** — the flagship "control your PC from your phone anywhere" scenario) will **fail to connect** with no fallback. The product works on LAN and lucky NATs, and silently fails exactly where users need it most.

### F4 — Video pipeline is JPEG-over-datachannel with CPU scaling — **HIGH**
- **Evidence:** `session.rs` `frame_to_jpeg()` does per-pixel **nearest-neighbor** resize on the CPU, then JPEG-encodes whole frames and chunks them (`NXVJ`). `RegionDiffer` exists in `capture.rs` but is **not used** in the streaming path. `DisplayConfig.hardware_encoding = true` and `max_bitrate_kbps` are **cosmetic** (never reach an encoder). PLAN doc claims "H.264 baseline" (Task 044) — not in the code.
- **Impact:** High CPU on host, high bandwidth, visible quality/latency tradeoffs, heavy battery/data on mobile. This caps the product at "usable" and blocks the "feels local" bar that wins users. It is also the reason latency claims ("<50ms", "0ms") are misleading — stats are idle because there is no RTP media track.

### F5 — Rendezvous & relay have no auth, no TLS, no rate limiting, in-memory only — **HIGH**
- **Evidence:** `rendezvous/main.go`: `upgrader.CheckOrigin => true`, no auth on register/lookup/signaling, no rate limiting, `map`-only state (lost on restart). `relay/main.go`: `TokenSecret` read from env but **never used** to sign/verify; tokens are random and not bound to device/session.
- **Impact:** Signaling can be spammed/hijacked; pairing codes brute-forceable (36⁶ ≈ 2.2B but **no attempt limiting** and 10-min window); server restart drops all state. Not deployable to the public internet as-is.

### F6 — Host is Windows-only; iOS/macOS/Linux deferred — **HIGH (TAM cap)**
- **Evidence:** All host capture/input is `#[cfg(target_os = "windows")]`; non-Windows paths are stubs (`capture.rs`, `input.rs`). PLAN defers macOS/Linux host and iOS client to V1.1.
- **Impact:** Developers are disproportionately on macOS/Linux. A Windows-only host halves-to-thirds the reachable "control my dev machine" market and blocks the strongest word-of-mouth cohort.

### F7 — No input rate-limiting / abuse guards on the host — **MEDIUM (security/DoS)**
- **Evidence:** `input.rs` injects every event with no throttling, size caps, or per-session quotas; clipboard get/set unbounded. Security checklist marks these unchecked.
- **Impact:** A malicious or buggy client can flood `SendInput`, exfiltrate clipboard, or wedge the host. Needed before untrusted networks.

### F8 — Reconnect logic can still thrash; "sessions cycle" is a known symptom — **MEDIUM**
- **Evidence:** Incident report documents ~15–55s session cycles; host mitigates with a 300ms DXGI drain + guard, mobile with a 45s grace, but the design still tears down and re-offers on transient ICE disconnects.
- **Impact:** Flaky-network sessions can loop instead of gracefully recovering; poor perceived reliability.

### F9 — Claims vs reality gap in user-facing docs — **MEDIUM (trust/legal)**
- **Evidence:** README: "End-to-End Encryption … complete privacy"; User Guide: "All data is encrypted with Noise Protocol." Code default is demo mode (no Noise). User Guide states pairing expiry "10 minutes" in one place and settings/troubleshooting say "5 minutes" / "10 minutes" inconsistently vs `PAIRING_CODE_EXPIRY_SECS = 600`.
- **Impact:** Overclaiming security is the fastest way to lose a privacy audience — and a potential consumer-protection issue.

### F10 — No code signing / update integrity — **MEDIUM**
- **Evidence:** Security checklist: code signing, HTTPS update checks, hash verification all unchecked. `WINDOWS-COMPAT.md` flags AV false positives for input injection + capture.
- **Impact:** SmartScreen/AV friction on install (fatal for consumer conversion) and an unsigned auto-updater is itself an attack surface.

### F11 — No file transfer, no audio, one-shot clipboard, limited "power-user" surface — **LOW/MEDIUM (competitive parity)**
- **Evidence:** Clipboard is text-only and pull-based; no file drop, no audio channel, no session recording, no multi-session.
- **Impact:** Table-stakes features competitors have; their absence blocks switching.

### F12 — Testing doesn't cover the risky paths — **MEDIUM**
- **Evidence:** Good unit tests for Noise handshake *in isolation* and state machines, but **no test asserts that a live session is encrypted/authenticated**, and none exercises real NAT/relay connectivity. The one thing most likely to be broken in prod is the least tested.
- **Impact:** Regressions in security/connectivity ship silently.

---

## 6. Suggestions to become best-in-class (what "best of them all" requires)

These map 1:1 onto the flaws and are sequenced by leverage. Full task-level detail is in `NEXUS-REMEDIATION-PLAN.md`.

1. **Make the promise true first (F1, F2, F9).** Wire Noise XX into the live transport, bind it to the paired static key, verify the pairing code at session start, and add a **manually verifiable Short Authentication String (SAS)** shown on both host and phone so users can confirm no MITM. Flip `NEXUS_DEMO_MODE` off by default only after this lands. Then rewrite the docs to match.
2. **Ship real connectivity (F3, F5).** Stand up a real **TURN** service (coturn or an embedded Pion TURN in the relay), issue **time-limited HMAC-signed TURN credentials** from the relay (`TokenSecret` finally used), and pass `turn:` URLs to the client so ICE actually uses them. Add TLS + auth + rate limiting to rendezvous/relay and back them with Redis/Postgres.
3. **Upgrade the media path (F4).** Move to a real **WebRTC video track** with **VP8/VP9 or H.264**, hardware-encode where available (NVENC/AMF/QSV; Media Foundation fallback), wire `max_bitrate_kbps` and adaptive bitrate to actual encoder params, and use the existing `RegionDiffer` for damage-aware encoding. Target genuine <50ms LAN / <120ms WAN with correct stats.
4. **Cross-platform the host (F6).** macOS (ScreenCaptureKit + CGEvent) and Linux (PipeWire/X11) host support to unlock the developer core.
5. **Harden the host (F7, F10).** Per-session input rate limits, clipboard size caps, optional "view-only" and "require-confirmation" modes, code signing on all binaries, signed+hashed updates.
6. **Resilience (F8, F12).** Prefer ICE restart over full re-offer on transient disconnects; add integration tests that assert *encrypted + authenticated + connected-via-relay* on every CI run.
7. **Competitive parity (F11).** File transfer, audio, persistent clipboard, session recording, multi-monitor-as-multi-window.
8. **Efficiency & aesthetics polish:** damage-diff encoding (bandwidth), frame pacing to device refresh, SIMD/threaded scaling if any CPU resize remains, skeleton-load and reduced-motion states, a one-screen "Trust Center" surfacing E2EE + SAS + transport (P2P/relay) live.

---

## 7. The single smartest, most radical, most accretive addition

**Nexus Copilot — a natural-language "do it for me" agent that drives the host through the channels you already built.**

**The insight:** the hardest part of controlling a 2560×1440 desktop from a 6-inch phone is not connectivity — it is **precision**. Fat-fingering a tiny cursor is miserable. Every incumbent makes you pixel-hunt. Nexus already has the three ingredients nobody else has wired together on a phone: **live frames** (`capture`), a **window/UI inventory** (`window_list.rs`), and **full input injection** (`input.rs`). Point a model at those and the phone stops being a bad mouse and becomes an **intent console**: you type or say *"open the failing GitHub Actions log,"* *"kill whatever's on port 3000,"* *"find the Figma tab and copy the share link,"* and the agent plans and executes on the host — **with a mandatory preview-and-confirm gate and a hard stop button**, all inside the encrypted session.

**Why it's the right bet for *this* product and audience:**
- **Uniquely enabled by the codebase.** It reuses `window_list`, `input`, and `capture` almost as-is; it is additive, not a rewrite.
- **Turns a me-too into a category.** "Remote desktop you can *delegate to*" is a story RustDesk/TeamViewer/AnyDesk/Parsec cannot tell without rebuilding their input+capture+agent stack.
- **Perfect for developers/power users** — the exact people who will trust an agent to run a command and who feel the tiny-screen pain most.
- **Monetizes cleanly.** It is the natural anchor of the paid tier (agent actions/month), giving the freemium model a reason to convert that isn't a paywall on basic remoting.
- **On-brand for privacy.** Runs inside the E2EE session; offer a "bring-your-own-model / local-model" option so the privacy crowd keeps trust.

**MVP scope (deliberately small, guard-railed):** intent box on the session screen → agent proposes a **step list** (e.g., "focus window X → click Y → type Z") rendered as a preview → user taps **Run** (or auto-run for whitelisted low-risk actions) → each step executes over the existing input channel → live frames confirm success → **panic stop** always visible. No destructive action without explicit confirm. Ship read-only "explain what's on my screen" first to build trust, then graduated action permissions.

**Lower-risk alternative (if you want infra over AI):** a **self-hostable "Nexus Fabric" relay mesh** — a Tailscale-style always-on encrypted device graph so your devices reach each other with **no pairing codes at all**, with latency-routed TURN. It is less differentiating but more certain, and it doubles as the fix for F3. *Recommendation: build Fabric as part of remediation (you need the relay anyway), then layer Copilot as the flagship differentiator.*

---

## 8. Go-to-market: how to become #1 in the self-hosted lane

**Positioning line:** *"Your PC, in your pocket — end-to-end encrypted, self-hostable, and smart enough to drive itself."*

**Wedge & sequence:**
1. **Win trust loudly.** After F1/F2 land, publish a **plain-English threat model + a third-party audit** and a live **Trust Center** in-app (E2EE on, SAS match, P2P vs relay). Privacy-first audiences buy trust, not features. This is the whole moat against TeamViewer.
2. **Developer bottom-up motion.** Launch on Hacker News / r/selfhosted / r/rust with an honest "how we wired Noise into WebRTC and built a self-hostable TURN mesh" writeup. Devs reward transparency and self-hosting.
3. **Differentiate on mobile UX + Copilot.** Short demo videos: *"control my Windows box from my phone on the subway (cellular, via relay), then tell it to kill a hung process — without touching the cursor."* That clip is the entire ad.
4. **Freemium that respects the ethos:** **Free** = self-host everything, P2P + your own relay, unlimited personal devices. **Pro (~$8/mo)** = managed global relay network, Copilot actions, file transfer, higher bitrate/HW encode. **Team (~$12/seat/mo)** = shared device groups, SSO, audit log, admin policy. OSS core keeps the community; hosted convenience + Copilot monetize.
5. **Distribution:** Google Play + F-Droid (privacy cred), signed Windows installer + winget, then macOS (Homebrew) and Linux (Flatpak) once the host is cross-platform. A one-line `docker compose` for the whole self-hosted stack is itself a marketing asset for this crowd.
6. **Proof over adjectives.** Replace "military-grade"-style language with verifiable specifics (Noise XX, SAS, self-hostable relay, reproducible builds, audit link). This audience punishes hype and rewards receipts.

---

## 9. ARR projection — "if done perfectly"

**Model = freemium subscription over an OSS/self-hostable core.** Numbers are a **model with explicit assumptions**, not a forecast; treat them as a range. All prices are Nexus's own assumed tiers (illustrative), not claims about competitors.

**Core assumptions**
- Pricing: **Pro $8/mo (~$90/yr effective w/ annual discount)**, **Team $12/seat/mo (~$130/seat/yr)**. Blended paid ARPU ≈ **$100/yr**.
- Freemium is real: most users self-host free. Monetization = hosted-relay convenience + Copilot + Team.
- Paid conversion of **active** users: Conservative **1.5%**, Base **3%**, Aggressive **5%** (RustDesk-style OSS funnels convert low; Copilot lifts it).
- All three depend on **F1–F3 fixed pre-launch.** If they are not, realistic ARR is ~$0 (trust collapse) — this is the single biggest swing factor.

| Scenario | End-Y1 active users | End-Y3 active users | Paid % | Blended ARPU | **Y1 ARR** | **Y3 ARR** | Y5 ARR (directional) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Conservative** | 40,000 | 250,000 | 1.5% | $95 | **~$57K** | **~$356K** | ~$0.9M |
| **Base** | 90,000 | 700,000 | 3.0% | $100 | **~$270K** | **~$2.1M** | ~$5–7M |
| **Aggressive ("done perfectly")** | 200,000 | 2,000,000 | 5.0% | $110 | **~$1.1M** | **~$11M** | ~$25–35M |

**How to read this:** The self-hosted OSS lane is a **volume-and-trust** game, not a high-ARPU one — Conservative/Base are the honest planning cases. The **Aggressive** column is only reachable if **Copilot becomes the reason people pay** (lifting conversion toward SaaS-like 5%+), the **Team tier** lands with real SSO/audit (raising ARPU), and the trust story is impeccable. Getting to **~$10M+ ARR by Y3** is plausible *only* in that "everything compounds" world. The realistic, defensible target is **Base: low-single-digit-million ARR by Y3**, which for a small team on an OSS core is an excellent outcome.

**Biggest ARR levers, ranked:** (1) fixing F1–F3 so the product is trustable at all; (2) Copilot conversion lift; (3) Team tier ARPU; (4) cross-platform host expanding the funnel; (5) hosted-relay reliability (churn control).

---

## 10. Final scorecard

| Dimension | As-built | After remediation |
|---|:---:|:---:|
| Engineering foundation | Strong | Strong |
| Security **truthfulness** | **Failing** | Strong |
| Core promise deliverability ("secure, from anywhere") | **Not met** | Met |
| Product/UX polish | Good | Excellent |
| Differentiation | Low | High (Copilot + trust) |
| Category-leader potential | Conditional | Real |
| **Composite** | **≈5.2 / 10** | **≈8.4 / 10** |

**Bottom line:** Nexus Remote is a good engineer's project one honest quarter of work away from being a real product — and one launch-too-early away from being a cautionary tale. The order of operations is non-negotiable: **make "secure" and "from anywhere" true, then make it delightful, then make it smart.** Do that and the self-hosted-remote-desktop crown is genuinely in reach. The detailed, phased execution plan follows in `NEXUS-REMEDIATION-PLAN.md`.

---

*Prepared as an objective technical + product review. All defect claims are grounded in the current source; verify against `apps/host-daemon/src/{security,session,network,capture,input}.rs`, `apps/mobile/lib/services/webrtc_service.dart`, and `servers/{rendezvous,relay}/main.go`.*
