#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
LIB_DIR="${HOME}/.local/lib/kite-shell"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/kite-shell"

echo "==> Building KITE Rust Core & CLI (no-GTK release)..."
cargo build --release --no-default-features --lib --bin kite --manifest-path "${SCRIPT_DIR}/Cargo.toml"

echo "==> Building KITE Qt6 Frontend & Layer-Shell Plugin..."
cmake -S "${SCRIPT_DIR}/qt" -B "${SCRIPT_DIR}/qt/build" -G Ninja >/dev/null
cmake --build "${SCRIPT_DIR}/qt/build"

mkdir -p "${BIN_DIR}" "${LIB_DIR}/plugins/wayland-shell-integration" "${DATA_DIR}"
install -m 755 "${SCRIPT_DIR}/qt/build/kite-shell-qt" "${BIN_DIR}/kite-shell"
install -m 755 "${SCRIPT_DIR}/qt/build/plugins/wayland-shell-integration/libkite-layer-shell.so" \
    "${LIB_DIR}/plugins/wayland-shell-integration/libkite-layer-shell.so"
install -m 755 "${SCRIPT_DIR}/target/release/kite" "${BIN_DIR}/kite"
ln -sf kite "${BIN_DIR}/pinentry-kite"

PLUGIN_API_SRC=""
for candidate in "${SCRIPT_DIR}/../kite_plugins/plugin_api.py" "${HOME}/Projects/kite_plugins/plugin_api.py"; do
    if [[ -f "${candidate}" ]]; then
        PLUGIN_API_SRC="${candidate}"
        break
    fi
done
if [[ -n "${PLUGIN_API_SRC}" ]]; then
    install -m 644 "${PLUGIN_API_SRC}" "${DATA_DIR}/plugin_api.py"
fi

echo "==> Successfully installed Qt6 kite-shell and kite to ${BIN_DIR}"
echo ""
echo "To use with Hyprland, add the following to ~/.config/hypr/hyprland.conf:"
echo "    bind = \$mainMod, SPACE, exec, kite-shell"
echo ""
