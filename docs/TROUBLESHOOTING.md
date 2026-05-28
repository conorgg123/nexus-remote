# Troubleshooting Guide
## Task 132: Common Issues and Solutions

---

## Connection Issues

### "Device not found" when entering pairing code

**Cause**: The pairing code has expired or was entered incorrectly.

**Solutions**:
1. Generate a new pairing code on the host PC (restart daemon or open http://127.0.0.1:9080)
2. Ensure the code is entered in UPPERCASE
3. Check that both devices are on the same network
4. Verify the rendezvous server is reachable

### "Connection timeout" error

**Cause**: Network issues preventing connection.

**Solutions**:
1. Check your internet connection
2. Disable VPN if active
3. Ensure firewall allows Nexus Remote
4. Try switching between WiFi and mobile data

### Session keeps disconnecting

**Cause**: Unstable network or battery optimization.

**Solutions**:
1. Disable battery optimization for the app
2. Stay within WiFi range
3. Close bandwidth-intensive apps
4. Enable "Keep WiFi on during sleep"

---

## Performance Issues

### High latency (>100ms)

**Cause**: Network congestion or distance from router.

**Solutions**:
1. Move closer to your WiFi access point
2. Use 5GHz WiFi instead of 2.4GHz
3. Reduce target FPS in settings (60→30)
4. Close other streaming apps

### Choppy video

**Cause**: Insufficient bandwidth or CPU.

**Solutions**:
1. Reduce quality settings
2. Close other applications on host PC
3. Ensure host has adequate GPU
4. Check if hardware encoding is available

### Input lag

**Cause**: Network latency or processing delay.

**Solutions**:
1. Use P2P mode (better than relay)
2. Disable unnecessary visual effects on host
3. Use wired internet on host PC
4. Enable "Low Latency Mode" if available

---

## Host Daemon Issues

### Dashboard not loading (http://127.0.0.1:9080)

**Cause**: Host daemon not running, or port 9080 blocked.

**Solutions**:
1. Confirm `nexus-host-daemon.exe` is running (Task Manager)
2. Check logs in the dashboard **Logs** tab after starting the daemon
3. Ensure nothing else is bound to port 9080: `netstat -ano | findstr :9080`
4. Restart the daemon: `cargo run` from `apps/host-daemon`

The dashboard is **localhost-only** — it is not reachable from other devices on your network.

### Pairing code not visible

**Solutions**:
1. Open http://127.0.0.1:9080 and copy the code from the **Host Daemon** page
2. Check the system tray notification when the daemon starts
3. Verify rendezvous server is running (see **Network** → Infrastructure probe)
4. If registration failed, set `NEXUS_RENDEZVOUS_URL` to your rendezvous URL and restart

### Port 18080 already in use (rendezvous)

**Cause**: Another service uses Nexus's default rendezvous port 18080.

**Solutions**:
1. Run rendezvous on an alternate port: `$env:PORT="28080"; go run .`
2. Point the host at it: `$env:NEXUS_RENDEZVOUS_URL="http://127.0.0.1:28080"`
3. See [DEV-SETUP.md](DEV-SETUP.md) and [HOST-DASHBOARD.md](HOST-DASHBOARD.md)

### Daemon not starting

**Cause**: Missing dependencies or conflicts.

**Solutions**:
1. Run as administrator once
2. Check Windows Event Viewer for errors
3. Reinstall Visual C++ Redistributable
4. Verify .NET Framework is installed

### System tray icon missing

**Cause**: Icon overflow or startup failure.

**Solutions**:
1. Click the ^ arrow in system tray
2. Drag icon to visible area
3. Check Task Manager for running process
4. Restart the daemon

### "Access denied" for screen capture

**Cause**: Insufficient permissions.

**Solutions**:
1. Run daemon as administrator
2. Grant screen recording permission
3. Disable "Privacy Screen" applications
4. Check antivirus isn't blocking

---

## Mobile App Issues

### App crashes on launch

**Cause**: Corrupted data or incompatibility.

**Solutions**:
1. Clear app cache and data
2. Uninstall and reinstall
3. Check for app updates
4. Verify Android version is 6.0+

### QR scanner not working

**Cause**: Camera permission denied.

**Solutions**:
1. Grant camera permission in settings
2. Restart the app
3. Check camera works in other apps
4. Use manual code entry instead

### Keyboard not appearing

**Cause**: UI state issue.

**Solutions**:
1. Tap keyboard icon in toolbar
2. Rotate device to refresh
3. Reconnect to session
4. Restart the app

---

## Security Issues

### "Handshake failed" error

**Cause**: Cryptographic key mismatch.

**Solutions**:
1. Re-pair the devices (new code)
2. Clear app data on mobile
3. Reset keys on host (delete keypair.dpapi)
4. Ensure clocks are synchronized

### "Invalid token" from relay

**Cause**: Authentication expired.

**Solutions**:
1. Disconnect and reconnect
2. Check system time is correct
3. Clear cached credentials
4. Restart both apps

---

## Platform-Specific

### Windows 11 tray icon hidden

Windows 11 hides new tray icons by default.

**Solution**:
1. Click ^ in system tray
2. Find Nexus Remote icon
3. Drag to visible tray area
4. Or: Settings → Taskbar → Other system tray icons

### Android 12+ background restrictions

Android 12 limits background activity.

**Solution**:
1. Settings → Apps → Nexus Remote
2. Battery → Unrestricted
3. Allow background activity
4. Disable battery optimization

---

## Getting More Help

If these solutions don't work:

1. **Collect logs**: Enable debug logging in settings
2. **Check GitHub**: [Known Issues](https://github.com/conorgg123/nexus-remote/issues)
3. **Report bug**: Include device info, Android version, steps to reproduce

---

*Last Updated: 2026-05-24*
