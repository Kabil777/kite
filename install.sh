#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"

echo "==> Building KITE Native Rust Frontend (kite-shell)..."
export RUSTFLAGS="-C link-arg=-Wl,-rpath,${HOME}/.local/lib"
export PKG_CONFIG_PATH="${HOME}/.local/lib/pkgconfig:${PKG_CONFIG_PATH:-}"

cargo build --release --manifest-path "${SCRIPT_DIR}/Cargo.toml"

mkdir -p "${BIN_DIR}"
install -m 755 "${SCRIPT_DIR}/target/release/kite-shell" "${BIN_DIR}/kite-shell"

echo "==> Successfully installed kite-shell to ${BIN_DIR}/kite-shell"
echo ""
echo "To use with Hyprland, add the following to ~/.config/hypr/hyprland.conf:"
echo "    bind = \$mainMod, SPACE, exec, kite-shell"
echo ""
