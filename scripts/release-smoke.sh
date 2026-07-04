#!/usr/bin/env bash
set -euo pipefail

scripts/verify-security-invariants.sh
scripts/verify-claims.sh
scripts/connectivity-matrix.sh >/tmp/nexus-connectivity-matrix.jsonl
bash -n scripts/package-host.sh
bash -n scripts/sign-host.sh
echo "release smoke ok"
