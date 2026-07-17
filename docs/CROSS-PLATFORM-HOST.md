# Cross-Platform Host

Nexus Host supports Windows, macOS, and Linux host builds through platform backends for capture, input, tray, and auto-start.

## macOS

Capture backend:

- Preferred: ScreenCaptureKit on macOS 12.3+
- Fallback adapter: CGDisplayStream-compatible capture through the existing Rust capture adapter
- Multi-display: CoreGraphics display enumeration with Retina scale mapping

Required permissions:

- Screen Recording: System Settings > Privacy & Security > Screen & System Audio Recording
- Accessibility: System Settings > Privacy & Security > Accessibility

Input backend:

- Mouse, keyboard, and scroll use CGEvent-compatible primitives
- Clipboard uses NSPasteboard-compatible `pbcopy`/`pbpaste`

Auto-start:

- Per-user launch agent in `~/Library/LaunchAgents`

Packages:

- `scripts/package-host.sh` produces `.pkg` and `.dmg` on macOS when Apple tooling is installed.

## Linux

Capture backend:

- Wayland: PipeWire through xdg-desktop-portal
- X11: XSHM/X11 fallback

Required permissions:

- Wayland desktops show a portal screen-share prompt. Allow Nexus Host.
- X11 capture requires the session `DISPLAY`.

Input backend:

- Preferred: `ydotool` using uinput for Wayland-friendly input
- Fallback: `xdotool` using XTest on X11
- Clipboard: `wl-copy`/`wl-paste`, then `xclip`

Auto-start:

- Per-user systemd service in `$XDG_CONFIG_HOME/systemd/user` or `~/.config/systemd/user`

Packages:

- `scripts/package-host.sh` produces a `.deb`, AppImage launcher, and Flatpak manifest on Linux when packaging tools are installed.

## CI

`.github/workflows/ci.yml` includes a host matrix for:

- `windows-latest`
- `macos-latest`
- `ubuntu-latest`

Each host job runs formatting, tests, clippy, release build, and packaging.
