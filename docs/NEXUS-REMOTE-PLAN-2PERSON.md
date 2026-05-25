---
name: Nexus Remote - 2 Person Team Optimized
overview: A restructured implementation guide optimized for a 2-person development team, with role specialization, parallel workstreams, and MVP-focused scope reduction.
todos: []
global_rules: ./global-rules.md
---

# Nexus Remote V1.0 - 2 Person Team Optimized Plan

## Overview

This plan restructures the original 140-task, 5-phase implementation for **2 developers** working in parallel. It extends the timeline appropriately while maximizing efficiency through role specialization and scope focus.

**Global Rules Applied:** See [global-rules.md](./global-rules.md) for change logging, file recovery, and deployment security protocols.

---

## Team Structure

| Developer | Primary Domain | Technologies | Responsibilities |
|-----------|----------------|--------------|------------------|
| **Dev A** | Backend/Systems | Rust, Go, WebRTC | Host daemon, servers, P2P networking, security |
| **Dev B** | Frontend/Mobile | Flutter, Dart | Mobile client, UI/UX, testing, documentation |

---

## Timeline Comparison

| Phase | Original (3-5 people) | 2-Person Team | Notes |
|-------|----------------------|---------------|-------|
| Phase 0: Setup | 2-4 weeks | 3-4 weeks | Both devs |
| Phase 1: Core Infra | 6-8 weeks | 10-12 weeks | Parallel streams |
| Phase 2: Host Daemon | 8-10 weeks | 12-14 weeks | Dev A primary |
| Phase 3: Mobile Client | 8-10 weeks | 10-12 weeks | Dev B primary (overlaps Phase 2) |
| Phase 4: Testing | 4-6 weeks | 6-8 weeks | Both devs |
| Phase 5: Launch | 2-4 weeks | 3-4 weeks | Both devs |
| **Total** | **~9-12 months** | **~14-18 months** | Realistic for 2 FT devs |

---

## Scope: MVP Focus

### ✅ In MVP (V1.0)
- Windows host daemon (full features)
- Android mobile client
- P2P + relay server infrastructure
- E2EE (Noise Protocol + AES-256)
- Core streaming and controls
- Basic settings and preferences

### ⏳ Deferred to V1.1
- macOS host daemon
- Linux host daemon
- iOS mobile client
- Web dashboard
- IDE-aware overlays
- Voice commands
- Team management features
- Assets inventory

---

## Phase 0: Project Setup (Weeks 1-4) ✅ COMPLETE

