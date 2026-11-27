# kite-shell

A fast Wayland/GTK4 launcher (`kite-shell`) with a companion plugin manager CLI (`kite`). Single-shot UI: opens on keybind and closes on launch or `Esc`, so nothing lingers in the background.

## Features

- **App Search**: Searches desktop entries and ranks results by frecency.
- **Built-in Modes**: Clipboard History (`;`), Emoji Picker (`"`), Window Switcher (Hyprland, Sway, Niri), File Browser, Web Search (`?`), and Calculator (`=`).
- **Plugin Marketplace & `kite` CLI**: Browse, install, update, toggle, and manage plugin dependencies from the built-in `Plugin marketplace` view or via `kite`.
- **Input Plugins (`role: "input"`)**: Persistent input-bar plugins that intercept keystrokes and drive custom cursor, selection, and footer mode indicator states.
- **Live Config Reload**: Edits saved to `~/.config/kite/config.yaml` apply immediately.

## Quick Shortcuts

| Key / Prefix | Action |
| --- | --- |
| `;` | Clipboard history |
| `"` | Emoji picker |
| `?` | Web search suggestions |
| `=` | Calculator |
| `Ctrl+K` | Open actions menu |
| `Ctrl+D` | Toggle favorite |
| `Ctrl+U` | Clear search input |
| `Ctrl+N` / `Ctrl+P` | Next / previous result |
| `Tab` / `Shift+Tab` | Next / previous result |
| `↑` / `↓` / `←` / `→` | List and grid navigation (left/right when input is empty) |
| `Ctrl+,` | Open `config.yaml` |
| `Esc` | Close menu, pop stage, or exit |

## Requirements & Installation

**Build dependencies:**

- `rustc` and `cargo`
- `gtk4` (`4.8+`)
- `gtk4-layer-shell`

**Optional runtime tools:**

- `cliphist` and `wl-copy` (or `xclip` on X11) for clipboard history and copying
- `hyprctl`, `swaymsg`, or `niri` for the window switcher
- `python3` for Python plugins
- `JetBrainsMono Nerd Font` and `Noto Color Emoji` for glyphs and emojis

**Build & install** `kite-shell` and `kite` to `~/.local/bin/`:

```sh
./install.sh
```

**Hyprland keybind** (`~/.config/hypr/hyprland.conf`):

```ini
bind = $mainMod, SPACE, exec, kite-shell
```

## Plugins, Marketplace & `kite` CLI Reference

### How Plugins Work

`kite-shell` supports two plugin roles:

- **Search & tool plugins**: Run on demand for queries or sub-views (e.g., **Calculator**, **Passwords (Gopass)**, **Hyprland Wallpapers**).
- **Input plugins (`role: "input"`)**: Persistent session plugins attached to the input bar that intercept keystrokes, control text/cursor/selection state, and update the footer mode badge.

Browse and toggle plugins inside the launcher via **`Plugin marketplace`**, or manage them from the terminal with `kite`. Plugins are discovered from:

1. `~/.config/kite/plugin/` — local checkouts or symlinks (takes priority)
2. `~/.local/share/kite/plugins/` — catalog installs managed by `kite`

Browse official packages in [kite_plugins](https://github.com/Kabil777/kite_plugins).

### `kite` CLI Reference

| Command | Description |
| --- | --- |
| `kite` / `kite launch` | Launch `kite-shell` |
| `kite source list` | List configured catalog sources |
| `kite source add <name> <url-or-path>` | Add or update a `catalogue.json` source |
| `kite source remove <name>` | Remove a catalog source |
| `kite source refresh [name]` | Refresh cached catalog indexes |
| `kite catalog list [--source <name>]` | List available plugins from catalogs |
| `kite catalog search <query>` | Search plugins across catalogs |
| `kite plugin list` | List installed plugins, origin, and enabled state |
| `kite plugin info <id>` | Show plugin metadata, effective config, and dependency status |
| `kite plugin config <id>` | Print a plugin's default `config.yaml` |
| `kite plugin install <id> [--install-deps \| --no-deps] [-y]` | Install from catalog and optionally resolve CLI/pip deps |
| `kite plugin update [id] [--install-deps \| --no-deps] [-y]` | Update installed catalog plugins (skips symlinked dev plugins) |
| `kite plugin deps <id> [--install] [-y]` | Check or install missing CLI/pip dependencies |
| `kite plugin uninstall <id>` | Remove an installed plugin |

## Configuration

Settings live in `~/.config/kite/config.yaml` (`XDG_CONFIG_HOME` supported). Defaults come from [src/defaults.yaml](src/defaults.yaml):

```yaml
window:
  width: 750
  height: 520
  padding: 8
  radius: 8
  opacity: 0.92

search:
  height: 72
  padding: 18
  font_family: Adwaita Sans
  font_size: 20
  placeholder: Search for apps and commands…

results:
  row_height: 48
  layout: inline # inline | stacked
  padding: 12
  gap: 0
  limit: 60
  font_family: JetBrainsMono Nerd Font
  font_size: 16

icons:
  theme: Adwaita
  size: 28
  search_size: 20

footer:
  visible: true
  height: 46

colors:
  background: "#232428"
  search: "#2a2b30"
  selected: "#373940"
  text: "#f1f2f5"
  muted: "#a1a4af"
  border: "#41434b"
  accent: "#8fb9ff"

plugins: {}
```

## Architecture

![kite-shell and kite-plugins architecture](docs/architecture.svg)

`kite-shell` uses two Python execution paths: `input_plugin.rs` keeps a persistent JSON-RPC stdio pipe alive for `role: "input"` plugins (low-latency key handling and footer state), while `backend.rs` spawns one-shot `python3` processes with an injected `plugin_api` shim for search and tool plugins. See the interactive diagram in [docs/architecture.html](docs/architecture.html).

## Development

```sh
cargo test
```
