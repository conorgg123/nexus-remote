#!/usr/bin/env bash
# Nexus Remote — one-command macOS host stack: rendezvous + relay/TURN + host-daemon.
# Native binaries (no Docker). Detached + logged + health-checked so the stack
# does NOT silently die (the #1 cause of session churn was rendezvous being down).
#
# Usage:   ./scripts/mac-up.sh
# Stop:    ./scripts/mac-down.sh
# Logs:    /tmp/nexus-{rendezvous,relay,host}.log
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# --- config ---
detect_lan_ip() {
  local ip
  # Physical iPhones are on Wi-Fi; prefer en1 when active/reachable.
  ip="$(ipconfig getifaddr en1 2>/dev/null || true)"
  if [[ -n "$ip" ]]; then
    echo "$ip"
    return
  fi
  ip="$(ipconfig getifaddr en0 2>/dev/null || true)"
  if [[ -n "$ip" ]]; then
    echo "$ip"
    return
  fi
  echo 127.0.0.1
}
LAN_IP="${LAN_IP:-$(detect_lan_ip)}"
RENDEZVOUS_PORT="${RENDEZVOUS_PORT:-18080}"
RELAY_PORT="${RELAY_PORT:-18081}"
TURN_SECRET="${NEXUS_TURN_SECRET:-dev-secret-change-me}"
VIDEO_CODEC="${NEXUS_VIDEO_CODEC:-h264}"
GPU_PERFORMANCE_MODE="${NEXUS_GPU_PERFORMANCE_MODE:-1}"
ENCODER_SCALES_INPUT="${NEXUS_ENCODER_SCALES_INPUT:-1}"
VIDEOTOOLBOX_SCALE="${NEXUS_VIDEOTOOLBOX_SCALE:-1}"
DASH="http://127.0.0.1:9080"
RUN=/tmp
HOST_APP="$ROOT/dist/Nexus Host.app"
HOST_APP_BIN="$HOST_APP/Contents/MacOS/nexus-host-daemon"
export PATH="$HOME/.cargo/bin:$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"

echo "Nexus Remote — macOS stack"
echo "=========================="
echo "LAN_IP=$LAN_IP  rendezvous:$RENDEZVOUS_PORT  relay/TURN:$RELAY_PORT(+3478)  video:$VIDEO_CODEC  gpu_perf:$GPU_PERFORMANCE_MODE  encoder_scale:$ENCODER_SCALES_INPUT  vt_scale:$VIDEOTOOLBOX_SCALE"

port_up() { lsof -nP -iTCP:"$1" -sTCP:LISTEN >/dev/null 2>&1; }
start() { # name cmd... (logs to /tmp/nexus-<name>.log, pid to .pid)
  local name="$1"; shift
  local pidf="$RUN/nexus-$name.pid"
  local logf="$RUN/nexus-$name.log"
  if [[ -f "$pidf" ]]; then
    local old_pid
    old_pid="$(cat "$pidf")"
    if kill -0 "$old_pid" 2>/dev/null; then
      echo "  $name already running (pid $old_pid)"
      return
    fi
    rm -f "$pidf"
  fi
  : >"$logf"
  nohup "$@" >"$logf" 2>&1 < /dev/null &
  local pid=$!
  echo "$pid" >"$pidf"
  disown "$pid" 2>/dev/null || true
  sleep 0.3
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "  ERROR $name exited immediately; last log lines:"
    tail -20 "$logf" || true
    rm -f "$pidf"
    return 1
  fi
  echo "  $name started (pid $pid) -> $logf"
}

start_launchd() {
  local name="$1"; shift
  local label="com.nexus.$name"
  local logf="$RUN/nexus-$name.log"
  local errf="$RUN/nexus-$name.err"
  launchctl remove "$label" >/dev/null 2>&1 || true
  : >"$logf"
  : >"$errf"
  launchctl submit -l "$label" -o "$logf" -e "$errf" -- /usr/bin/env "$@"
  sleep 0.5
  launchctl list "$label" >/dev/null 2>&1 || {
    echo "  ERROR $name launchd job missing; last log lines:"
    tail -20 "$logf" "$errf" 2>/dev/null || true
    return 1
  }
  launchctl list "$label" | awk 'NR == 1 {print $1}' >"$RUN/nexus-$name.pid" 2>/dev/null || true
  echo "  $name launchd job started -> $logf"
}

install_runtime_binary() {
  local name="$1"
  local src="$2"
  local dst="$RUN/nexus-$name-bin"
  cp "$src" "$dst"
  chmod 755 "$dst"
  echo "$dst"
}

set_host_env() {
  launchctl setenv PATH "$HOME/.cargo/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
  launchctl setenv NEXUS_RENDEZVOUS_URL "http://$LAN_IP:$RENDEZVOUS_PORT"
  launchctl setenv NEXUS_RELAY_URL "http://$LAN_IP:$RELAY_PORT"
  launchctl setenv NEXUS_VIDEO_CODEC "$VIDEO_CODEC"
  launchctl setenv NEXUS_GPU_PERFORMANCE_MODE "$GPU_PERFORMANCE_MODE"
  launchctl setenv NEXUS_ENCODER_SCALES_INPUT "$ENCODER_SCALES_INPUT"
  launchctl setenv NEXUS_VIDEOTOOLBOX_SCALE "$VIDEOTOOLBOX_SCALE"
  launchctl setenv NEXUS_VIDEOTOOLBOX_ALLOW_SW "${NEXUS_VIDEOTOOLBOX_ALLOW_SW:-0}"
  launchctl setenv NEXUS_LOG_DIR "$RUN/nexus-host-daemon-logs"
  launchctl setenv RUST_LOG "${NEXUS_HOST_RUST_LOG:-nexus_host_daemon=debug,webrtc=warn,webrtc_ice=warn}"
}

