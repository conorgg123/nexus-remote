# Nexus Remote - User Guide
## Task 131: User Documentation

Welcome to Nexus Remote! This guide will help you set up and use the app.

---

## Host dashboard (local)

While the host daemon runs on Windows, open **http://127.0.0.1:9080** in your browser to:

- View and copy the **pairing code**
- Monitor capture, relay, and E2EE status
- Change FPS, bitrate, relay, and auto-start settings
- Browse session history and logs

See [HOST-DASHBOARD.md](HOST-DASHBOARD.md) for details.

---

## Quick Start

### 1. Install the Host (Windows PC)

1. Download `nexus-host-daemon.exe` from [Releases](https://github.com/conorgg123/nexus-remote/releases)
2. Run the installer
3. Look for the Nexus Remote icon in your system tray
4. Open http://127.0.0.1:9080 for the pairing code (or use the tray notification)

### 2. Install the Mobile App (Android)

1. Download from [Google Play Store](https://play.google.com/store/apps/details?id=com.nexus.remote)
2. Or install the APK from [Releases](https://github.com/conorgg123/nexus-remote/releases)

### 3. Connect Your Devices

1. On your PC, open http://127.0.0.1:9080 and copy the **pairing code**, or check the system tray notification
2. On your phone, tap "Join Network" → Enter the 6-character code
3. Tap "Connect" - you're done!

---

## Using Remote Sessions

### Starting a Session

1. Tap on any online device from your device list
2. Wait for the connection to establish
3. You're now controlling your PC!

### Touch Controls

| Gesture | Action |
|---------|--------|
| Tap | Left click |
| Long press | Right click |
| Swipe | Move cursor |
| Two-finger swipe | Scroll |
| Pinch | Zoom (pixel-perfect mode) |
| Double tap | Double click |

### Keyboard

Tap the keyboard icon in the toolbar to show the virtual keyboard:

- **Standard Mode**: Function keys, arrows, navigation
- **Developer Mode**: Brackets, operators, special characters
- **Modifier Keys**: Ctrl, Alt, Shift, Win (toggleable)

### Scaling Modes

- **Fit**: Scale to fit screen (default)
- **Fill**: Fill entire screen (may crop)
- **Pixel Perfect**: 1:1 pixels, pan to navigate
- **Readable**: Zoom for better text readability

---

## Settings

### Display
- Theme: Light/Dark/System
- Show Latency: Display connection quality

### Input
- Trackpad Mode: Swipe for relative movement
- Haptic Feedback: Vibrate on actions

### Network
- Auto-Connect: Reconnect to last device on launch
- Target FPS: Adjust for battery/quality balance

---

## Troubleshooting

### Can't find my PC?

1. Ensure both devices are on the same network
2. Check if the host daemon is running (system tray)
3. Verify the pairing code hasn't expired (10 minutes)
4. Try generating a new pairing code

### Connection is slow?

1. Check the latency indicator (top-right during session)
2. Move closer to your WiFi router
3. Reduce target FPS in settings
4. Ensure no VPN is active

### Keyboard not working?

1. Tap the keyboard icon to toggle
2. Check if target window is focused on PC
3. Some elevated/admin windows may block input

### Session disconnects frequently?

1. Check your internet stability
2. Disable battery optimization for the app
3. The app will auto-reconnect up to 10 times

---

## Privacy & Security

- **End-to-End Encryption**: Sessions use Noise XX with pairing-code proof, SAS verification, and host key pinning.
- **No Cloud Required**: Direct P2P connection when possible
- **Local Only**: No data stored on external servers
- **Secure Pairing**: One-time codes expire in 600 seconds / 10 minutes.

---

## Getting Help

- **GitHub Issues**: [Report bugs](https://github.com/conorgg123/nexus-remote/issues)
- **Documentation**: [Full docs](https://github.com/conorgg123/nexus-remote/docs)

---

*Version 1.0.0 | Last Updated: 2025-12-29*
