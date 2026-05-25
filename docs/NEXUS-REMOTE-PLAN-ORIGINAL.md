---
name: Nexus Remote
overview: A complete implementation guide for Nexus Remote following the 8-Step Playbook methodology, producing all required specification documents (PRD, APP-FLOW, TECH-ARCHITECTURE, Task List) for production-ready development.
todos: []
---

# Nexus Remote - Complete Implementation Guide

## Overview

This plan creates a full implementation specification for Nexus Remote following the 8-Step Playbook methodology. Each step produces a standalone document that, combined, enables any developer or AI coder to build the entire product.

---

## Document Structure to Create

```
The Big One/
  cursor_project_rules/
    implementation-plan.mdc
  docs/
    1-VISION.md
    2-PRD.md
    3-APP-FLOW.md
    4-WIREFRAMES.md
    5-TECH-ARCHITECTURE.md
    6-TASK-LIST.md
    7-SEED-DATA.md
  src/
    (implementation follows)
```

---

## Step 1: One-Sentence Vision (VISION.md)

**Nexus Remote** is a cross-platform remote access app that provides E2EE secured, low-latency desktop streaming with developer-optimized mobile controls for power users and small teams.

**Key Constraints:**

- E2EE mandatory (Noise Protocol + AES-256)
- Self-hostable (no vendor lock-in)
- P2P-first with relay fallback
- Cross-platform: Windows/macOS/Linux hosts, Android/iOS clients, Web dashboard

**Primary Platform:** Android client + Windows host (MVP)

---

## Step 2: Full Professional PRD (PRD.md)

Based on the initial PRD + UI mockup, the complete PRD will include:

### 2.1 Product Vision and Goals

- Secure remote access for developers/IT professionals
- Superior to Steam Link for productivity use cases
- Privacy-first with self-hosting option

### 2.2 Target Audience and Personas

| Persona | Description | Primary Need |

|---------|-------------|--------------|

| DevDan | Solo developer, 3 machines | Quick access to workstation from phone |

| AdminAlex | IT admin, 20+ servers | Fleet management, audit trails |

| HomelabHarry | Self-hoster, privacy-focused | No cloud dependency, LAN-first |

| TeamTina | Small team lead | Shared device access, permissions |

### 2.3 User Stories (MVP)

- As a user, I want to scan a QR code so that I can pair my phone to my PC in under 30 seconds
- As a user, I want to see all my devices with online/offline status so that I know which are available
- As a user, I want readable text scaling so that I can code on my phone screen
- As a user, I want E2EE by default so that my sessions are private
- As an admin, I want to see infrastructure status so that I know if relays are healthy

### 2.4 Must-Have Features (MVP)

From the UI mockup analysis:

- Device grid with status cards (Online/Away/Offline)
- Join Network enrollment flow
- Host Daemon download/install
- P2P Mesh connectivity with AES-256
- Infrastructure status dashboard
- Filter/search nodes
- Basic notifications system

### 2.5 Nice-to-Have Features

- IDE-aware overlays
- Voice commands
- Bluetooth audio routing
- Team permissions/roles
- Assets inventory

### 2.6 Non-Functional Requirements

| Requirement | Target |

|-------------|--------|

| Latency (local) | < 50ms |

| Latency (remote) | < 100ms |

| Connection success | > 98% |

| Crash rate | < 0.5% |

| TTFF | < 3 seconds |

### 2.7 Technical Constraints

- Rust for host daemon (performance critical)
- Flutter for mobile (cross-platform efficiency)
- Go or Rust for relay/rendezvous servers
- SQLite for local storage
- Noise Protocol for handshake
- WebRTC for media transport

### 2.8 Success Metrics

- Year 1: 500K-800K downloads
- NPS: > 70
- Session success rate: > 98%
- Average session duration: > 15 minutes

### 2.9 Roadmap Phases

- **MVP (Q2 2026)**: Windows host + Android client + core streaming
- **V1 (Q3 2026)**: macOS/Linux hosts + iOS client + web dashboard
- **V2+ (Q4 2026+)**: Team features, enterprise SSO, differentiators

---

## Step 3: App Flow (APP-FLOW.md)

Complete screen-by-screen navigation based on the UI mockup:

