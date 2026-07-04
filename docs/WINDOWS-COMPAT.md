# Windows Compatibility Testing
## Task 118: Verify Windows 10/11 Compatibility

**Tester:** Dev A  
**Date:** 2025-12-29

---

## Test Matrix

### Windows Versions

| Version | Build | Status | Notes |
|---------|-------|--------|-------|
| Windows 10 21H2 | 19044 | 🔲 Planned | LTS version |
| Windows 10 22H2 | 19045 | 🔲 Planned | Current 10 |
| Windows 11 22H2 | 22621 | 🔲 Planned | |
| Windows 11 23H2 | 22631 | 🔲 Planned | Current 11 |

### Feature Compatibility

| Feature | Win10 21H2 | Win10 22H2 | Win11 22H2 | Win11 23H2 |
|---------|------------|------------|------------|------------|
| DXGI Desktop Duplication | ✅ | ✅ | ✅ | ✅ |
| SendInput API | ✅ | ✅ | ✅ | ✅ |
| DPAPI | ✅ | ✅ | ✅ | ✅ |
| System Tray | ✅ | ✅ | ✅* | ✅* |
| Auto-Start Registry | ✅ | ✅ | ✅ | ✅ |
| WebRTC (webrtc-rs) | ✅ | ✅ | ✅ | ✅ |

*Note: Windows 11 has redesigned system tray, may need UI adjustments

---

## API Availability

### Screen Capture (DXGI)
- **Minimum:** Windows 8+
- **Desktop Duplication API:** Available since DXGI 1.2
- **HDR Support:** Windows 10 1803+ (out of scope for MVP)

### Input Injection
- **SendInput:** Windows 2000+
- **MOUSEEVENTF_VIRTUALDESK:** Windows 2000+
- **UIPI (User Interface Privilege Isolation):** May block input to elevated windows

### Clipboard
- **CF_UNICODETEXT:** Windows NT+
- **Modern clipboard features (history):** Windows 10 1809+ (not used)

### Networking
- **Winsock 2:** Windows 98+
- **Overlapped I/O:** Windows NT+

---

## Known Issues

### Windows 11 Specific
1. **System tray overflow:** Tray icon may be hidden in overflow menu by default
   - Workaround: User can pin icon
   
2. **Redesigned context menus:** Right-click menu styling differs
   - Impact: Visual only, functionality unchanged

3. **Snap Layouts:** May interfere with full-screen capture
   - Status: Not tested

### UAC Considerations
1. Cannot inject input to elevated (admin) windows from non-elevated process
2. Cannot capture secure desktop (login screen, UAC prompt)
3. Workaround: Run daemon as administrator (not recommended for security)

### Antivirus False Positives
- Input injection may trigger behavioral detection
- Screen capture may trigger privacy warnings
- Solution: Code signing and AV vendor submissions

---

## Test Procedures

### Basic Functionality Test
```
1. Install on clean VM
2. Launch daemon
3. Verify system tray icon appears
4. Generate pairing code
5. Check logs for errors
```

### Screen Capture Test
```
1. Open multiple monitors (if available)
2. Verify all monitors enumerated
3. Capture each monitor
4. Verify frame rate target (30 FPS)
5. Check for visual artifacts
```

### Input Injection Test
```
1. Send mouse move events
2. Verify cursor moves
3. Send keyboard events
4. Verify text input works
5. Test modifier keys (Ctrl, Alt, Shift)
```

### Auto-Start Test
```
1. Enable auto-start
2. Verify registry entry created
3. Restart PC
4. Verify daemon starts
5. Disable auto-start
6. Verify registry entry removed
```

---

## Performance Baselines

Automated benchmark guards now run in `apps/host-daemon/tests/benchmarks.rs`.
These are CI regression thresholds, not a substitute for live Windows hardware
measurements.

| Metric | Target / Guard | Automated Status | Win10 | Win11 |
|--------|----------------|------------------|-------|-------|
| Noise XX handshake | avg < 50ms | Covered by `bench_noise_handshake` | Pending live host | Pending live host |
| Noise encryption throughput | p95 < 1ms per KiB bucket | Covered by `bench_encryption_throughput` | Pending live host | Pending live host |
| Keypair generation | avg < 1ms | Covered by `bench_keypair_generation` | Pending live host | Pending live host |
| Local network RTT | < 50ms | Covered by `test_local_network_latency_target` | Pending live host | Pending live host |
| Internet RTT | < 150ms | Covered by `test_internet_latency_target` | Pending live host | Pending live host |
| Startup time | < 2s | Manual hardware measurement required | Pending | Pending |
| Memory usage | < 100MB | Manual hardware measurement required | Pending | Pending |
| CPU (idle) | < 1% | Manual hardware measurement required | Pending | Pending |
| CPU (streaming) | < 15% | Manual hardware measurement required | Pending | Pending |
| Frame latency | < 16ms encode budget | Manual hardware measurement required | Pending | Pending |

---

## Sign-off

| Tester | Version | Date | Status |
|--------|---------|------|--------|
| Dev A | Windows 10 22H2 | Pending | 🔲 |
| Dev A | Windows 11 23H2 | Pending | 🔲 |

---

*Last Updated: 2025-12-29*
