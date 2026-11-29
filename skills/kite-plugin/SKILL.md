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
  version: "1.1.0"
---

# KITE Plugin Authoring & CLI Packaging

Build KITE API v2 plugins that compile cleanly, render natively with intentional UI in `kite-shell`, and install/update seamlessly through `kite plugin` and `kite source`.

## Workflow

1. **Check installed SDKs & read UI guidelines first.**
   Read [references/ui-design.md](references/ui-design.md) and [references/protocol-v2.md](references/protocol-v2.md) before designing views. Check installed SDKs:
   ```sh
   kite sdk list
   ```
   If the target language (`go`, `rust`, `zig`, or `python`) is missing, install it:
   ```sh
   kite sdk install <lang>   # or `kite sdk install all`
   ```

2. **Consult the user on UI needs, suggest a layout, and give user control.**
   Never pick a layout, split preview, or node tree blindly. Before writing handlers, ask the user (via `ask_user` / multiple-choice or direct questions) and suggest the best-fitting layout for their workflow while offering clear alternatives:
   - **Suggest & confirm primary view layout:**
     - **`list`** (full-width rows + `filters` + `Ctrl+K` `actions`) — best for fast scannable items, key-value diagnostics, commands, or filtered records.
     - **`list_detail`** (40% left list + 60% right `DetailPanel`) — suggest only when items need multi-line JSON/logs/diffs/image previews; never force `list_detail` on empty/single-row screens.
     - **`view.nodes`** (full-width form/dashboard) — best for multi-field inputs (e.g. token + secret forms) or focused card layouts.
     - **`grid` / `strip`** — best for visual media thumbnails with `selection_style` (`"zoom"` | `"border"` | `"fill"`).
   - **Ask about chrome, landing state, and interactions:**
     - What should appear when the search input is empty (clean placeholder vs quick actions vs direct `form`)?
     - Should secondary actions live in `Ctrl+K` (`view.actions`) and category tabs in `Ctrl+F` (`catalog.filters`) instead of cluttering the main list?
     - If `Command + Inline` is enabled, should pressing `Enter` on the inline card copy a value or open the full plugin stage?
   - **Expose UI controls to the user:** Ask whether the user wants runtime UI settings in `plugin.json` `"configuration"` + `config.yaml` (e.g. layout switcher `list` vs `list_detail`, compact vs detailed rows, inline `Enter` action, hiding/showing chrome) so they have full control over the UI from **Plugin marketplace → Settings** or `~/.config/kite/config.yaml`. If the user specifies custom row formats, badges, or components, follow their layout exactly.

3. **Scaffold the plugin.**
   Use `kite sdk new` instead of writing boilerplate by hand:
   ```sh
   kite sdk new <plugin-id> --lang <go|rust|zig|python> [--type <command|inline>] --with-catalog --with-git
   ```
   - `--type` (`command` default, or `inline` for `Command + Inline` plugins with starter `"inline"` triggers + `inline` handler).
   - `--with-catalog` writes/updates `catalogue.json` (`"schema": 2` pointer `"."` for standalone repos or `"./plugins/<id>"` inside a `plugins/` monorepo).
   - `--with-git` creates `.gitignore` (ignoring compiled artifacts and `.kite-sdk`) and runs `git init`.

4. **Verify required package files.**
   Every distributable plugin directory should contain:
   - `plugin.json` — valid manifest (`id`, `name`, `version`, `api_version: 2`, `sdk` or `entrypoint`/`command`).
   - `config.yaml` — default `enabled: true` and default settings block matching `configuration` keys in `plugin.json`.
   - `HOWTO.md` — short in-app guide shown on `Ctrl+?` inside `kite-shell` (triggers, shortcuts, settings, dependencies).
   - `README.md` — overview, prerequisites, `kite plugin install` command, config options, and uninstall instructions.
   - Tests (e.g., `test/check_<id>.py`) mocking external CLIs/stores so tests never touch live user data.

