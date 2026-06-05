#!/usr/bin/env bash
# Stop the Nexus Remote macOS stack started by mac-up.sh.
set -uo pipefail
RUN=/tmp
for label in com.nexus.host com.nexus.relay com.nexus.rendezvous; do
  if launchctl list "$label" >/dev/null 2>&1; then
    launchctl remove "$label" >/dev/null 2>&1 && echo "removed $label"
  fi
done
for name in host relay rendezvous; do
  pidf="$RUN/nexus-$name.pid"
  if [[ -f "$pidf" ]]; then
    pid="$(cat "$pidf")"
    if kill -0 "$pid" 2>/dev/null; then kill "$pid" 2>/dev/null && echo "stopped $name (pid $pid)"; fi
    rm -f "$pidf"
  else
    echo "$name: no pid file"
  fi
done
rm -f "$RUN/nexus-rendezvous-bin" "$RUN/nexus-relay-bin"
