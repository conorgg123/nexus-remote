#!/usr/bin/env bash
# Initialize git submodules (RustDesk vendor reference)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ ! -d .git ]]; then
  echo "No .git — cloning RustDesk directly into vendor/rustdesk..."
  rm -rf vendor/rustdesk
  git clone --depth 1 https://github.com/rustdesk/rustdesk.git vendor/rustdesk
  exit 0
fi

echo "==> git submodule update --init --depth 1"
git submodule update --init --depth 1 vendor/rustdesk
echo "vendor/rustdesk @ $(git -C vendor/rustdesk rev-parse --short HEAD)"
