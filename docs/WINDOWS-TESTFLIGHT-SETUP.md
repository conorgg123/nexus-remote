# Windows TestFlight Setup

This setup is for the Nexus Remote TestFlight app.

The TestFlight build uses the Nexus protocol:

```text
RENDEZVOUS_URL=http://69.1.215.129:18080
RELAY_URL=http://69.1.215.129:18081
TURN=69.1.215.129:3478 tcp/udp
```

RustDesk `hbbs`/`hbbr` can keep running, but they are not the Nexus rendezvous,
signaling, or TURN endpoints used by this app.

## One-Time Windows Setup

Run PowerShell as Administrator from the repo root:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\scripts\start-windows-for-ios.ps1 -SkipDocker -PublicIp 69.1.215.129
```

Leave the opened PowerShell windows running:

- Rendezvous: `:18080`
- Relay HTTP: `:18081`
- TURN: `:3478` TCP/UDP
- Host dashboard: `http://127.0.0.1:9080`

## Firewall / VPS Ports

These ports must be reachable from the iPhone:

```text
TCP 18080
TCP 18081
TCP 3478
UDP 3478
```

Verify from another machine:

```powershell
Invoke-WebRequest http://69.1.215.129:18080/health -UseBasicParsing
Invoke-WebRequest http://69.1.215.129:18081/health -UseBasicParsing
```

The TestFlight app cannot pair until both health checks pass.

## Pairing

After the script starts the host daemon, open:

```text
http://127.0.0.1:9080
```

Use the fresh pairing code shown there in the iPhone app. Codes expire.