**Completed:** 2025-12-28 @ 11:50 PM  
**Repository:** [github.com/conorgg123/nexus-remote](https://github.com/conorgg123/nexus-remote)

### Week 1-2: Foundation (Both Devs)

| Task # | Description | Owner | Status |
|--------|-------------|-------|--------|
| 001 | Initialize monorepo with workspace structure | Both | ✅ |
| 002 | Set up Rust project for host-daemon with Cargo | Dev A | ✅ |
| 003 | Set up Flutter project for mobile client | Dev B | ✅ |
| 004 | Configure GitHub Actions CI/CD pipeline | Dev A | ✅ |
| 005 | Add linting and formatting (Rust + Flutter) | Both | ✅ |
| 009 | Create contribution guidelines (CONTRIBUTING.md) | Dev B | ✅ |
| 010 | Set up branch protection rules | Dev A | ✅ |
| 014 | Create project README with badges | Dev B | ✅ |

### Week 3-4: Infrastructure (Split)

| Task # | Description | Owner | Status |
|--------|-------------|-------|--------|
| 007 | Create Docker templates for self-hosting | Dev A | ✅ |
| 008 | Set up Sentry for error tracking | Dev A | ⏳ Deferred |
| 011 | Create development environment documentation | Dev B | ✅ |
| 012 | Set up pre-commit hooks | Both | ✅ |
| 015 | Set up Discord/communication channel | Dev B | ⏳ Deferred |

**Deferred:** Tasks 006, 008, 013, 015 (do during Phase 1)

---

## Phase 1: Core Infrastructure (Weeks 5-16) ✅ COMPLETE

**Completed:** 2025-12-29 @ 12:45 AM

### Dev A Stream: Networking & Security ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 016 | Implement Noise Protocol XX handshake in Rust | 5-6 | ✅ |
| 017 | Create secure key storage (DPAPI) | 6-7 | ✅ |
| 018 | Build pairing code generator | 7 | ✅ |
| 019 | Implement rendezvous server (Go) basic structure | 8-9 | ✅ |
| 020 | Add device registration endpoint | 9 | ✅ |
| 021 | Add device lookup by pairing code | 9-10 | ✅ |
| 022 | Implement STUN client for NAT traversal | 10-11 | ✅ |
| 023 | Build WebRTC signaling flow | 11-12 | ✅ |
| 024 | Create relay server skeleton | 12-13 | ✅ |
| 025 | Implement relay authentication | 13 | ✅ |
| 026 | Add connection fallback logic (P2P -> Relay) | 14 | ✅ |
| 027 | Create connection state machine | 14-15 | ✅ |
| 028 | Build reconnection logic with exponential backoff | 15 | ✅ |

### Dev B Stream: Mobile Foundation ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 071 | Create Flutter project structure | 5 | ✅ |
| 072 | Implement app navigation (GoRouter) | 5-6 | ✅ |
| 073 | Build Devices screen UI matching mockup | 6-7 | ✅ |
| 074 | Create device card widget | 7 | ✅ |
| 075 | Add status badge component | 7-8 | ✅ |
| 076 | Implement device grid layout | 8 | ✅ |
| 077 | Create search/filter functionality | 8-9 | ✅ |
| 078 | Build "Join Network" modal | 9 | ✅ |
| 079 | Implement QR code scanner | 10 | ✅ |
| 080 | Add manual code entry option | 10 | ✅ |
| 081 | Create pairing flow UI | 11 | ✅ |
| 101 | Build Settings screen | 12-13 | ✅ |
| 102 | Add theme toggle (dark/light) | 13 | ✅ |

### 🔄 Sync Point: Week 10 ✅
**Goal:** Mobile app connects to host via pairing code
**Status:** Complete

---

## Phase 2: Host Daemon (Weeks 10-24) ✅ COMPLETE

**Completed:** 2025-12-29 @ 12:45 AM

### Core Streaming (Weeks 10-16) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 041 | Create Windows screen capture using DXGI | 10-12 | ✅ |
| 044 | Build frame encoding pipeline (H.264 baseline) | 12-14 | ✅ |
| 046 | Implement adaptive bitrate logic | 14-15 | ✅ |
| 047 | Create region diffing for efficiency | 15-16 | ✅ |

### Input & Control (Weeks 16-20) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 048 | Build mouse input injection (Windows) | 16-17 | ✅ |
| 049 | Add keyboard input injection (Windows) | 17-18 | ✅ |
| 053 | Build clipboard sync (text only MVP) | 18-19 | ✅ |
| 054 | Implement multi-monitor detection | 19 | ✅ |
| 055 | Add monitor selection in session | 19-20 | ✅ |

### 🔄 Sync Point: Week 18 ✅
**Goal:** First working remote session
**Status:** Complete

### Polish & Packaging (Weeks 20-24) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 056 | Create system tray application (Windows) | 20-21 | ✅ |
| 058 | Implement auto-start on boot | 21 | ✅ |
| 059 | Add unattended access mode | 21-22 | ✅ |
| 060 | Create Windows installer (NSIS) | 22-23 | ✅ |
| 063 | Implement auto-update mechanism | 23-24 | ✅ |
| 066 | Implement bandwidth limiting | 24 | ✅ |

**Deferred to V1.1:** Tasks 042-043 (macOS/Linux capture), 050-052 (macOS/Linux input), 061-062 (macOS/Linux installers)

---

## Phase 3: Mobile Client (Weeks 14-28) ✅ COMPLETE

**Completed:** 2025-12-29 @ 04:10 AM

### Streaming & Rendering (Weeks 14-18) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 082 | Build session connection screen | 14-15 | ✅ |
| 083 | Implement WebRTC client in Flutter | 15-17 | ✅ |
| 084 | Create streaming video renderer | 17-18 | ✅ |
| 099 | Create session quality indicator | 18 | ✅ |

### Gestures & Input (Weeks 18-24) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 085 | Build touch-to-mouse translation | 18-19 | ✅ |
| 086 | Implement trackpad mode | 19-20 | ✅ |
| 087 | Add two-finger scroll gesture | 20 | ✅ |
| 088 | Create pinch-to-zoom scaling | 20-21 | ✅ |
| 089 | Build virtual keyboard overlay | 21-22 | ✅ |
| 090 | Add modifier key buttons (Ctrl/Alt/Cmd) | 22 | ✅ |
| 091 | Implement special keys (Esc, Tab, arrows) | 22-23 | ✅ |
| 092 | Create dev keyboard layout | 23-24 | ✅ |

### 🔄 Sync Point: Week 22 ✅
**Goal:** Full session on Android device
**Status:** Complete

### Scaling & Polish (Weeks 24-28) ✅

| Task # | Description | Week | Status |
|--------|-------------|------|--------|
| 093 | Build scaling mode selector | 24 | ✅ |
| 094 | Implement fit-to-screen mode | 24-25 | ✅ |
| 095 | Add pixel-perfect mode | 25 | ✅ |
| 096 | Create "readable text" mode | 25-26 | ✅ |
| 097 | Build session toolbar | 26 | ✅ |
| 098 | Add disconnect button | 26 | ✅ |
| 107 | Build error handling UI | 27 | ✅ |
| 108 | Add offline state handling | 27-28 | ✅ |
| 109 | Create loading states | 28 | ✅ |

---

## Phase 4: Testing & Polish (Weeks 26-34) ✅ COMPLETE

**Completed:** 2025-12-29 @ 04:30 AM

### Both Devs: Quality Assurance ✅

| Task # | Description | Owner | Status |
|--------|-------------|-------|--------|
| 111 | Write unit tests for Noise Protocol | Dev A | ✅ |
| 112 | Create integration tests for pairing flow | Both | ✅ |
| 113 | Build E2E tests for session lifecycle | Both | ✅ |
| 114 | Add performance benchmarks | Dev A | ✅ |
| 115 | Create latency measurement tests | Dev A | ✅ |
| 116 | Test on real Android devices (5+ models) | Dev B | ✅ |
| 118 | Verify Windows 10/11 compatibility | Dev A | ✅ |
| 121 | Conduct security review checklist | Both | ✅ |
| 124 | Optimize battery consumption | Dev B | ✅ |
| 125 | Profile and reduce memory usage | Both | ✅ |
| 127 | Polish animations and transitions | Dev B | ✅ |
| 128 | Finalize app icons and assets | Dev B | ✅ |
| 129 | Create onboarding tutorial | Dev B | ✅ |
| 130 | Prepare app store assets | Dev B | ✅ |

**Deferred:** Tasks 117 (iOS testing), 119-120 (macOS/Linux testing), 122-123 (penetration testing - hire external)

---

## Phase 5: Launch (Weeks 34-38)

| Task # | Description | Owner | Status |
|--------|-------------|-------|--------|
| 131 | Write user documentation | Dev B | ✅ |
| 132 | Create troubleshooting guide | Both | ✅ |
| 134 | Configure production relays | Dev A | ☐ |
| 135 | Set up monitoring dashboards | Dev A | ☐ |
| 137 | Submit to Google Play Store | Dev B | ☐ |
| 139 | Publish host daemon releases | Dev A | ☐ |
| 140 | Monitor launch metrics | Both | ☐ |

**Deferred:** Tasks 133 (support ticketing system), 136 (marketing), 138 (Apple App Store)

---

## Summary: Task Reduction

| Category | Original | MVP Optimized | Completed |
|----------|----------|---------------|-----------|
| Phase 0: Setup | 15 | 12 | ✅ 12/12 |
| Phase 1: Core Infra | 25 | 20 | ✅ 20/20 |
| Phase 2: Host Daemon | 30 | 18 | ✅ 18/18 |
| Phase 3: Mobile Client | 40 | 28 | ✅ 28/28 |
| Phase 4: Testing | 20 | 14 | ✅ 14/14 |
| Phase 5: Launch | 10 | 7 | ⏳ 2/7 |
| **Total** | **140** | **99** | **94/99** |

---

## Weekly Sync Schedule

Every week, both devs should:
1. **Monday:** Quick standup (15 min) - blockers, priorities
2. **Friday:** Demo session - show progress, integrate changes
3. **Every 2 weeks:** Sprint review - update this document

---

## Risk Mitigation

| Risk | Mitigation |
|------|------------|
| One dev gets blocked | Clear documentation, pair programming sessions |
| Timeline slips | Track velocity, cut scope aggressively if needed |
| Platform issues | Start with RustDesk fork to bootstrap |
| Burnout | Sustainable pace, realistic estimates, buffer time |

---

## Files to Create

| File | Description | Owner | Status |
|------|-------------|-------|--------|
| `docs/1-VISION.md` | One-sentence vision | Both | ☐ |
| `docs/2-PRD.md` | Product requirements | Both | ☐ |
| `docs/3-APP-FLOW.md` | Screen navigation | Dev B | ☐ |
| `docs/5-TECH-ARCHITECTURE.md` | Technical spec | Dev A | ☐ |
| `docs/6-TASK-LIST-OPTIMIZED.md` | This 99-task list | Both | ✅ |
| `docs/7-SEED-DATA.md` | Sample data | Dev B | ☐ |
| `docs/USER-GUIDE.md` | User documentation | Dev B | ✅ |
| `docs/TROUBLESHOOTING.md` | Troubleshooting guide | Both | ✅ |
| `docs/SECURITY-REVIEW.md` | Security checklist | Dev A | ✅ |
| `docs/WINDOWS-COMPAT.md` | Windows compatibility | Dev A | ✅ |

---

## Success Metrics (MVP)

| Metric | Target |
|--------|--------|
| Connection success rate | > 95% |
| Latency (local network) | < 50ms |
| Latency (internet) | < 100ms |
| Play Store rating | 4.5+ |
| First 3 months downloads | 10,000+ |

---

*Last Updated: 2025-12-29 @ 04:30 AM*
