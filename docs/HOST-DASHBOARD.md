# Host Daemon Web Dashboard

The Windows host daemon serves a local web dashboard for monitoring and configuration.

## Access

| Item | Value |
|------|--------|
| URL | http://127.0.0.1:9080 |
| Bind address | localhost only (not exposed to LAN) |
| Started when | `cargo run` / `nexus-host-daemon.exe` is running |

## Sidebar pages

| Page | Functionality |
|------|----------------|
| **Host Daemon** | Overview, pairing code (copy), status tiles, recent sessions preview |
| **Security** | Key fingerprint, public key preview, encryption details, demo mode indicator |
| **Network** | Rendezvous / relay / signaling URLs, STUN status, infrastructure probe |
| **Sessions** | Full list of active and recent mobile sessions |
| **Logs** | Filterable activity log (info / warnings) |
| **Settings** | Target FPS, bitrate, relay fallback, require pairing, auto-start on boot — persisted to `config.toml` |
| **Updates** | Installed vs latest version (GitHub Releases) |

## API

| Method | Path | Description |
|--------|------|-------------|
| GET | `/` | Dashboard HTML |
| GET | `/api/status` | Full daemon snapshot (JSON) |
| GET | `/api/infra` | Probe rendezvous + relay health |
| POST | `/api/updates/check` | Check GitHub Releases for a newer host version |
| POST | `/api/settings` | Update settings (see below) |

### POST `/api/settings` body

```json
{
  "target_fps": 60,
  "max_bitrate_kbps": 8000,
  "enable_relay": true,
  "require_pairing": true,
  "auto_start": false
}
```

All fields are optional. Settings are saved to the host config file and auto-start changes the Windows Run registry key.

## Environment variables

Override rendezvous/relay URLs (take precedence over saved config):

```powershell
$env:NEXUS_RENDEZVOUS_URL = "http://127.0.0.1:18080"
$env:NEXUS_RELAY_URL = "http://127.0.0.1:18081"
cargo run
```

The dashboard HTML is compiled into the host binary. After updating dashboard code, **restart the host daemon** (`cargo run`) and hard-refresh the browser (Ctrl+Shift+R).

Sidebar URLs use hash routes (`#security`, `#network`, etc.) so navigation works even if the page is bookmarked.

## Port conflicts

- **9080** — dashboard (change requires code edit in `dashboard.rs`)
- **8080** — default rendezvous; often occupied on Windows. Use `$env:PORT="18080"` when running the Go rendezvous server locally.

## Related docs

- [DEV-SETUP.md](DEV-SETUP.md) — full dev environment
- [5-TECH-ARCHITECTURE.md](5-TECH-ARCHITECTURE.md) — connection flow
- [USER-GUIDE.md](USER-GUIDE.md) — end-user pairing instructions