### 3.1 Onboarding Flow

```
[Welcome] --> [Download Host Daemon] --> [Run Installer] --> [Generate Pairing Code]
    |                                                              |
    v                                                              v
[Mobile: Enter Code] --> [Verify Connection] --> [Device Added to Network]
```

### 3.2 Main Navigation Structure

```mermaid
flowchart TD
    Sidebar[Sidebar Navigation]
    Sidebar --> Devices[Devices - Primary View]
    Sidebar --> Security[Security Settings]
    Sidebar --> Recent[Recent Sessions]
    Sidebar --> Assets[Assets Inventory]
    Sidebar --> Team[Team Management]
    Sidebar --> Notifications[Notifications]
    Sidebar --> Support[Support]
    Sidebar --> Settings[Settings]
```

### 3.3 Devices Screen (Main View from Mockup)

**Purpose:** Display all enrolled devices with status and quick access

**UI Elements:**

- Header: "Nexus Remote" title + "E2EE Secured Session Layer" subtitle
- Search: "Filter nodes..." input field
- CTA Button: "+ Join Network" (cyan/teal)
- Device Cards Grid (3 columns on desktop)
- Host Daemon Download Card
- Infrastructure Status Panel

**Device Card Elements:**

- Device icon (monitor/server)
- Status badge: ONLINE (green) / AWAY (yellow) / OFFLINE (gray)
- Last seen timestamp: "JUST NOW" / "15M AGO"
- Device name + platform badge: "Workstation-Primary [WIN]"
- Connection info: "P2P MESH" + "AES-256" badges
- IP address display
- "ACCESS" button with lightning icon

**Interactions:**

| Element | Action | Result |

|---------|--------|--------|

| Filter input | Type text | Filter device cards in real-time |

| Join Network | Click | Open enrollment modal |

| Device Card | Click ACCESS | Initiate streaming session |

| Device Card | Long press | Show context menu (rename/remove/details) |

| Host Daemon buttons | Click | Download installer for OS |

### 3.4 Active Session Screen

**Purpose:** Remote desktop streaming view

**UI Elements:**

- Streaming viewport (full screen)
- Floating toolbar (auto-hide)
- Gesture overlay (when enabled)
- Scaling mode toggle
- Keyboard button
- Disconnect button

**States:**

- Connecting: Spinner + "Establishing secure connection..."
- Connected: Live stream + latency indicator
- Reconnecting: "Connection interrupted, reconnecting..."
- Disconnected: "Session ended" + return button

### 3.5 Settings Screen

**Purpose:** Configure app behavior

**Sections:**

- Account (profile, logout)
- Display (scaling default, theme)
- Input (trackpad sensitivity, keyboard layout)
- Network (relay preferences, bandwidth limits)
- Security (key management, session timeout)
- About (version, licenses)

---

## Step 4: Wireframes (WIREFRAMES.md)

Text-based wireframe for Devices screen (matching mockup):

```
+----------------------------------------------------------+
|  [Logo] Nexus                                             |
+----------------------------------------------------------+
|                                                           |
|  [Home] Devices          Nexus Remote                     |
|  [Shield] Security       E2EE Secured Session Layer       |
|  [Clock] Recent                                           |
|  [Box] Assets            [Search: Filter nodes...]  [+ Join Network]
|  [Users] Team                                             |
|                          +-------------+ +-------------+ +-------------+
|                          | [Monitor]   | | [Server]    | | [Server]    |
|                          | * ONLINE    | | * AWAY      | | * ONLINE    |
|  [Bell] Notifications 3  | Workstation | | Dev-Laptop  | | Edge-Server |
|  [?] Support             | [WIN]       | | -M3         | | -Lnx        |
|  [Gear] Settings         | P2P | AES   | | P2P | AES   | | P2P | AES   |
|                          | 192.168.1.45| | 192.168.1.12| | 10.0.0.122  |
|  +-----------------+     | [ACCESS ->] | | [ACCESS]    | | [ACCESS ->] |
|  | NEXUS CLOUD     |     +-------------+ +-------------+ +-------------+
|  | Boost with      |
|  | distributed     |     +---------------------------+
|  | relays.         |     | [Monitor]        [v]      |
|  | [Upgrade Now]   |     | Host Daemon               |
|  +-----------------+     | Download and run...       |
|                          | [WINDOWS]  [MACOS]        |
|  [Avatar] Alex Chen      +---------------------------+
|  alex.dev@nexus          
|                          +------------------------------------------+
+------------------------  | [Zap] Infrastructure Status              |
                           | RELAYS: ACTIVE  STUN: CONNECTED          |
                           | Cloud: Global(3) | Noise Protocol | 99.98% | 0 |
                           +------------------------------------------+
```

