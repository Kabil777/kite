<div align="center">

<img src="assets/icons/kite.png" alt="KITE logo" width="128" />

# KITE

**A fast, Wayland-native command launcher and workflow hub built for Linux engineers.**

*Rust core · Qt6 `wlr-layer-shell` UI · Built-in clipboard history · `dmenu` & GPG `pinentry` · Optional Vim mode*

[Preview](#preview) · [Features](#features) · [Installation](#installation) · [Shortcuts](#shortcuts) · [Plugins](#plugins) · [Themes](#themes--configuration) · [Roadmap](SPEC.md)

</div>

---

KITE (`kite-shell` + `kite`) is a single-shot Wayland launcher designed for Linux, DevOps, SRE, and Data Engineering workflows. It opens instantly on a keybind, runs without background browser or Node.js runtimes, and exits cleanly when done.

## Preview

<p align="center">
  <img src="assets/screenshots/preview-qt.png" alt="KITE Qt6 launcher root view" width="48%" />
  <img src="assets/screenshots/preview-apps.png" alt="Application search and favorites" width="48%" />
</p>
<p align="center">
  <img src="assets/screenshots/preview-math.png" alt="Calculator and unit conversions" width="48%" />
  <img src="assets/screenshots/preview-emoji.png" alt="Emoji picker grid" width="48%" />
</p>
<p align="center">
  <img src="assets/screenshots/preview-panel.png" alt="Split detail preview panel" width="48%" />
  <img src="assets/screenshots/preview-gallery.png" alt="Wallpaper gallery grid" width="48%" />
</p>
<p align="center">
  <img src="assets/screenshots/preview-web.png" alt="Web search suggestions" width="48%" />
  <img src="assets/screenshots/preview-howto.png" alt="Plugin HOWTO markdown view" width="48%" />
</p>

<details>
<summary>Action Palette preview</summary>

<p align="center">
  <img src="assets/screenshots/preview-actions.png" alt="KITE Action Palette" width="340" />
</p>

</details>

---

## Features

- **Extensible Plugin Ecosystem & Polyglot SDKs** — Browse, install, update, and configure plugins from the in-app **Plugin marketplace** or `kite` CLI, or build native API v2 plugins in **Go, Rust, Zig, or Python** (plus an official [`kite-plugin`](skills/kite-plugin/SKILL.md) AI Agent Skill).
- **Instant Fuzzy App & Command Search** — Desktop entry indexing, `nucleo-matcher` scoring, frecency ranking, custom aliases, and pinned favorites.
- **Built-in Clipboard Manager (`;`)** — Zero-dependency SQLite + blob history powered by `kite clipboard-watch` (`wl-paste --watch`). Groups entries under **Pinned** and **Suggestions**, supports type filters (`Text`, `Image`, `File Path`, `Link`, `Color`, `Pinned Only`), live previews, and automatic exclusion of password-manager secrets (`x-kde-passwordManagerHint`).
- **Wayland Window Switcher & File Browser** — Jump to open windows on Hyprland, Sway, or Niri, and browse local directories with keyboard-first navigation.
- **Web Search (`?`) & Emoji (`"`)** — Google search suggestions, emoji grid copy, and extensible plugin prefix/keyboard shortcuts (`prefix` / `shortcut` in `plugin.json` or `plugins.<id>` in `config.yaml`).
- **Drop-in `dmenu` & GPG `pinentry-kite`** — Replace `rofi`/`fuzzel` in shell scripts with `kite dmenu`, and handle GnuPG passphrases natively through `pinentry-kite`.
- **Built-in Themes & Live YAML Reload** — Switch between 12 built-in theme presets (`tokyo-night`, `catppuccin-mocha`, `gruvbox-dark`, `nord`, `dracula`, etc.), override any individual color, and hot-reload geometry, Wayland `ext-background-effect-v1` blur, opacity, fonts, and keybinds. Edit `~/.config/kite/config.yaml` anytime via `Ctrl+,` with `vim` recommended as your first-choice `$EDITOR`.
- **Optional Modal Vim Mode** — Disabled by default (`vim.enabled: false`); opt into `Normal`, `Insert`, `Visual`, and `:ex` command modes with per-mode keybinds and non-overlapping shortcuts.

---

## Installation

### Prerequisites

**Build dependencies:**
- `rustc` & `cargo`
- `cmake` (3.21+) & `ninja`
- `qt6-base` & `qt6-wayland` (6.5+, including `WaylandClientPrivate` and `WaylandScannerTools`)
- `wayland`, `wayland-protocols`, `sqlite` (`libsqlite3`)

**Runtime tools (optional, by feature):**
- `wl-clipboard` (`wl-paste` / `wl-copy`) for built-in clipboard history and copying (`xclip` on X11)
- `hyprctl`, `swaymsg`, or `niri` for the window switcher
- `git` for installing plugins directly from Git/GitHub repositories (supports sparse `#subpath` checkout)
- `python3`, `go`, `rustc`/`cargo`, or `zig` depending on installed external/SDK plugins
- `JetBrainsMono Nerd Font` & `Noto Color Emoji` for glyphs/emojis (falls back to installed Nerd/Emoji fonts and `Adwaita` / `hicolor` icon themes)

### Build & Install

```sh
git clone https://github.com/Kabil777/kite.git
cd kite
./install.sh
```

`./install.sh` compiles the Rust core (`libkite_shell.a`), CLI (`kite`), Qt6 frontend (`kite-shell`), and Wayland layer-shell plugin, then:
- Installs `kite`, `kite-shell`, and the `pinentry-kite` symlink to `~/.local/bin/`
- Installs `libkite-layer-shell.so` and assets to `~/.local/lib/kite-shell/` and `~/.local/share/kite-shell/`
- Seeds `~/.config/kite/config.yaml` from [src/defaults.yaml](src/defaults.yaml) on first install (preserving any existing config)
- Installs and enables `~/.config/systemd/user/kite-clipboard.service` for `kite clipboard-watch`

### Compositor Keybind

**Hyprland** (`~/.config/hypr/hyprland.conf`):
```ini
bind = $mainMod, SPACE, exec, kite-shell
```

**Sway** (`~/.config/sway/config`):
```ini
bindsym $mod+space exec kite-shell
```

**Niri** (`~/.config/niri/config.kdl`):
```kdl
binds {
    Mod+Space { spawn "kite-shell"; }
}
```

### Recommended Editor (`Ctrl+,`)

Pressing `Ctrl+,` (or running `:set` in Vim mode) opens `~/.config/kite/config.yaml` in `$EDITOR` / `$VISUAL` inside your terminal (falling back to `xdg-open` if unset). **Vim** is the recommended first choice:

```sh
export EDITOR=vim   # or nvim
```

---

## Shortcuts

### Mode Prefixes

| Prefix | Mode |
| --- | --- |
| `;` | Built-in Clipboard History |
| `?` | Web search suggestions |
| `"` | Emoji & symbol grid |
| *Plugin `prefix`* | Any prefix registered by a plugin (`plugin.json` `prefix` or `plugins.<id>.prefix`, e.g. `=` for Calculator) |

### Navigation & Actions

| Key | Standard Mode | Vim Normal Mode (`vim.enabled: true`) |
| --- | --- | --- |
| `Enter` | Launch / Copy / Open | Launch / Copy / Open |
| `↑` / `↓` / `Ctrl+N` / `Ctrl+P` / `Tab` | Move selection | Move selection (`j` / `k` also move, `gg` / `G` jump) |
| `Ctrl+K` / `Alt+Enter` | Open Action Palette | Open Action Palette |
| `Ctrl+D` / `Ctrl+Shift+D` | Toggle favorite | `Ctrl+Shift+D` toggles favorite (`Ctrl+D` scrolls half page down) |
| `Ctrl+U` / `Ctrl+Shift+U` | Clear search input | `Ctrl+Shift+U` clears input (`Ctrl+U` scrolls half page up) |
| `Ctrl+L` / `Ctrl+F` | Open filter menu | Open filter menu (`/` also opens filter menu) |
| `Ctrl+Shift+C` / `Ctrl+Shift+I` | Copy title / Copy result ID | Copy title / Copy result ID |
| `Ctrl+,` | Open `~/.config/kite/config.yaml` in `$EDITOR` (recommended: `vim`) | Open `~/.config/kite/config.yaml` in `$EDITOR` (`:set`, recommended: `vim`) |
| `Esc` | Close popup, pop stage, or exit | Close popup, pop stage, or exit (`:` enters Ex mode) |

---

## Plugins

KITE is built around a clean, out-of-process **API v2 plugin architecture**—all UI renders natively in Qt6 while plugins run as lightweight `stdin`/`stdout` JSON workers with zero Node.js or Electron bloat.

### Install Official Plugins

Browse and toggle plugins from **Plugin marketplace** inside `kite-shell`, or manage them from your terminal:

```sh
kite source refresh                                            # Refresh catalog indexes
kite catalog list [--type <command|inline>]                    # List plugins from Kabil777/kite_plugins
kite plugin install calculator --install-deps                  # Install plugin + system/Python deps
kite plugin install wallpapers --install-deps                  # Works on Hyprland, Sway, Niri (via awww)
kite plugin install gh:Kabil777/kite_plugins#plugins/gopass    # Sparse-checkout from a GitHub repo
kite plugin update --build                                     # Update by plugin.json version & rebuild
kite plugin list [--type <command|inline>]                     # Inspect installed/linked plugins & inline status
kite plugin info gopass                                        # View metadata, type, config, and deps
```

Local symlinks in `~/.config/kite/plugin/<id>` take priority over catalog installs in `~/.local/share/kite/plugins/<id>` and are skipped by `kite plugin update`.

### Catalog Reference (`catalogue.json`)

KITE discovers remote or local plugins through schema-2 `catalogue.json` pointer indexes. On `kite source refresh`, KITE resolves each entry directly from the target's `plugin.json` and `config.yaml` into `~/.cache/kite/catalogs/`.

A single `catalogue.json` can point to plugins in a multi-plugin repo, a standalone repo, or external GitHub repositories:

```json
{
  "schema": 2,
  "name": "community",
  "plugins": {
    "my-sub-plugin": "./plugins/my-sub-plugin",
    "solo-plugin": ".",
    "external-tool": "gh:owner/repo#plugins/external-tool"
  }
}
```

Add and query your own catalog source from the CLI (or via `catalogs:` in `~/.config/kite/config.yaml`):

```sh
kite source add community https://raw.githubusercontent.com/<owner>/<repo>/main/catalogue.json
kite source list
kite catalog list --source community
kite catalog search <query>
kite plugin install community/<id> --install-deps
kite source remove community
```

### Build Your Own Plugin (Go, Rust, Zig, Python)

Scaffold runnable API v2 plugins wired to KITE's native SDKs (compiled `go`, `rust`, and `zig` plugins build automatically into `~/.local/share/kite/bin/<id>` on install). Pass `--type command` (default **`Command`**) or `--type inline` (**`Command + Inline`** with declarative root-search triggers):

```sh
kite sdk install all
kite sdk new my-plugin --lang go --type command --with-catalog --with-git
kite sdk new my-calc --lang python --type inline --with-catalog --with-git
kite plugin install ./my-plugin --build
```

**Or build with an AI Coding Agent (`kite-plugin` Skill):**
```sh
kite skill install                      # installs bundled kite-plugin to ~/.agents/skills/kite-plugin (add --local for ./.agents/skills)
```

See **[CLI Reference](docs/cli-refrence.md)**, **[Plugin Protocol v2](docs/PLUGIN_PROTOCOL.md)**, [JSON Schema](docs/kite-plugin-v2.schema.json), [`examples/`](examples/), and [Kabil777/kite_plugins](https://github.com/Kabil777/kite_plugins) (including its [Contributing Guide](https://github.com/Kabil777/kite_plugins/blob/main/CONTRIBUTING.md)).

<details>
<summary>Full `kite` CLI reference</summary>

| Command | Description |
| --- | --- |
| `kite` / `kite launch` | Launch `kite-shell` |
| `kite dmenu [options]` | Run in dmenu mode |
| `kite pinentry` | Run GPG Assuan pinentry loop |
| `kite clipboard-watch` | Run built-in Wayland clipboard watcher |
| `kite clipboard [list\|pin\|delete\|clear]` | Manage built-in clipboard history |
| `kite config [effective\|defaults\|path] [--json]` | Print full resolved/default config including all installed plugin values |
| `kite theme list` | List built-in theme presets and active palette |
| `kite source list\|add\|remove\|refresh` | Manage catalog sources |
| `kite catalog list\|search [--type <command\|inline>]` | Browse, search, and filter catalog plugins by type |
| `kite plugin list\|info\|config\|deps` | Inspect plugins (`--type`, `--enabled`, `--disabled`) and check/install dependencies |
| `kite plugin install <id\|git-url\|gh:owner/repo\|path> [--build]` | Install from catalog, Git `#subpath`, or local path (compiles source plugins) |
| `kite plugin update [id] [--build]` | Update installed plugins by comparing `plugin.json` versions |
| `kite plugin uninstall <id>` | Remove an installed plugin |
| `kite sdk list\|install\|uninstall\|path\|new` | Manage API v2 SDKs and scaffold `Command` / `Command + Inline` plugins (`--type`) |
| `kite skill list\|install\|uninstall\|path` | Install, list, and remove AI agent skills (`~/.agents/skills` or `--local`) |

</details>

---

## Built-in Tools

### Built-in Clipboard Manager
KITE manages its own Wayland clipboard history in `~/.local/share/kite/clipboard/` (`history.sqlite` + `blobs/`) with no external `cliphist` requirement:
- Captures text, links, file URIs (`text/uri-list`), hex colors, and images (`PNG`, `JPEG`, `WEBP`, `GIF`, `BMP`, `TIFF`) with automatic dimension detection.
- Excludes entries marked with `x-kde-passwordManagerHint` or `application/x-password`.
- Groups items under **Pinned** and **Suggestions** headers, with keyboard shortcuts (also listed in the `Ctrl+K` Action Palette):
  - `Ctrl+Shift+P` — Pin / Unpin item
  - `Ctrl+Shift+X` — Delete selected entry
  - `Ctrl+Shift+Backspace` — Clear unpinned history
  - `Ctrl+Alt+Backspace` — Clear all history
- Or manage entries from the CLI:

```sh
kite clipboard list
kite clipboard pin <id>
kite clipboard delete <id>
kite clipboard clear          # keeps pinned items (add --all to clear everything)
```

### `dmenu` Mode
Use `kite dmenu` (or `kite-shell --dmenu`) as a drop-in Wayland menu for shell scripts:

```sh
printf "staging\nproduction\n" | kite dmenu -p "Deploy target" --only-match
kite dmenu --password -p "Vault passphrase" < /dev/null
```

Supported flags: `-p`/`--prompt <text>`, `-l`/`--lines <n>`, `-i`/`--insensitive`, `--index`, `--only-match`, `--password`.

### GPG Pinentry (`pinentry-kite`)
Enable native Wayland GPG passphrase prompts in `~/.config/kite/config.yaml`:

```yaml
pinentry:
  enabled: true
```

KITE automatically configures `~/.gnupg/gpg-agent.conf` and `~/.config/pinentry/preexec` cleanly on startup (and restores prior settings if disabled).

---

## Themes & Configuration

Settings live in `~/.config/kite/config.yaml` (`XDG_CONFIG_HOME` supported) and are populated with all defaults from [src/defaults.yaml](src/defaults.yaml) on initial install or first run.

### Built-in Themes

Select any built-in theme preset under `theme:` (`kite theme list` to view all presets) and optionally override individual keys under `colors:`:

```yaml
theme: tokyo-night
colors:
  accent: '#ff9e64' # overrides only accent on top of tokyo-night
```

Available presets: `default`, `catppuccin-mocha`, `catppuccin-latte`, `tokyo-night`, `gruvbox-dark`, `nord`, `dracula`, `rose-pine`, `kanagawa`, `one-dark`, `everforest-dark`, `solarized-dark`.

### Core Options

```yaml
window:
  width: 750
  height: 520
  padding: 8
  radius: 8
  opacity: 0.92
  blur: true # Wayland ext-background-effect-v1 blur (visible when opacity < 1.0)

clipboard:
  backend: builtin # builtin | cliphist
  max_items: 500
  max_size_mb: 32
  ignore_sensitive: true
  auto_watch: true
  copy_command: auto

vim:
  enabled: false # Set true to enable modal Vim keybindings
  start_mode: insert

search:
  inline:
    enabled: true
    provider: "" # Pin one Command + Inline plugin id (prevents overlaps)
    priority: [] # Or order multiple inline plugins: [my-calc, calculator]
    timeout_ms: 250
```

Run `kite config` to inspect the complete effective YAML (including every core default and every installed plugin's resolved settings), or `kite config defaults` for raw built-in defaults.

---

## Architecture & Roadmap

![KITE Architecture](docs/architecture.svg)

- **Rust Core (`src/`)** — Config, themes & live reload (`config.rs`, `watcher.rs`), ranking & favorites (`ranking.rs`, `favorites.rs`), SQLite clipboard engine (`clipboard.rs`), modal input controller (`vim.rs`), plugin host, catalog & SDK manager (`backend.rs`, `catalog.rs`, `sdk.rs`), and C FFI (`ffi.rs`).
- **Qt6 Frontend (`qt/`)** — `wlr-layer-shell` integration (`shell_plugin/`), Wayland background blur (`blur_helper.cpp`), virtualized list/grid/carousel views, `DetailPanel`, `ActionPalette`, `FilterMenu`, `MarkdownView`, `MarketplacePanel`, and `NodeView`.

For architectural details and the Linux / DevOps / SRE / Data Engineering plugin roadmap, see **[SPEC.md](SPEC.md)**, **[docs/PLUGIN_PROTOCOL.md](docs/PLUGIN_PROTOCOL.md)**, and [docs/architecture.html](docs/architecture.html).

## Development

```sh
cargo test --no-default-features --lib --bin kite
./install.sh
python3 tests/sdk_conformance.py
KITE_NO_AUTO_WATCH=1 QT_QPA_PLATFORM=offscreen kite-shell --self-test
```