5. **Follow critical `plugin.json` rules.**
   - **Compiled SDKs (`"sdk": "go" | "rust" | "zig"`):** omit `"entrypoint"`. `kite plugin install` compiles the source during staging into `~/.local/share/kite/bin/<id>`.
   - **Python SDK (`"sdk": "python"`):** omit `"entrypoint"` when using `__init__.py` (`python3 -m plugin_api`), or set `"entrypoint": ["python3", "plugin.py"]` for standalone scripts.
   - **Plugin type (`"plugin_type"` & `"inline"`):** plugins default to **`Command`** (`"command"`, opened via command palette, `prefix`, or `shortcut`). To also subscribe to root-search inline queries (**`Command + Inline`**), set `"plugin_type": "command+inline"` and declare `"inline": {enabled, priority, min_chars, debounce_ms, triggers: {require_digit, starts_with, contains_any, keywords, digit_with_any}}` (Python plugins can implement `def inline(query, host)` and return `calc_result(...)` / `Result(..., expression=...)`; Go/Rust/Zig `serve` callbacks receive `"op": "inline"` automatically).
   - **Versioning:** always keep `"version"` as semver (e.g. `"0.1.0"`). `kite plugin update` compares installed vs upstream `plugin.json` `"version"` directly (no Git tags required).
   - **Dependencies:** declare CLI tools under `"requires"`, Python packages under `"pip_requires"`, and optional distro package mappings under `"packages"` (`arch`, `debian`, `fedora`, `opensuse`) so `kite plugin install --install-deps` / `kite plugin deps <id> --install` can install them.
   - **No daemon management by plugins:** never install binaries, modify compositor/user configs, or auto-start/manage background daemons (such as `awww-daemon`) from a plugin. Background services must be started and managed by the **user**, and documented in `HOWTO.md` and `README.md`.

6. **Implement the API v2 worker and intentional UI components cleanly.**
   Read [references/ui-design.md](references/ui-design.md) and [references/protocol-v2.md](references/protocol-v2.md) for component-selection rules, layout trade-offs, and exact `Result`/`Node` parameters.
   - Write one JSON object per line to `stdout` and flush after every response; send diagnostics only to `stderr`.
   - **Respect `Result` row rules:** KITE defaults to `results.layout: inline`, which hides `subtitle` on standard rows—keep primary info in `title` (`<= 30` chars in `list_detail`) + short `tag`. **Only** set `expression` on genuine `input → answer` calc/conversion cards (never on non-math summaries, or `paintMathCard` clips into a 2-column `"Question → Answer"` card).
   - **Use `Node` primitives accurately:** keep `row` compact (`type_label` pills + short `label`); put `shortcut_hint` on its own row or at the end of a `row` (it appends a stretch); use at most one `markdown` node per preview (`minHeight: 140–200px`); never return error strings/toasts from `"op": "inline"` (return `results: []` on non-matching/incomplete inline text).
   - **Centered errors + `HOWTO.md` hint:** on Command-stage `search` errors (missing CLI/daemon/bad input), return `{"status": "error", "results": [], "error": "<clear cause>. Press Ctrl+? to view HOWTO."}` (omitting `catalog.empty`). For `event`/form failures, return `form` with `props.error` (preserving `inputs`) or an error `toast`.
   - Never pass secrets via process `argv`; use `password: true` on secret `text_input` nodes and pass values via `stdin`/env/files.

7. **Validate and install via `kite` CLI.**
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

8. **Publish for catalog or direct Git install.**
   Users can install the finished plugin directly via:
   - Local path: `kite plugin install ./path/to/<plugin-id> --build`
   - GitHub / subpath: `kite plugin install gh:<owner>/<repo>#plugins/<plugin-id>`
   - Registered source (`catalogue.json` schema 2): `kite source add <name> <url-or-path> && kite plugin install <name>/<plugin-id>`

## References

- UI layout & component design principles: [references/ui-design.md](references/ui-design.md)
- API v2 protocol, manifest fields, layouts, and `kite` CLI commands: [references/protocol-v2.md](references/protocol-v2.md)
- Canonical repo docs (when working inside the KITE repo): `docs/PLUGIN_PROTOCOL.md`, `docs/kite-plugin-v2.schema.json`, `docs/cli-refrence.md`
