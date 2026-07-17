# Connectivity / Relay

Phase 2 connectivity uses:

- Rendezvous HTTP/WebSocket API on `18080`.
- Relay HTTP token API on `18081`.
- Embedded Pion TURN on `3478/tcp` and `3478/udp`.
- Time-limited TURN REST credentials:
  `username = expiry:deviceId`,
  `credential = base64(HMAC-SHA1(NEXUS_TURN_SECRET, username))`.
- Signed signaling tokens:
  host token from `/devices/register`,
  mobile token from `/devices/lookup/{code}?client_id=...`.

## Production Env

```bash
export NEXUS_ENV=production
export NEXUS_PUBLIC_IP=<public-ip-or-dns>
export NEXUS_TURN_SECRET=<long-random-secret>
export NEXUS_SIGNALING_SECRET=<long-random-secret>
export NEXUS_ALLOWED_ORIGINS=https://app.example.com,https://dashboard.example.com
export NEXUS_RENDEZVOUS_STORE=/data/rendezvous.json
```

Open firewall:

- `18080/tcp` rendezvous API, or terminate TLS at reverse proxy and forward to it.
- `18081/tcp` relay token API.
- `3478/udp` and `3478/tcp` TURN.
- Optional `5349/tcp` if a TLS-terminating TURN proxy is added.

Rendezvous supports direct TLS when `NEXUS_TLS_CERT_FILE` and
`NEXUS_TLS_KEY_FILE` are set. Otherwise production deployments must put a TLS
reverse proxy in front of rendezvous and allow only expected origins.

## Verify

```bash
scripts/connectivity-ci.sh
```

This runs Docker loopback, relay/rendezvous Go tests and vet, host NAT
classification tests, and mobile relay ICE config tests.