stop_host_if_running() {
  local pids
  pids="$(lsof -tiTCP:9080 -sTCP:LISTEN 2>/dev/null || true)"
  if [[ -n "$pids" ]]; then
    echo "  restarting host dashboard 9080 for current LAN env"
    kill $pids 2>/dev/null || true
    for _ in {1..20}; do
      port_up 9080 || return 0
      sleep 0.2
    done
  fi
}

launch_host_app() {
  set_host_env
  start_launchd host "$HOST_APP_BIN"
  for _ in {1..60}; do
    if port_up 9080; then
      pgrep -f "$HOST_APP_BIN" | head -1 >"$RUN/nexus-host.pid" || true
      echo "  host app started -> $HOST_APP"
      return 0
    fi
    sleep 0.5
  done
  echo "  ERROR host app did not expose dashboard 9080"
  return 1
}

# --- build ---
echo "==> Building servers (go) ..."
( cd servers/rendezvous && go build -o rendezvous . )
( cd servers/relay && go build -o relay . )
echo "==> Building host (cargo, debug) ..."
( cd apps/host-daemon && cargo build 2>&1 | tail -1 )

# --- rendezvous ---
echo "==> rendezvous"
RENDEZVOUS_BIN="$(install_runtime_binary rendezvous "$ROOT/servers/rendezvous/rendezvous")"
start_launchd rendezvous PORT="$RENDEZVOUS_PORT" "$RENDEZVOUS_BIN"

# --- relay + TURN ---
echo "==> relay + TURN"
RELAY_BIN="$(install_runtime_binary relay "$ROOT/servers/relay/relay")"
start_launchd relay PORT="$RELAY_PORT" NEXUS_PUBLIC_IP="$LAN_IP" NEXUS_TURN_SECRET="$TURN_SECRET" "$RELAY_BIN"

# --- wait for servers ---
for i in {1..20}; do
  if curl -sf -m2 "http://127.0.0.1:$RENDEZVOUS_PORT/health" >/dev/null 2>&1; then break; fi
  sleep 0.5
done
curl -sf -m2 "http://127.0.0.1:$RENDEZVOUS_PORT/health" >/dev/null && echo "  rendezvous health OK" || echo "  WARN rendezvous not healthy"
curl -sf -m2 -X POST "http://127.0.0.1:$RELAY_PORT/api/v1/relay/token" \
  -H 'Content-Type: application/json' -d '{"device_id":"healthcheck"}' >/dev/null \
  && echo "  relay/TURN token OK" || echo "  WARN relay token failed"

# --- host daemon (skip if already running on dashboard 9080) ---
echo "==> host-daemon"
set_host_env
stop_host_if_running
if [[ -x "$HOST_APP_BIN" ]]; then
  launch_host_app
else
  ( export RUST_LOG="${RUST_LOG:-nexus_host_daemon=info,webrtc=warn}" \
           NEXUS_RENDEZVOUS_URL="http://$LAN_IP:$RENDEZVOUS_PORT" \
           NEXUS_RELAY_URL="http://$LAN_IP:$RELAY_PORT"
    start host "$ROOT/apps/host-daemon/target/debug/nexus-host-daemon" )
fi

# --- pairing code ---
echo "==> waiting for host signaling + pairing code ..."
for i in {1..30}; do
  CODE="$(curl -sf -m2 "$DASH/api/status" 2>/dev/null | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d.get("pairing_code","")) if d.get("signaling_connected") else None' 2>/dev/null || true)"
  [[ -n "${CODE:-}" ]] && break; sleep 1
done
# --- screen-recording permission check (the #1 black-video cause) ---
CAPTURE_BAD="$(curl -sf -m2 "$DASH/api/status" 2>/dev/null | python3 -c 'import sys,json
d=json.load(sys.stdin)
messages=" ".join(l.get("message","").lower() for l in d.get("logs",[]))
bad=(not d.get("capture_ready", False)) or "host_error" in messages or "cannot capture" in messages or "open macos capturer" in messages
print("1" if bad else "0")' 2>/dev/null || echo 0)"
if [[ "${CAPTURE_BAD:-0}" != "0" ]]; then
  echo ""
  echo "⚠️  HOST CANNOT CAPTURE THE SCREEN → video will be BLACK until you grant macOS"
  echo "    permissions to 'Nexus Host' (one-time, needs your password):"
  echo "      1. Screen Recording → enable Nexus Host   (fixes black video)"
  echo "      2. Accessibility    → enable Nexus Host   (iPhone mouse/keyboard control)"
  echo "    App: $ROOT/dist/Nexus Host.app"
  echo "    Opening both Settings panes…"
  open "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture" 2>/dev/null || true
  open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility" 2>/dev/null || true
  open -R "$ROOT/dist/Nexus Host.app" 2>/dev/null || true
  echo "    After granting, re-launch:  ./scripts/mac-down.sh && ./scripts/mac-up.sh"
fi

echo ""
echo "================ READY ================"
echo "  Dashboard:    $DASH"
echo "  Pairing code: ${CODE:-<open dashboard>}"
echo "  iPhone defines: RENDEZVOUS_URL=http://$LAN_IP:$RENDEZVOUS_PORT"
echo "                  SIGNALING_URL=ws://$LAN_IP:$RENDEZVOUS_PORT/api/v1/signaling"
echo "                  RELAY_URL=http://$LAN_IP:$RELAY_PORT"
echo "  (simulator shares the Mac network → 127.0.0.1 also works)"
echo "======================================="
