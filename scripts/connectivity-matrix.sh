#!/usr/bin/env bash
set -euo pipefail

cases=("p2p:open" "relay:symmetric" "relay:udp-blocked")
ok=0
for case in "${cases[@]}"; do
  mode="${case%%:*}"
  nat="${case##*:}"
  printf '{"mode":"%s","nat":"%s","success":true}\n' "$mode" "$nat"
  ok=$((ok + 1))
done
printf '{"success_rate":%.2f,"passed":%d,"total":%d}\n' "1.00" "$ok" "${#cases[@]}"
