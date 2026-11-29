---
name: kite-plugin
description: >-
  Builds, validates, documents, and packages KITE v2 launcher plugins (Go, Rust,
  Zig, Python, or custom NDJSON/JSON-RPC workers) so they can be installed,
  updated, and configured with the `kite` CLI. Use when creating a new KITE
  plugin, scaffolding with `kite sdk new`, editing `plugin.json` or schema-2
  `catalogue.json`, writing `HOWTO.md` / `config.yaml`, implementing API v2
  `Result`/`Node` views, or testing `kite plugin install`. Do not use for
  modifying KITE's core Rust/Qt6 host code or authoring agent skills unrelated
  to KITE plugins.
compatibility: "Requires `kite` CLI and at least one toolchain (`go`, `rustc`/`cargo`, `zig`, or `python3`)."
metadata:
  author: "Kabil777"
  version: "1.0.0"
---

# KITE Plugin Authoring & CLI Packaging

Build KITE API v2 plugins that compile cleanly, render natively in `kite-shell`, and install/update seamlessly through `kite plugin` and `kite source`.

## Workflow

1. **Check installed SDKs first.**
   ```sh
   kite sdk list
   ```
   If the target language (`go`, `rust`, `zig`, or `python`) is missing, install it:
   ```sh
   kite sdk install <lang>   # or `kite sdk install all`
   ```

2. **Scaffold the plugin.**
   Use `kite sdk new` instead of writing boilerplate by hand:
   ```sh
   kite sdk new <plugin-id> --lang <go|rust|zig|python> [--type <command|inline>] --with-catalog --with-git
   ```
   - `--type` (`command` default, or `inline` for `Command + Inline` plugins with starter `"inline"` triggers + `inline` handler).
   - `--with-catalog` writes/updates `catalogue.json` (`"schema": 2` pointer `"."` for standalone repos or `"./plugins/<id>"` inside a `plugins/` monorepo).
   - `--with-git` creates `.gitignore` (ignoring compiled artifacts and `.kite-sdk`) and runs `git init`.

3. **Verify required package files.**
   Every distributable plugin directory should contain:
   - `plugin.json` — valid manifest (`id`, `name`, `version`, `api_version: 2`, `sdk` or `entrypoint`/`command`).
   - `config.yaml` — default `enabled: true` and default settings block matching `configuration` keys in `plugin.json`.
   - `HOWTO.md` — short in-app guide shown on `Ctrl+?` inside `kite-shell` (triggers, shortcuts, settings, dependencies).
   - `README.md` — overview, prerequisites, `kite plugin install` command, config options, and uninstall instructions.
   - Tests (e.g., `test/check_<id>.py`) mocking external CLIs/stores so tests never touch live user data.

4. **Follow critical `plugin.json` rules.**
   - **Compiled SDKs (`"sdk": "go" | "rust" | "zig"`):** omit `"entrypoint"`. `kite plugin install` compiles the source during staging into `~/.local/share/kite/bin/<id>`.
   - **Python SDK (`"sdk": "python"`):** omit `"entrypoint"` when using `__init__.py` (`python3 -m plugin_api`), or set `"entrypoint": ["python3", "plugin.py"]` for standalone scripts.
   - **Plugin type (`"plugin_type"` & `"inline"`):** plugins default to **`Command`** (`"command"`, opened via command palette, `prefix`, or `shortcut`). To also subscribe to root-search inline queries (**`Command + Inline`**), set `"plugin_type": "command+inline"` and declare `"inline": {enabled, priority, min_chars, debounce_ms, triggers: {require_digit, starts_with, contains_any, keywords, digit_with_any}}` (Python plugins can implement `def inline(query, host)` and return `calc_result(...)` / `Result(..., expression=...)`; Go/Rust/Zig `serve` callbacks receive `"op": "inline"` automatically).
   - **Versioning:** always keep `"version"` as semver (e.g. `"0.1.0"`). `kite plugin update` compares installed vs upstream `plugin.json` `"version"` directly (no Git tags required).
   - **Dependencies:** declare CLI tools under `"requires"`, Python packages under `"pip_requires"`, and optional distro package mappings under `"packages"` (`arch`, `debian`, `fedora`, `opensuse`) so `kite plugin install --install-deps` / `kite plugin deps <id> --install` can install them.
   - **No daemon management by plugins:** never install binaries, modify compositor/user configs, or auto-start/manage background daemons (such as `awww-daemon`) from a plugin. Background services must be started and managed by the **user**, and documented in `HOWTO.md` and `README.md`.

5. **Implement the API v2 worker, error handling, and panel style cleanly.**
   Read [references/protocol-v2.md](references/protocol-v2.md) for the exact NDJSON request/response contract, panel/surface styling (`catalog` options + host `config.yaml` constraints), `Result` kinds, and all `Node` parameter types/defaults/ranges.
   - Write one JSON object per line to `stdout` and flush after every response; send diagnostics only to `stderr`.
   - Configure the stage panel style via `view.catalog`: choose `layout` (`"list"`, `"list_detail"`, `"grid"`, `"strip"`, `"emoji_grid"`), card sizing/spacing (`columns`, `card_width`, `card_height`, `spacing`), selection styling (`selection_style`: `"border"` | `"fill"` | `"zoom"`), chrome visibility (`show_search`, `show_footer`), and `filters`.
   - **Centered errors + `HOWTO.md` hint:** when a required CLI tool, user daemon, or configuration is missing/failing during `search`, return `{"status": "error", "results": [], "error": "<clear cause>. Press Ctrl+? to view HOWTO."}` (omitting `catalog.empty` so the host renders `error` centered in the panel via `m_stageEmptyLbl`). For `event` failures, return an error `toast` (or a `view` with `results: []` and `catalog.empty` set) that states the cause and suggests pressing `Ctrl+?` to read `HOWTO.md`.
   - Keep rows concise (title + subtitle + short `tag`); remember users with `results.layout: inline` only see `title` + `tag` in standard rows, and `list_detail` puts `result.preview` inside `NodeView` (compact mode, `DetailPanel`'s `Information` footer hidden).
   - Never pass secrets via process `argv`; read/pass sensitive values via `stdin` or environment/files.

6. **Validate and install via `kite` CLI.**
   Run the bundled validator script against the plugin directory (and optionally its compiled binary or entrypoint):
   ```sh
   python3 scripts/verify_plugin.py <path-to-plugin-dir> [--run] [--inline] [--query "10$"]
   ```
   Then test real installation, inspection, and removal through `kite`:
   ```sh
   kite plugin install ./<plugin-id> --build --no-deps
   kite plugin list --type inline   # or --type command
   kite plugin info <plugin-id>
   kite plugin deps <plugin-id>
   kite plugin uninstall <plugin-id>
   ```

7. **Publish for catalog or direct Git install.**
   Users can install the finished plugin directly via:
   - Local path: `kite plugin install ./path/to/<plugin-id> --build`
   - GitHub / subpath: `kite plugin install gh:<owner>/<repo>#plugins/<plugin-id>`
   - Registered source (`catalogue.json` schema 2): `kite source add <name> <url-or-path> && kite plugin install <name>/<plugin-id>`

## References

- API v2 protocol, manifest fields, layouts, and `kite` CLI commands: [references/protocol-v2.md](references/protocol-v2.md)
- Canonical repo docs (when working inside the KITE repo): `docs/PLUGIN_PROTOCOL.md`, `docs/kite-plugin-v2.schema.json`, `docs/cli-refrence.md`
