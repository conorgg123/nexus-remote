#!/usr/bin/env bash
# Stop the Nexus Remote macOS stack started by mac-up.sh.
set -uo pipefail
RUN=/tmp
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
