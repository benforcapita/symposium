#!/usr/bin/env bash
#
# dev.sh — Run Symposium in dev mode with hot-reload
#
# Spins up three services:
#   1. Rust board server  — rebuilt & restarted on backend changes (cargo-watch)
#   2. Vite dev server    — hot module replacement for React frontend changes
#   3. Electron app       — loads the Vite URL instead of spawning its own binary
#
# The Vite server proxies /api/* requests to the Rust server so the frontend
# gets live data without CORS issues.  The Electron app detects SYMPOSIUM_DEV_URL
# and skips its own binary-spawn + welcome-screen flow, jumping straight into
# the board at the Vite URL.
#
# Prerequisites:
#   cargo install cargo-watch
#   cd frontend/board && npm install   (or this script will run it for you)
#
# Usage:
#   ./scripts/dev.sh                  # defaults (board :7349, vite :5173)
#   BOARD_PORT=8080 ./scripts/dev.sh   # custom board port
#   VITE_PORT=3000 ./scripts/dev.sh    # custom Vite port
#
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BOARD_PORT="${BOARD_PORT:-7349}"
VITE_PORT="${VITE_PORT:-5173}"

# Unique temp dir so concurrent dev runs don't clobber each other.
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/symposium-dev.XXXXXX")"

cleanup() {
  echo ""
  echo ">> Shutting down..."
  # Kill the process group (Rust server, Vite, Electron)
  kill -- -$$ 2>/dev/null || true
  rm -rf "$TMP_DIR"
  exit 0
}
trap cleanup SIGINT SIGTERM

echo "=== Symposium dev mode ==="
echo "   Board API : http://127.0.0.1:$BOARD_PORT"
echo "   Vite HMR  : http://127.0.0.1:$VITE_PORT"
echo ""

# ---- 0. Prerequisites ----
if ! command -v cargo-watch &>/dev/null; then
  echo "ERROR: cargo-watch is required for dev mode."
  echo "  Install it with:  cargo install cargo-watch"
  exit 1
fi

# ---- 1. Build frontend once (so the Rust binary can embed it) ----
echo ">> Building frontend for Rust embedding..."
cd "$ROOT_DIR/frontend/board"
npm install --silent 2>/dev/null
npm run build
echo "   Frontend dist ready"
echo ""

# ---- 2. Start the Rust server with cargo-watch ----
echo ">> Starting Rust server (cargo-watch) on port $BOARD_PORT..."
cd "$ROOT_DIR"
cargo watch \
  --watch-include src \
  --watch-include Cargo.toml \
  -x "run -- board --port $BOARD_PORT --repo . --no-open" \
  &> "$ROOT_DIR/target/dev-server.log" &
RUST_PID=$!
echo "   Rust server PID: $RUST_PID  (log: target/dev-server.log)"
echo ""

# ---- 3. Write a temporary Vite config that proxies /api to the Rust server ----
VITE_CONFIG="$TMP_DIR/vite.config.dev.ts"
cat > "$VITE_CONFIG" << VITEEOF
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  server: {
    host: "127.0.0.1",
    port: $VITE_PORT,
    proxy: {
      "/api": {
        target: "http://127.0.0.1:$BOARD_PORT",
        changeOrigin: true
      }
    }
  }
});
VITEEOF

# Vite needs the config relative to the project root, so copy it there.
cp "$VITE_CONFIG" "$ROOT_DIR/frontend/board/vite.config.dev.ts"

echo ">> Starting Vite dev server on port $VITE_PORT..."
cd "$ROOT_DIR/frontend/board"
npx vite --config vite.config.dev.ts \
  &> "$ROOT_DIR/target/dev-vite.log" &
VITE_PID=$!
echo "   Vite PID: $VITE_PID  (log: target/dev-vite.log)"
echo ""

# ---- 4. Wait for the Rust server to become ready ----
echo ">> Waiting for Rust server on port $BOARD_PORT..."
MAX_WAIT=60
WAITED=0
while ! curl -sf "http://127.0.0.1:$BOARD_PORT/api/board" >/dev/null 2>&1; do
  sleep 1
  WAITED=$((WAITED + 1))
  if [ $WAITED -ge $MAX_WAIT ]; then
    echo ""
    echo "ERROR: Rust server did not start within ${MAX_WAIT}s"
    echo "   Check target/dev-server.log for errors"
    cleanup
    exit 1
  fi
done
echo "   Rust server is up"
echo ""

# ---- 5. Launch Electron ----
echo ">> Launching Electron app..."
cd "$ROOT_DIR/desktop"
export SYMPOSIUM_DEV_URL="http://127.0.0.1:$VITE_PORT"
export SYMPOSIUM_PORT="$BOARD_PORT"
npx electron . \
  &> "$ROOT_DIR/target/dev-electron.log" &
ELECTRON_PID=$!
echo "   Electron PID: $ELECTRON_PID  (log: target/dev-electron.log)"
echo ""

echo "=== All services running ==="
echo "   Press Ctrl+C to stop all services"
echo ""
echo "   Logs:"
echo "     Rust server : tail -f $ROOT_DIR/target/dev-server.log"
echo "     Vite HMR    : tail -f $ROOT_DIR/target/dev-vite.log"
echo "     Electron    : tail -f $ROOT_DIR/target/dev-electron.log"
echo ""
echo "   Frontend changes  → instant HMR via Vite"
echo "   Backend changes   → cargo-watch rebuilds & restarts the server"
echo ""

# Wait for any child to exit
wait -n 2>/dev/null || wait
cleanup
