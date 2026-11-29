#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
LIB_DIR="${HOME}/.local/lib/kite-shell"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/kite-shell"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/kite"
CONFIG_FILE="${CONFIG_DIR}/config.yaml"

echo "==> Building KITE Rust Core & CLI (no-GTK release)..."
cargo build --release --no-default-features --lib --bin kite --manifest-path "${SCRIPT_DIR}/Cargo.toml"

echo "==> Building KITE Qt6 Frontend & Layer-Shell Plugin..."
cmake -S "${SCRIPT_DIR}/qt" -B "${SCRIPT_DIR}/qt/build" -G Ninja >/dev/null
cmake --build "${SCRIPT_DIR}/qt/build"

mkdir -p "${BIN_DIR}" "${LIB_DIR}/plugins/wayland-shell-integration" "${DATA_DIR}" "${CONFIG_DIR}"
if [[ ! -f "${CONFIG_FILE}" ]]; then
    install -m 644 "${SCRIPT_DIR}/src/defaults.yaml" "${CONFIG_FILE}"
    echo "==> Created default configuration at ${CONFIG_FILE}"
fi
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
elif [[ ! -f "${DATA_DIR}/plugin_api.py" ]] && command -v curl >/dev/null 2>&1; then
    curl -fsSL "https://raw.githubusercontent.com/Kabil777/kite_plugins/main/plugin_api.py" \
        -o "${DATA_DIR}/plugin_api.py" 2>/dev/null || true
fi
if [[ -f "${SCRIPT_DIR}/assets/icons/kite.png" ]]; then
    mkdir -p "${DATA_DIR}/assets/icons"
    install -m 644 "${SCRIPT_DIR}/assets/icons/kite.png" "${DATA_DIR}/assets/icons/kite.png"
fi
if [[ -f "${SCRIPT_DIR}/assets/emoji-test.txt" ]]; then
    install -m 644 "${SCRIPT_DIR}/assets/emoji-test.txt" "${DATA_DIR}/emoji-test.txt"
fi
if [[ -d "${SCRIPT_DIR}/skills" ]]; then
    rm -rf "${DATA_DIR}/skills"
    cp -r "${SCRIPT_DIR}/skills" "${DATA_DIR}/skills"
    find "${DATA_DIR}/skills" -name "__pycache__" -type d -prune -exec rm -rf {} + 2>/dev/null || true
fi

SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
if mkdir -p "${SYSTEMD_USER_DIR}" 2>/dev/null; then
    cat > "${SYSTEMD_USER_DIR}/kite-clipboard.service" <<EOF
[Unit]
Description=KITE Built-in Wayland Clipboard Watcher
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart=${BIN_DIR}/kite clipboard-watch
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
EOF
    if command -v systemctl >/dev/null 2>&1 && systemctl --user is-system-running >/dev/null 2>&1; then
        systemctl --user daemon-reload 2>/dev/null || true
        systemctl --user enable --now kite-clipboard.service 2>/dev/null || true
    fi
fi

echo "==> Successfully installed Qt6 kite-shell and kite to ${BIN_DIR}"
echo ""
echo "To use with Hyprland, add the following to ~/.config/hypr/hyprland.conf:"
echo "    bind = \$mainMod, SPACE, exec, kite-shell"
echo ""
