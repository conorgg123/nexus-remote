# iOS Build Guide (Mac)

Use this guide after pushing the repo to GitHub and cloning on a Mac to finish and run the Nexus Remote iOS client.

The Flutter app in `apps/mobile` is shared with Android. The iOS Xcode project is already in the repo (`apps/mobile/ios/`).

---

## What you need on the Mac

| Tool | Version | Install |
|------|---------|---------|
| macOS | 13+ (Ventura or later) | — |
| Xcode | 15+ | Mac App Store |
| Xcode Command Line Tools | Latest | `xcode-select --install` |
| Flutter | 3.16+ | [flutter.dev/docs/get-started/install/macos](https://docs.flutter.dev/get-started/install/macos) |
| CocoaPods | 1.14+ | `sudo gem install cocoapods` |
| Git | Latest | Xcode CLT or Homebrew |

Optional for device testing:

- Apple Developer account (free account works for your own device for 7 days; paid account for TestFlight/App Store)

---

## 1. Push from Windows, clone on Mac

On your Windows machine:

```powershell
git add .
git commit -m "Your message"
git push origin main
```

On the Mac:

```bash
git clone https://github.com/conorgg123/nexus-remote.git
cd nexus-remote
```

Use your fork URL if different.

---

## 2. Install Flutter (Mac)

```bash
# Example with Homebrew
brew install --cask flutter

# Or manual: download stable zip from flutter.dev, unzip, add to PATH
export PATH="$PATH:$HOME/development/flutter/bin"

flutter doctor
```

Fix anything `flutter doctor` flags (Xcode license, CocoaPods, etc.):

```bash
sudo xcodebuild -license accept
flutter doctor --android-licenses   # skip if iOS-only
```

---

## 3. Bootstrap the iOS project

From the repo root:

```bash
chmod +x scripts/setup-ios.sh
./scripts/setup-ios.sh
```

This script:

1. Runs `flutter pub get` in `apps/mobile`
2. Regenerates iOS platform files with `flutter create --platforms=ios --org com.nexus .`
3. Runs `pod install` in `apps/mobile/ios`

If `pod install` fails, try:

```bash
cd apps/mobile/ios
pod repo update
pod install
```

---

## 4. Open in Xcode and set signing

```bash
open apps/mobile/ios/Runner.xcworkspace
```

**Always open `.xcworkspace`, not `.xcodeproj`.**

In Xcode:

1. Select **Runner** in the project navigator
2. Select the **Runner** target → **Signing & Capabilities**
3. Check **Automatically manage signing**
4. Choose your **Team** (Apple ID)
5. Confirm bundle identifier: `com.nexus.remote` (change in Xcode if it conflicts with another app you own)

For a physical iPhone:

1. Connect the device via USB
2. Trust the computer on the phone
3. Select your iPhone as the run destination in Xcode

---

## 5. Run on simulator or device

### Simulator (no Apple Developer account required)

```bash
cd apps/mobile
open -a Simulator
flutter devices
flutter run -d ios \
  --dart-define=RENDEZVOUS_URL=http://YOUR_WINDOWS_PC_LAN_IP:8080 \
  --dart-define=RELAY_URL=http://YOUR_WINDOWS_PC_LAN_IP:8081
```

Replace `YOUR_WINDOWS_PC_LAN_IP` with the IP shown on the host dashboard (e.g. `192.168.1.45`).

If port 8080 is in use on Windows, use `18080` / `18081` and match the host env vars (`NEXUS_RENDEZVOUS_URL`, `NEXUS_RELAY_URL`).

### Physical iPhone

Same command with `-d <device-id>` from `flutter devices`.

First run may require: **Settings → General → VPN & Device Management** → trust your developer certificate.

---

## 6. Connect to your Windows host

Both machines must reach the same rendezvous server.

**On Windows (host + servers):**

```powershell
# Terminal 1 — rendezvous
cd servers/rendezvous
$env:PORT="8080"; go run .

# Terminal 2 — relay
cd servers/relay
$env:PORT="8081"; go run .

# Terminal 3 — host daemon
cd apps/host-daemon
$env:NEXUS_RENDEZVOUS_URL="http://127.0.0.1:8080"
$env:NEXUS_RELAY_URL="http://127.0.0.1:8081"
cargo run
```

Open **http://127.0.0.1:9080** on the PC and copy the pairing code.

**On Mac/iPhone:** Nexus Remote → **Join Network** → enter the 6-character code → **Connect**.

For simulator testing against a PC on the same Wi‑Fi, the rendezvous URL must use the PC’s **LAN IP**, not `127.0.0.1`, because the simulator runs on the Mac.

---

## 7. Release build (no App Store yet)

```bash
cd apps/mobile
flutter build ios --release --no-codesign \
  --dart-define=RENDEZVOUS_URL=https://your-rendezvous.example.com
```

For App Store / TestFlight:

1. Set version in `apps/mobile/pubspec.yaml`
2. Archive in Xcode: **Product → Archive**
3. Upload via **Organizer → Distribute App**

CI already builds iOS unsigned on GitHub Actions (`.github/workflows/ci.yml`, job `flutter-build-ios`).

---

## iOS-specific features already wired

| Feature | Package / file |
|---------|----------------|
| Face ID / Touch ID app lock | `local_auth`, `widgets/app_lock_gate.dart` |
| Camera (QR pairing) | `mobile_scanner`, `Info.plist` camera usage |
| Local network (rendezvous) | `NSLocalNetworkUsageDescription`, ATS local networking |
| WebRTC sessions | `flutter_webrtc` |

Permissions are declared in `apps/mobile/ios/Runner/Info.plist`.

---

## Troubleshooting (Mac)

### `Generated.xcconfig` must exist

```bash
cd apps/mobile && flutter pub get
```

### CocoaPods / M1/M2 Mac

```bash
sudo gem install ffi
cd apps/mobile/ios && pod install
```

### Signing errors

- Use a unique bundle ID under your team
- Enable automatic signing in Xcode
- For CI: `--no-codesign` (already used in GitHub Actions)

### Cannot reach Windows host from iPhone

- Use LAN IP, not `localhost`
- Allow Go servers through Windows Firewall (ports 8080, 8081)
- Phone and PC on same Wi‑Fi; disable VPN if needed

### `flutter_webrtc` build issues

```bash
cd apps/mobile
flutter clean
flutter pub get
cd ios && pod deintegrate && pod install
```

---

## Suggested next steps on Mac

1. Run `./scripts/setup-ios.sh` and fix any `flutter doctor` issues
2. Test pairing + session against your Windows host on LAN
3. Tune UI on iPhone screen sizes (`apps/mobile/lib/`)
4. Configure production rendezvous URLs via `--dart-define`
5. Set up TestFlight when ready for beta testers

---

## Related docs

- [DEV-SETUP.md](DEV-SETUP.md) — full stack dev environment
- [USER-GUIDE.md](USER-GUIDE.md) — pairing and usage
- [HOST-DASHBOARD.md](HOST-DASHBOARD.md) — Windows host dashboard at `:9080`
- [TROUBLESHOOTING.md](TROUBLESHOOTING.md) — connection issues
