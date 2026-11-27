# KITE

A keyboard-friendly Linux launcher for apps, calculations, emoji, clipboard history and open windows. Add your own tools with plugins—in Python or another language.

![KITE application search](assets/screenshots/preview-apps.png)

## Getting started

### Setup with uv

Requires **system Python 3.14+**, Git, [uv](https://docs.astral.sh/uv/getting-started/installation/), PyGObject/Gio and native Qt display libraries. The installer supplies PySide6/Qt.

<details>
<summary>Install prerequisites on Arch Linux / Manjaro</summary>

```sh
sudo pacman -S --needed python python-gobject git uv xdg-utils \
  libglvnd libx11 libxkbcommon-x11 xcb-util-cursor xcb-util-wm \
  xcb-util-keysyms wayland fontconfig dbus
```

</details>

On other distributions, install the equivalent packages. See [development setup](docs/development.md#get-a-working-checkout) for Python/Gio environment requirements.

```sh
git clone https://github.com/Kabil777/kite.git
cd kite
bash install.sh
~/.local/bin/kite
```

Install as your normal user, **not with sudo**; settings/plugins are preserved. Supported x86-64/ARM64 systems get a verified precompiled Rust helper—no compiler needed. `bash install.sh --python-only` skips it.

Type an app name, use **↑ / ↓**, then **Enter**. **Escape** goes back or closes; **Ctrl+K** opens Actions. Bind `~/.local/bin/kite` to a desktop shortcut. [More shortcuts and troubleshooting →](docs/howto.md)

## How it works

```text
User → Python/Qt frontend
              ↕
         KITE runtime
              ↕ JSON-RPC (stdin/stdout)
         Plugin backend
         Python / JavaScript / Rust / Go / …
```

- **Frontend:** shared Qt components draw results, forms and previews. Plugins do not build separate windows. [Components →](docs/frontend.md)
- **Core/runtime:** coordinates search, built-in providers, plugin discovery and worker lifetime. [Architecture →](docs/core.md)
- **Plugin backend:** searches data or calls external tools, then returns a view or notification.

### How plugins communicate

For tool plugins, KITE sends `initialize`, then `search` or `handle_event`. Workers reply with structured results, UI descriptions or notifications using **newline-delimited JSON-RPC on stdin/stdout**; logs go to stderr. Python's adapter handles this loop. Other languages implement it, including cancellation/shutdown.

The host validates replies and discards stale responses. Tools normally need systemd user sessions and cgroup v2; direct-child rankers have [separate requirements](docs/plugin-protocol.md#cancellation-lifecycle-and-trust). **Containment is not a permission sandbox:** plugins retain your user's privileges.

## Create a plugin

### Python

Create `~/.config/kite/plugin/hello/` with two files.

**`plugin.json`**

```json
{
  "id": "hello",
  "name": "Hello",
  "api_version": 2,
  "entry": "__init__.py"
}
```

**`__init__.py`**

```python
from plugin_api import Action, Result, View


def search(query, host):
    return View(results=(Result(
        'greeting', 'Copy greeting',
        action=Action('copy', query or 'Hello from KITE'),
    ),))
```

Restart KITE and open **Hello**. Enter copies the greeting. Add `handle_event(event, host)` for interactive forms/actions. [Python guide →](docs/plugins.md)

### JavaScript, Rust, Go and other languages

Replace `entry` with `"command": ["node", "backend.mjs"]` for Node.js, or `"command": ["./backend"]` for a compiled Rust/Go program. Never declare both. Supply required runtimes/binaries yourself.

Implement the [worker protocol](docs/plugin-protocol.md) and return the same UI descriptions. See the working [Node tool](examples/node-tool/) and [Rust ranker](examples/rust-ranking/). Native Settings come from [manifest fields](docs/plugin-settings.md), not custom UI code.

## Optional features and settings

- **Clipboard:** `wl-clipboard` on Wayland; `xclip` on X11. History also needs [cliphist and its watcher](docs/clipboard.md).
- **Window switching:** install the [helper for your desktop](docs/desktop.md).
- **Extra plugins:** follow each package's guide in the [registry](https://github.com/Kabil777/kite_plugins). Third-party plugins, including Gopass, are opt-in; the marketplace release catalog is currently empty.
- **Settings:** `~/.config/kite/config.yaml`; defaults work without copying the whole file. [Settings guide →](docs/settings.md)

## Update or contribute

Close KITE, then run `git pull --ff-only` and `bash install.sh` from your checkout. [Release archives](https://github.com/Kabil777/kite/releases/latest) are also available.

[Development and tests](docs/development.md) · [Plugin publishing](catalog/README.md) · [Icon credits](assets/icons/README.md) · [Rust licenses/provenance](examples/rust-ranking/PROVENANCE.md)
