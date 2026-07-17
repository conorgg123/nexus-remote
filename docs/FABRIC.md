# Nexus Fabric

Fabric is self-hostable device mesh for owned devices:

- `servers/fabric` enrolls long-term device public keys into account rosters.
- Rosters are Ed25519-signed by coordinator.
- Revocation removes device from signed roster immediately.
- Session path selection remains direct STUN first, then TURN relay fallback.

Local stack:

```bash
docker compose -f docker-compose.dev.yml up --build rendezvous relay fabric
```

Endpoints:

- `POST /api/v1/fabric/enroll`
- `POST /api/v1/fabric/revoke`
- `GET /api/v1/fabric/roster/{account_id}`
- `GET /api/v1/fabric/public-key`

Fresh VPS path:

1. Set `NEXUS_SIGNALING_SECRET`, `NEXUS_TURN_SECRET`, `NEXUS_PUBLIC_IP`, `NEXUS_ALLOWED_ORIGINS`.
2. Run `docker compose -f docker-compose.prod.yml up -d`.
3. Point mobile/server settings at rendezvous, relay, and fabric host.
