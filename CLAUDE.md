# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Nexus Remote is a secure, low-latency remote desktop system for controlling Windows PCs from Android devices. It uses end-to-end encryption (Noise Protocol XX + AES-256) with P2P connectivity and relay fallback.

**Current Status:** Dev A completed Phases 1-3 backend (tasks 016-028, 041-066). Dev B frontend work in progress.

## Build & Run Commands

### Host Daemon (Rust)
```powershell
cd apps/host-daemon
cargo build                    # Debug build
cargo build --release         # Release build (LTO enabled)
cargo test                    # Run tests
cargo clippy -- -D warnings   # Lint
cargo fmt                     # Format

# Run with debug logging
$env:RUST_LOG="nexus_host_daemon=debug"; cargo run
```

### Mobile Client (Flutter)
```powershell
cd apps/mobile
flutter pub get               # Install dependencies
flutter run                   # Run on device
flutter build apk             # Build APK
flutter test                  # Run tests
flutter analyze               # Lint
dart format .                 # Format
```

### Servers (Go)
```powershell
cd servers/relay              # or servers/rendezvous
go build                      # Build
go test ./...                 # Run tests
go fmt ./...                  # Format
```

## Architecture

```
apps/
├── host-daemon/              # Rust - Windows host
│   └── src/
│       ├── main.rs           # Entry point
│       ├── security.rs       # Noise Protocol, DPAPI, pairing codes
│       ├── network.rs        # STUN, WebRTC, P2P/relay, connection state
│       ├── capture.rs        # DXGI screen capture, multi-monitor
│       ├── input.rs          # Mouse/keyboard injection (SendInput)
│       ├── config.rs         # Configuration management
│       └── tray.rs           # System tray, auto-start
└── mobile/                   # Flutter - Android client
    └── lib/
        ├── screens/          # UI screens
        ├── providers/        # Riverpod state management
        ├── models/           # Data models
        └── widgets/          # Reusable components

servers/
├── relay/                    # Go - NAT traversal relay
└── rendezvous/               # Go - Device discovery & pairing
```

## Key APIs

**Rendezvous Server:**
- `POST /api/v1/devices/register` - Register device
- `GET /api/v1/devices/lookup/{code}` - Lookup by pairing code
- `WebSocket /api/v1/signaling/{device_id}` - WebRTC signaling

**Pairing:** 6-character alphanumeric codes, 5-minute expiry

**Connection States:** Disconnected → Discovering → Connecting → Connected (with RelayFallback and Reconnecting states)

## Development Rules

### Branch Naming
```
feature/XXX-description   # New features (XXX = task number)
fix/XXX-description       # Bug fixes
docs/description          # Documentation
chore/description         # Maintenance
```

### Commit Format (Conventional Commits)
```
feat(host): add DXGI screen capture
fix(mobile): resolve gesture conflict
```

### Change Logging (Required)
After significant changes, update:
- `changes_summary.md` with timestamps (YYYY-MM-DD @ HH:MM AM/PM)
- `PROGRESS.md` with phase/task status

### File Recovery
Before deleting files, backup to `/recovery/[filename]_[timestamp].backup`

## Windows Requirements
- Visual Studio Build Tools 2022 with C++ workload
- Windows 10 SDK

## Environment Variables
Create `.env.local` (gitignored):
```env
NEXUS_LOG_LEVEL=debug
NEXUS_RENDEZVOUS_URL=http://localhost:18080
NEXUS_RELAY_URL=http://localhost:18081
```
