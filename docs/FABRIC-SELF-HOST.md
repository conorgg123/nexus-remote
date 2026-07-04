# Nexus Fabric Self-Host

Run the private device mesh stack:

```bash
docker compose -f docker-compose.fabric.yml up --build
```

Endpoints:

- Rendezvous: `:18080`
- Relay/TURN: `:18081` / UDP `:3478`
- Fabric roster: `:18082`

Fabric enrolls long-term device public keys, returns a signed roster, and supports revocation.
