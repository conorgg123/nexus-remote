# Nexus Remote

<p align="center">
  <img src="docs/assets/logo-placeholder.png" alt="Nexus Remote Logo" width="200"/>
</p>

<p align="center">
  <strong>Secure, low-latency remote desktop access for developers and power users</strong>
</p>

<p align="center">
  <a href="#features">Features</a> •
  <a href="#quick-start">Quick Start</a> •
  <a href="#architecture">Architecture</a> •
  <a href="#development">Development</a> •
  <a href="#license">License</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/status-in%20development-yellow" alt="Status"/>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-blue" alt="Platform"/>
  <img src="https://img.shields.io/badge/encryption-E2EE-green" alt="Encryption"/>
  <img src="https://img.shields.io/github/license/conorgg123/nexus-remote" alt="License"/>
</p>

---

## Features

- 🔐 **End-to-End Encryption** - Noise XX session encryption with pairing-code proof, SAS check, and host key pinning
- ⚡ **Low Latency** - < 50ms on local network, < 100ms over internet
- 📱 **Mobile-First** - Optimized for controlling desktop from Android and iOS
- 🌐 **P2P Connection** - Direct connection with relay fallback
- 🏠 **Self-Hostable** - Run your own infrastructure, no vendor lock-in
- 👨‍💻 **Developer-Focused** - IDE-aware controls and readable text scaling

## Quick Start

### Host (Windows / macOS / Linux)

1. Download the latest host daemon from [Releases](../../releases)
2. Run the installer
3. Open **http://127.0.0.1:9080** for the web dashboard, or check the tray/menu status for the pairing code

### Client (Android / iOS)

1. Download from Google Play / App Store (coming soon), or build from source
2. Tap "Join Network"
3. Enter the pairing code from your PC
4. Connect!

**iOS:** Build on a Mac — see [docs/IOS-BUILD.md](docs/IOS-BUILD.md).

## Architecture

```
nexus-remote/
├── apps/
│   ├── host-daemon/     # Rust - Windows/macOS/Linux capture & streaming
│   └── mobile/          # Flutter - Android/iOS client
├── servers/
│   ├── relay/           # Go - Connection relay for NAT traversal
│   ├── rendezvous/      # Go - Device discovery & pairing
│   └── fabric/          # Go - self-hostable device graph/roster
├── shared/
│   └── proto/           # Protocol definitions
├── docs/                # Documentation
└── docker/              # Self-hosting templates
```

## Technology Stack

| Component | Technology |
|-----------|------------|
| Host Daemon | Rust |
| Mobile Client | Flutter/Dart (Android + iOS) |
| Relay Server | Go |
| Encryption | Noise Protocol (XX) |
| Streaming | WebRTC |
| Local Storage | SQLite |

## Development

### Prerequisites

- **Rust** 1.75+ (host daemon)
- **Flutter** 3.16+ (mobile client)
- **Go** 1.21+ (servers)
- **Docker** (optional, for self-hosting)

### Setup

```bash
# Clone the repository
git clone https://github.com/conorgg123/nexus-remote.git
cd nexus-remote

# Host daemon (Rust)
cd apps/host-daemon
cargo build

# Mobile client (Flutter)  
cd apps/mobile
flutter pub get
flutter run

# Servers (Go)
cd servers/relay
go build
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for detailed development guidelines.
See [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md) for remediation-era security boundaries and open risks.
See [docs/CONNECTIVITY.md](docs/CONNECTIVITY.md) for TURN, signaling auth, ports, and production env.
See [docs/CROSS-PLATFORM-HOST.md](docs/CROSS-PLATFORM-HOST.md) for macOS/Linux host permissions, input, capture, auto-start, and packages.
See [docs/FABRIC.md](docs/FABRIC.md), [docs/COPILOT.md](docs/COPILOT.md), and [docs/LAUNCH-READINESS.md](docs/LAUNCH-READINESS.md) for mesh, agent, and launch gates.
Motion/interaction standards: see .claude/skills/nexus-motion/SKILL.md and DESIGN_ENGINEERING_PRD.md.

## Team

| Role | GitHub |
|------|--------|
| Dev A (Backend/Systems) | [@conorgg123](https://github.com/conorgg123) |
| Dev B (Frontend/Mobile) | *Coming soon* |

## Roadmap

- [x] Phase 0: Project Setup
- [ ] Phase 1: Core Infrastructure
- [ ] Phase 2: Host Daemon (Windows)
- [ ] Phase 3: Mobile Client (Android)
- [ ] Phase 4: Testing & Polish
- [ ] Phase 5: Launch

## License

This project is licensed under the MIT License - see [LICENSE](LICENSE) for details.

---

<p align="center">
  Made with ❤️ for developers who work from anywhere
</p>