---

## Step 5: Technical Architecture (TECH-ARCHITECTURE.md)

### 5.1 Tech Stack

| Layer | Technology | Rationale |

|-------|------------|-----------|

| Host Daemon | Rust | Performance, memory safety, cross-platform |

| Mobile Client | Flutter/Dart | Single codebase for iOS/Android |

| Web Dashboard | React + TypeScript | Modern, component-based |

| Relay Server | Go | Concurrent connections, easy deployment |

| Database (local) | SQLite | Lightweight, embedded |

| Database (server) | PostgreSQL | Scalable, relational |

| Streaming | WebRTC | NAT traversal, proven media stack |

| Encryption | Noise Protocol (XX) | Modern, audited, forward secrecy |

### 5.2 Folder Structure

```
nexus-remote/
  apps/
    host-daemon/           # Rust
      src/
        main.rs
        capture/           # Screen capture (DXGI/CG/PipeWire)
        input/             # Input injection
        network/           # P2P + WebRTC
        security/          # Noise, key storage
      Cargo.toml
    mobile/                # Flutter
      lib/
        main.dart
        screens/
        widgets/
        services/
        models/
      pubspec.yaml
    web-dashboard/         # React
      src/
        components/
        pages/
        hooks/
        api/
      package.json
  servers/
    relay/                 # Go
    rendezvous/            # Go
  shared/
    proto/                 # Protocol definitions
  docs/
  docker/
```

### 5.3 Database Schema

```sql
-- Devices table
CREATE TABLE devices (
  id TEXT PRIMARY KEY,
  public_key TEXT UNIQUE NOT NULL,
  name TEXT NOT NULL,
  platform TEXT NOT NULL,  -- win/mac/linux
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  last_seen TIMESTAMP,
  status TEXT DEFAULT 'offline',  -- online/away/offline
  local_ip TEXT,
  metadata JSONB
);

-- Sessions table
CREATE TABLE sessions (
  id TEXT PRIMARY KEY,
  device_id TEXT REFERENCES devices(id),
  user_id TEXT NOT NULL,
  started_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  ended_at TIMESTAMP,
  disconnect_reason TEXT,
  duration_seconds INTEGER,
  avg_latency_ms INTEGER
);

-- Audit log
CREATE TABLE audit_log (
  id SERIAL PRIMARY KEY,
  event_type TEXT NOT NULL,
  device_id TEXT,
  user_id TEXT,
  details JSONB,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

### 5.4 API Endpoints

```yaml
# Device Management
POST   /api/v1/devices/enroll     # Enroll new device
GET    /api/v1/devices            # List all devices
GET    /api/v1/devices/:id        # Get device details
DELETE /api/v1/devices/:id        # Remove device
PATCH  /api/v1/devices/:id        # Update device (rename)

# Sessions
POST   /api/v1/sessions/start     # Initiate connection
POST   /api/v1/sessions/:id/end   # End session
GET    /api/v1/sessions/recent    # Recent sessions

# Infrastructure
GET    /api/v1/infra/status       # Relay/STUN status
GET    /api/v1/infra/relays       # Available relays

# Auth
POST   /api/v1/auth/pair          # QR/code pairing
POST   /api/v1/auth/verify        # Verify pairing code
```

### 5.5 Authentication Flow

```mermaid
sequenceDiagram
    participant Host as Host Daemon
    participant Mobile as Mobile App
    participant Rendezvous as Rendezvous Server
    
    Host->>Host: Generate keypair
    Host->>Host: Display pairing code
    Mobile->>Mobile: User enters code
    Mobile->>Rendezvous: Lookup host by code
    Rendezvous-->>Mobile: Host public key + endpoint
    Mobile->>Host: Noise XX handshake
    Host-->>Mobile: Session established
    Note over Host,Mobile: All traffic now E2EE
