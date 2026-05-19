#!/usr/bin/env bash
#
# rebuild.sh — Full clean rebuild of Symposium (Rust backend + React frontend + desktop copy + macOS app)
#
# Usage:
#   ./scripts/rebuild.sh          # debug build (default)
#   ./scripts/rebuild.sh release  # release build
#
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_MODE="${1:-debug}"

echo "=== Symposium full rebuild ==="
echo ""

# ---- 1. Build the React frontend ----
echo ">> Building frontend (Vite)..."
cd "$ROOT_DIR/frontend/board"
npm install
npm run build
echo "   Frontend built → frontend/board/dist/"
echo ""

# ---- 2. Build the Rust backend ----
if [ "$BUILD_MODE" = "release" ]; then
  CARGO_FLAG="--release"
  TARGET_DIR="release"
else
  CARGO_FLAG=""
  TARGET_DIR="debug"
fi

echo ">> Building Rust backend ($TARGET_DIR)..."
cd "$ROOT_DIR"
cargo build $CARGO_FLAG
echo "   Rust binary → target/$TARGET_DIR/symposium"
echo ""

# ---- 3. Run Rust tests ----
echo ">> Running Rust tests..."
cd "$ROOT_DIR"
cargo test
echo "   Tests passed"
echo ""

# ---- 4. Run frontend tests ----
echo ">> Running frontend tests..."
cd "$ROOT_DIR/frontend/board"
npm test
echo "   Frontend tests passed"
echo ""

# ---- 5. Run linters ----
echo ">> Running cargo fmt/clippy..."
cd "$ROOT_DIR"
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
echo "   Lints clean"
echo ""

# ---- 6. Copy binary for desktop app ----
echo ">> Copying binary for desktop app..."
mkdir -p "$ROOT_DIR/desktop/bin"
cp "$ROOT_DIR/target/$TARGET_DIR/symposium" "$ROOT_DIR/desktop/bin/symposium"
echo "   Copied → desktop/bin/symposium"
echo ""

# ---- 7. Package macOS app ----
echo ">> Packaging macOS app (electron-builder)..."
cd "$ROOT_DIR/desktop"
npm install
npx electron-builder --mac dir
echo "   macOS app → desktop/dist/"
echo ""

echo "=== Rebuild complete ==="
