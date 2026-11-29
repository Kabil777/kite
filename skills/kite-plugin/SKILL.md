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
  version: "1.2.0"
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

2. **Consult the user on UI needs, suggest layout + component placement, and give user control.**
   Never pick a layout, split preview, button bar, or node tree blindly. Before writing handlers, ask the user (via `ask_user` / multiple-choice or direct questions) and propose concrete defaults for:
   - **Primary view layout** (explain trade-offs and offer alternatives):
     - **`list`** — full-width scannable rows + `filters` (`Ctrl+F`) + `Ctrl+K` `actions`.
     - **`list_detail`** — 40% left list (`<= 30` chars/row) + 60% right `DetailPanel` (`result.preview`); suggest only when items need multi-line JSON/logs/images (never for empty/1-row landing screens).
     - **`view.nodes`** — full-width `Header → Body → Bottom Actions` interactive view or `form` card.
     - **`grid` / `strip`** — thumbnail gallery with `selection_style` (`"zoom"` | `"border"` | `"fill"`).
   - **Component placement & landing behavior:**
     - Where primary/secondary actions live: **bottom action bar** (`row` of buttons at the bottom, or `form.submit_text`), **`Ctrl+K` Action Palette** (`view.actions`), or direct row `Enter` action.
     - What the empty landing state shows (`clean placeholder` vs `quick action rows` vs `direct form`).
     - Inline `Enter` action (if `Command + Inline`): copy primary result vs open the full plugin stage.
   - **Expose UI controls to the user:** Ask which UI options should be customizable in `plugin.json` `"configuration"` + `config.yaml` (`layout_mode`, compact vs detailed labels, showing/hiding raw sections or hints, card sizing) so the user keeps full control from **Plugin marketplace → Settings** or `config.yaml`. Follow any explicit placement, badge, or layout instructions the user gives.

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
   - **Follow strict 3-zone placement (`Header → Body → Bottom Actions`):** Put status `type_label` pills (1–2 words only) in **one** header row; put main content/metadata/`form` in the middle; place all `button`s in a **single bottom `row`** (or `form.props.submit_text`)—never scatter buttons/pills at the top above a `form` or between labels, never use `type_label` for shortcuts like `"Esc to go back"`, and never put bare `shortcut_hint("Enter")` pills when KITE's `FooterBar` already displays the primary action.
   - **Use `Node` primitives accurately:** `label` for crisp metadata, max **1** `markdown` block (`minHeight: 140–200px`) for multi-line JSON/code, `shortcut_hint` only at the end of a bottom row after text (since it appends a stretch), and silent `results: []` on incomplete/invalid `"op": "inline"` input.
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