```

### 5.6 P2P Connection Flow

```mermaid
sequenceDiagram
    participant Client
    participant STUN
    participant Relay
    participant Host
    
    Client->>STUN: Get public IP/port
    Host->>STUN: Get public IP/port
    Client->>Host: Try direct P2P
    alt P2P Success
        Client-->>Host: Direct connection
    else P2P Fails (NAT)
        Client->>Relay: Connect via relay
        Host->>Relay: Connect via relay
        Relay-->>Client: Relayed connection
    end
```

---

## Step 6: Task List (TASK-LIST.md)

### Phase 0: Project Setup (Tasks 001-015)

```
001. Initialize monorepo with workspace structure
002. Set up Rust project for host-daemon with Cargo
003. Set up Flutter project for mobile client
004. Configure GitHub Actions CI/CD pipeline
005. Add Rust linting (clippy) and formatting (rustfmt)
006. Add Flutter linting and testing setup
007. Create Docker templates for self-hosting
008. Set up Sentry for error tracking
009. Create contribution guidelines (CONTRIBUTING.md)
010. Set up branch protection rules
011. Create development environment documentation
012. Set up pre-commit hooks
013. Configure code coverage reporting
014. Create project README with badges
015. Set up Discord/communication channel
```

### Phase 1: Core Infrastructure (Tasks 016-040)

```
016. Implement Noise Protocol XX handshake in Rust
017. Create secure key storage abstraction (DPAPI/Keychain)
018. Build pairing code generator (6-digit alphanumeric)
019. Implement rendezvous server (Go) basic structure
020. Add device registration endpoint
021. Add device lookup by pairing code
022. Implement STUN client for NAT traversal
023. Build WebRTC signaling flow
024. Create relay server skeleton
025. Implement relay authentication
026. Add connection fallback logic (P2P -> Relay)
027. Create connection state machine
028. Build reconnection logic with exponential backoff
029. Add connection quality metrics collection
030. Implement session audit logging
031. Create device status heartbeat system
032. Build online/away/offline state detection
033. Add last-seen timestamp tracking
034. Create infrastructure status API
035. Implement relay health checks
036. Add STUN connectivity testing
037. Create SQLite local database schema
038. Implement device persistence layer
039. Add session history storage
040. Create settings storage abstraction
```

### Phase 2: Host Daemon (Tasks 041-070)

```
041. Create Windows screen capture using DXGI
042. Implement macOS screen capture using CoreGraphics
043. Add Linux screen capture using PipeWire
044. Build frame encoding pipeline (H.264 baseline)
045. Add AV1 encoding support (optional, higher quality)
046. Implement adaptive bitrate logic
047. Create region diffing for efficiency
048. Build mouse input injection (Windows)
049. Add keyboard input injection (Windows)
050. Implement mouse input injection (macOS)
051. Add keyboard input injection (macOS)
052. Create Linux input injection (uinput)
053. Build clipboard sync (text only MVP)
054. Implement multi-monitor detection
055. Add monitor selection in session
056. Create system tray application (Windows)
057. Build menu bar application (macOS)
058. Implement auto-start on boot
059. Add unattended access mode
060. Create Windows installer (MSI/NSIS)
061. Build macOS installer (DMG/pkg)
062. Create Linux packages (deb/rpm/AppImage)
063. Implement auto-update mechanism
064. Add crash reporting integration
065. Create host-side settings UI
066. Implement bandwidth limiting
067. Add frame rate limiting option
068. Create logging system with rotation
069. Build diagnostic data export
070. Add host security hardening
```

### Phase 3: Mobile Client (Tasks 071-110)

```
071. Create Flutter project structure
072. Implement app navigation (GoRouter)
073. Build Devices screen UI matching mockup
074. Create device card widget
075. Add status badge component
076. Implement device grid layout
077. Create search/filter functionality
078. Build "Join Network" modal
079. Implement QR code scanner
080. Add manual code entry option
081. Create pairing flow UI
082. Build session connection screen
083. Implement WebRTC client in Flutter
084. Create streaming video renderer
085. Build touch-to-mouse translation
086. Implement trackpad mode
087. Add two-finger scroll gesture
088. Create pinch-to-zoom scaling
089. Build virtual keyboard overlay
090. Add modifier key buttons (Ctrl/Alt/Cmd)
091. Implement special keys (Esc, Tab, arrows)
092. Create dev keyboard layout
093. Build scaling mode selector
094. Implement fit-to-screen mode
095. Add pixel-perfect mode
096. Create "readable text" mode
097. Build session toolbar
098. Add disconnect button
099. Create session quality indicator
100. Implement notification system
101. Build Settings screen
102. Add theme toggle (dark/light)
103. Create connection history
104. Implement quick reconnect
105. Add biometric unlock option
106. Create About screen
107. Build error handling UI
108. Add offline state handling
109. Create loading states
110. Implement pull-to-refresh
```

### Phase 4: Testing and Polish (Tasks 111-130)

```
111. Write unit tests for Noise Protocol implementation
112. Create integration tests for pairing flow
113. Build E2E tests for session lifecycle
114. Add performance benchmarks
115. Create latency measurement tests
116. Test on real Android devices (5+ models)
117. Test on real iOS devices (3+ models)
118. Verify Windows 10/11 compatibility
119. Test macOS 12/13/14 support
120. Verify Linux distros (Ubuntu/Fedora)
121. Conduct security review checklist
122. Perform penetration testing
123. Fix identified vulnerabilities
124. Optimize battery consumption
125. Profile and reduce memory usage
126. Improve cold start time
127. Polish animations and transitions
128. Finalize app icons and assets
129. Create onboarding tutorial
130. Prepare app store assets
```

### Phase 5: Launch (Tasks 131-140)

```
131. Write user documentation
132. Create troubleshooting guide
133. Set up support ticketing
134. Configure production relays
135. Set up monitoring dashboards
136. Prepare launch marketing materials
137. Submit to Google Play Store
138. Submit to Apple App Store
139. Publish host daemon releases
140. Monitor launch metrics
```

---

## Step 7: Seed Data (SEED-DATA.md)

```json
{
  "devices": [
    {
      "id": "dev-001",
      "name": "Workstation-Primary",
      "platform": "win",
      "status": "online",
      "local_ip": "192.168.1.45",
      "last_seen": "2025-12-28T23:04:00Z"
    },
    {
      "id": "dev-002", 
      "name": "Dev-Laptop-M3",
      "platform": "mac",
      "status": "away",
      "local_ip": "192.168.1.12",
      "last_seen": "2025-12-28T22:49:00Z"
    },
    {
      "id": "dev-003",
      "name": "Edge-Server-Lnx",
      "platform": "linux",
      "status": "online",
      "local_ip": "10.0.0.122",
      "last_seen": "2025-12-28T23:04:00Z"
    }
  ],
  "users": [
    {
      "id": "user-001",
      "name": "Alex Chen",
      "email": "alex.dev@nexus",
      "role": "admin"
    }
  ],
  "infrastructure": {
    "relays": {
      "count": 3,
      "region": "Global",
      "status": "active"
    },
    "stun": {
      "status": "connected"
    },
    "uptime": "99.98%",
    "active_sessions": 0
  }
}
```

---

## Files to Create

| File | Description |

|------|-------------|

| `docs/1-VISION.md` | One-sentence vision and constraints |

| `docs/2-PRD.md` | Complete Product Requirements Document |

| `docs/3-APP-FLOW.md` | Screen-by-screen navigation guide |

| `docs/4-WIREFRAMES.md` | Text-based wireframes for all screens |

| `docs/5-TECH-ARCHITECTURE.md` | Full technical specification |

| `docs/6-TASK-LIST.md` | 140 numbered implementation tasks |

| `docs/7-SEED-DATA.md` | Sample data for development |

| `cursor_project_rules/implementation-plan.mdc` | Progress tracking file |

---

## Summary

This implementation guide follows the 8-Step Playbook exactly, producing 7 comprehensive documents that enable any developer to build Nexus Remote from scratch. The plan is based on:

1. The original PRD (timeline, phases, features)
2. The UI mockup (exact screens, components, styling)
3. The 8-Step Playbook methodology (structured deliverables)

Ready to create all files upon approval.