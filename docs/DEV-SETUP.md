# Development Environment Setup

This guide covers setting up your development environment for Nexus Remote.

## Prerequisites

### Required Tools

| Tool | Version | Download |
|------|---------|----------|
| Rust | 1.75+ | [rustup.rs](https://rustup.rs) |
| Flutter | 3.16+ | [flutter.dev](https://flutter.dev/docs/get-started/install) |
| Go | 1.21+ | [go.dev](https://go.dev/doc/install) |
| Git | Latest | [git-scm.com](https://git-scm.com) |
| VS Code | Latest | [code.visualstudio.com](https://code.visualstudio.com) (recommended) |

### Windows-Specific

- Visual Studio Build Tools 2022 with C++ workload
- Windows 10 SDK

## Installation

### 1. Clone the Repository

```powershell
git clone --recurse-submodules https://github.com/conorgg123/nexus-remote.git
cd nexus-remote
```

If you already cloned without submodules:

```powershell
.\scripts\init-submodules.ps1
```

```bash
./scripts/init-submodules.sh   # Mac/Linux
```

### 2. Install Rust Toolchain

```powershell
# Install Rust
winget install Rustlang.Rustup

# Add components
rustup component add clippy rustfmt

# Verify installation
cargo --version
```

### 3. Install Flutter

```powershell
# Download Flutter SDK
# Extract to C:\flutter

# Add to PATH
$env:Path += ";C:\flutter\bin"

# Verify installation
flutter doctor
```

### 4. Install Go

```powershell
winget install GoLang.Go

# Verify installation
go version
```

## Project Setup

### Host Daemon (Rust)

```powershell
cd apps/host-daemon

# Build debug
cargo build

# Run with logging (opens dashboard at http://127.0.0.1:9080)
$env:RUST_LOG="nexus_host_daemon=debug"
$env:NEXUS_RENDEZVOUS_URL="http://127.0.0.1:18080"   # default ports
$env:NEXUS_RELAY_URL="http://127.0.0.1:18081"
cargo run
```

See [HOST-DASHBOARD.md](HOST-DASHBOARD.md) for dashboard pages and API.

> **Dashboard sidebar not updating?** The UI is embedded in the host binary at compile time. After pulling changes, stop the daemon and run `cargo run` again, then hard-refresh the browser (Ctrl+Shift+R).

### Mobile Client (Flutter)

Requires Flutter on PATH. First-time or after pulling platform changes:

```powershell
.\scripts\setup-mobile.ps1
```

```powershell
cd apps/mobile

# Get dependencies
flutter pub get

# Run on connected device
flutter run

# Build APK
flutter build apk
```

### Mobile Client (iOS on Mac)

iOS builds require macOS, Xcode, and CocoaPods. See **[IOS-BUILD.md](IOS-BUILD.md)** for the full workflow (clone from GitHub → `./scripts/setup-ios.sh` → run on simulator/device).

```bash
./scripts/setup-ios.sh
cd apps/mobile
flutter run -d ios --dart-define=RENDEZVOUS_URL=http://YOUR_PC_LAN_IP:18080
```

### Servers (Go)

```powershell
cd servers/relay

# Build
go build

# Run
./relay
```

## VS Code Extensions

Recommended extensions for this project:

- **rust-analyzer** - Rust language support
- **Dart** - Dart language support
- **Flutter** - Flutter development
- **Go** - Go language support
- **GitLens** - Git integration
- **Error Lens** - Inline error display

## Environment Variables

Create a `.env.local` file in the project root (never commit this):

```env
# Development settings
NEXUS_LOG_LEVEL=debug
NEXUS_RENDEZVOUS_URL=http://localhost:18080
NEXUS_RELAY_URL=http://localhost:18081
```

## Running Tests

```powershell
# Rust tests
cd apps/host-daemon
cargo test

# Flutter tests
cd apps/mobile
flutter test

# Go tests
cd servers/relay
go test ./...
```

## Common Issues

### Rust build fails on Windows

Make sure you have Visual Studio Build Tools installed:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools
```

Then install C++ tools from the Visual Studio Installer.

### Flutter can't find Android SDK

```powershell
flutter doctor --android-licenses
flutter config --android-sdk path/to/android/sdk
```

### Port already in use

Nexus defaults to ports **18080** (rendezvous) and **18081** (relay) to avoid clashing with other services (port 8080 is commonly used on Windows). The Go servers, host daemon, and mobile client all use these by default:

```powershell
cd servers/rendezvous
go run .            # listens on 18080 by default

cd servers/relay
go run .            # listens on 18081 by default

cd apps/host-daemon
cargo run           # defaults to http://127.0.0.1:18080 / :18081
```

To use different ports, set `PORT` on the servers and `NEXUS_RENDEZVOUS_URL` / `NEXUS_RELAY_URL` on the host daemon.

Check what's using a port:

```powershell
netstat -ano | findstr :18080
```

The host **dashboard** binds to **9080** (http://127.0.0.1:9080).

## Next Steps

1. Read [CONTRIBUTING.md](../CONTRIBUTING.md) for contribution guidelines
2. Check the [task list](../docs/6-TASK-LIST-OPTIMIZED.md) for available work
3. Join our Discord for help and discussion
