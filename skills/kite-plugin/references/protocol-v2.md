# KITE API v2, Panel Style & Node Reference

## 1. `plugin.json` Manifest Fields

| Field | Required | Type & Notes |
| --- | --- | --- |
| `id` | Yes | `string` — lowercase slug matching folder/binary ID |
| `name` | Yes | `string` — display name shown in KITE |
| `version` | Yes | `string` — semver (e.g. `"0.1.0"`); compared by `kite plugin update` |
| `api_version` | Yes | `integer` — must be `2` |
| `sdk` | Conditional | `"go"` \| `"rust"` \| `"zig"` \| `"python"`. Compiled SDKs (`go`/`rust`/`zig`) omit `entrypoint` |
| `entrypoint` | Conditional | `string` or `string[]` for NDJSON worker (required when not using an SDK or `__init__.py`) |
| `command` | Conditional | `string` or `string[]` for JSON-RPC 2.0 worker (`initialize`, `search`, `handle_event`) |
| `description` | Recommended | `string` — shown in Marketplace & `kite catalog list` |
| `icon` | Optional | `string` — freedesktop icon name shown in root search |
| `keywords` | Optional | `string` or `string[]` — extra search keywords in root results |
| `prefix` | Optional | `string` — search-bar prefix shortcut (e.g. `"="`, `"!"`) that opens the plugin directly (user-overridable via `plugins.<id>.prefix`; `;`, `"`, `?` are reserved) |
| `shortcut` | Optional | `string` — keybind shortcut (e.g. `"alt+c"`, `"ctrl+shift+g"`) that opens the plugin stage (user-overridable via `plugins.<id>.shortcut`) |
| `plugin_type` | Optional | `"command"` (default) or `"command+inline"` (also inferred when `"inline"` triggers are defined) |
| `inline` | Optional | `object` — declarative root-search inline subscription: `{enabled, priority, min_chars, debounce_ms, triggers: {require_digit, starts_with, contains_any, keywords, digit_with_any}}` (overridable via `search.inline` / `plugins.<id>.inline`) |
| `glyph` | Optional | `string` — Nerd Font glyph (e.g. `"\uf6ff"`) |
| `requires` | Optional | `string[]` — required CLI binaries |
| `pip_requires` | Optional | `string[]` — required Python packages |
| `packages` | Optional | `object` — distro hints: `{"arch": [...], "debian": [...], "fedora": [...], "opensuse": [...]}` |
| `configuration` | Optional | `object[]` — `{key, label, type, default, ...}` typed setting descriptors |

## 2. Schema-2 `catalogue.json`

Standalone single-plugin repository:
```json
{
  "schema": 2,
  "name": "my-plugins",
  "plugins": {
    "my-plugin": "."
  }
}
```

Multi-plugin repository:
```json
{
  "schema": 2,
  "name": "official",
  "plugins": {
    "my-plugin": "./plugins/my-plugin",
    "external-tool": "gh:owner/repo#subpath"
  }
}
```

## 3. NDJSON Protocol (`stdin` / `stdout`)

Host requests:
- Search: `{"op": "search", "query": "...", "settings": {...}}`
- Inline: `{"op": "inline", "query": "...", "settings": {...}}` (root-search inline query; workers not implementing `inline` may fall back to `search` or return `results: []`)
- Event: `{"op": "event", "result_id": "...", "event": "activate|submit|change|filter", "value": ..., "inputs": {...}, "query": "...", "settings": {...}}`

Plugin view response (`search` or `"type": "view"` on `event`):
```json
{
  "status": "ok",
  "catalog": {
    "layout": "list_detail",
    "placeholder": "Filter items…",
    "empty": "No matches",
    "selection_style": "border",
    "filters": ["All", "Active"]
  },
  "results": [
    {
      "id": "item-1",
      "title": "Primary label",
      "subtitle": "Secondary details",
      "icon": "utilities-terminal",
      "glyph": "\uf120",
      "kind": "copy",
      "value": "text-to-copy",
      "tag": "Tag",
      "preview": {
        "type": "markdown",
        "id": "prev-1",
        "props": { "text": "### Title\n\nDetails" }
      }
    }
  ],
  "nodes": [],
  "actions": [],
  "filters": []
}
```

Event outcome responses:
- `{"type": "ok"}`
- `{"type": "toast", "title": "Done", "body": "Saved", "is_error": false}`
- `{"type": "view", ...}` (same fields as search view response)

Error & daemon conventions:
- **No plugin-managed daemons:** plugins must not spawn, enable, or manage background daemons (handled by the user and documented in `HOWTO.md`).
- **Centered error on `search`:** return `{"status": "error", "results": [], "error": "<cause>. Press Ctrl+? to view HOWTO."}` (do not set `catalog.empty` alongside it, since a non-empty `catalog.empty` takes precedence in the centered label).
- **Action / `event` errors:** return `{"type": "toast", "title": "<Plugin> Error", "body": "<cause> Press Ctrl+? to read HOWTO.", "is_error": true}`, or return `{"type": "view", "results": [], "catalog": {"empty": "<cause> Press Ctrl+? to read HOWTO."}}` to replace the stage with a centered message.

## 4. Configuring Panel Style (`view.catalog` & Host `config.yaml`)

Plugins control **stage layout, card sizing, selection style, search/footer chrome, and split preview** per response via `view.catalog`. Global window frame, colors, blur, and list row density come from the user's `~/.config/kite/config.yaml`.

### 4.1 Per-View Surface & Panel Style (`view.catalog`)

| Key | Type | Default | Accepted Values / Range | Effect on Panel |
| --- | --- | --- | --- | --- |
| `layout` | `string` | `"list"` | `"list"` \| `"list_detail"` \| `"grid"` \| `"strip"` \| `"emoji_grid"` | `"list"`: full-width vertical list; `"list_detail"`: 40% list + 60% right `DetailPanel` (`result.preview`); `"grid"`: wrapping cards; `"strip"`: single-row horizontal carousel; `"emoji_grid"`: square glyph tiles |
| `columns` | `integer` | auto | `1..24` (`grid` auto-calculates `2..5` from viewport width, or clamps explicit to `1..12`; `emoji_grid` falls back to `emoji.columns`) | Column count in `grid` / `emoji_grid` |
| `card_width` | `integer` | auto | `40..2048` px (clamped to viewport; `grid` min `140`, `strip` min `180`) | Card width in `grid` / `strip` |
| `card_height` | `integer` | auto | `40..2048` px (clamped to viewport; `grid` default `0.70 * card_width`, `strip` min `140`) | Card height in `grid` / `strip` |
| `spacing` | `integer` | `0` (`grid`), `12` (`strip`) | `0..128` px | Spacing between cards in `grid` / `strip` |
| `selection_style` | `string` | `"border"` | `"border"` \| `"fill"` \| `"zoom"` | Card selection highlight in `grid` / `strip` (`"border"` outline, `"fill"` background fill, `"zoom"` enlarges selected card) |
| `show_search` | `boolean` | `true` | `true` \| `false` | Show or hide the top search bar for this plugin stage |
| `show_footer` | `boolean` | `true` | `true` \| `false` | Show or hide the bottom footer bar (only shown if host `footer.visible: true`) |
| `placeholder` | `string` | host default | Max `256` chars | Search bar placeholder text while this stage is active |
| `empty` | `string` | `""` | Max `256` chars | Empty-state label shown when `results` is empty |
| `filters` | `string[]` | `[]` | Max `20` items, each max `256` chars | Populates filter menu (`/` / `Ctrl+F`); selecting sends `op: "event"`, `result_id: "catalog"`, `event: "filter"`, `value: "<item>"` |

Example gallery strip panel style:
```json
{
  "layout": "strip",
  "card_width": 260,
  "card_height": 220,
  "spacing": 14,
  "selection_style": "zoom",
  "show_search": false,
  "show_footer": false
}
```

### 4.2 Host Panel Style (`~/.config/kite/config.yaml`)

Plugins **cannot** override outer window chrome or theme palette; users configure these globally:
- `window`: `width` (`750`), `height` (`520`), `padding` (`8`), `radius` (`8`), `opacity` (`0.92`), `blur` (`true`, Wayland `ext-background-effect-v1` when `opacity < 1.0`).
- `results`: `layout` (`"inline"` hides `subtitle` on standard rows; `"stacked"` renders 2-line rows), `row_height` (`48`), `padding` (`12`), `gap` (`0`), `limit` (`60`), `font_family` (`JetBrainsMono Nerd Font`), `font_size` (`16`).
- `theme` & `colors`: `default`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox-dark`, `nord`, `dracula`, `rose-pine`, `kanagawa`, `one-dark`, `everforest-dark`, `solarized-dark`, plus per-key overrides under `colors:` (`background`, `search`, `selected`, `text`, `muted`, `border`, `accent`).
- `footer`: `visible` (`true`), `height` (`46`).

### 4.3 `Result.kind` Actions

- `"copy"` — copies `value` (`string`) to clipboard and closes
- `"open"` — opens file path or URL `value` (`string`) via `xdg-open` and closes
- `"exec"` — spawns command `value` (`string[]` argv preferred, or `string`) detached and closes
- `"web"` — opens web search for `value` (`string`)
- `"query"` — drills into stage query `value` (`string`)
- `"back"` — pops current stage
- `"plugin_action"` (or `"activate"`) — dispatches `op: "event"` back to the plugin (`value`: `{"result_id": "...", "value": ...}`, optional `"push": true` to push a sub-stage)
- `"noop"` — display-only row

## 5. `Node` Types, Parameter Values & Events (`view.nodes` & `result.preview`)

See [ui-design.md](ui-design.md) for when to choose `list` vs `list_detail` vs `view.nodes`, `expression` card caveats, `shortcut_hint` stretch alignment, and exposing user-controlled layout settings.

Every `Node` object accepts:
- `type` (`string`, required)
- `id` (`string`, required, `1..128` chars) — input nodes report their values keyed by `id` in `event.inputs` (`map<string, string>`)
- `props` (`object`, optional) — parameter object documented per type below
- `children` (`Node[]`, optional) — child nodes (`column`, `row`, `form`)
- `events` (`object`, optional) — e.g. `{"submit": {}}`, `{"change": {}}`, `{"activate": {}}`
- `accessibility_label` (`string`, optional, max `512` chars)

Layout padding note: `view.nodes` renders in full `NodeView` (`padX: 24`, `padY: 18`, root `spacing: 12`), while `result.preview` inside `list_detail` renders in compact `NodeView` (`padX: 12`, `padY: 10`, root `spacing: 8`, hiding `DetailPanel`'s `Information` footer).

| `type` | `props` Parameters (`name: type = default` & constraints) | Emitted Events (`events` key → payload) |
| --- | --- | --- |
| `column` | `spacing: int = 8` (clamped `0..48` px); uses `children: Node[]` | — (`VBox`, propagates enclosing `form` `id`) |
| `row` | `spacing: int = 8` (`0..48` px), `align: "left" \| "right" \| "stretch"` (auto-`right` for all-`button` rows, auto-`left` for compact badge/label rows); uses `children: Node[]` | — (`HBox`, propagates enclosing `form` `id`) |
| `form` | `title: string = ""`, `description: string = ""`, `error: string = ""`, `submit_text: string = "Submit"`; uses `children: Node[]` | `{"submit": {}}` → `event: "submit"`, `result_id: form.id`, `inputs: {id: value}` |
| `label` | `text: string = ""`, `wrap: bool = true` | — |
| `type_label` | `text: string = ""` (11px DemiBold badge pill) | — |
| `icon` | `name: string = ""` (icon theme name), `size: int = 28` (clamped `12..128` px) | — |
| `shortcut_hint` | `keys: string = ""` (split on `"+"`, e.g. `"Ctrl+Shift+C"` → keycap pills) | — |
| `markdown` | `text: string = ""` (`QTextBrowser::setMarkdown`; `minHeight: 140` in `preview` / `200` in `view.nodes`) | — |
| `image_preview` | `source: string = ""` (absolute local file path), `alt: string = ""` (caption/fallback; max `360x240` in `preview` / `560x320` in `view.nodes`) | — |
| `text_input` | `text: string = ""`, `placeholder: string = ""`, `password: bool = false` (min height `34` px) | `{"change": {}}` → `event: "change"`, `value: string`, `inputs`; `Enter` submits enclosing `form` |
| `select` | `options: string[] = []`, `value: string = ""` (initial selected option; min height `34` px) | `{"change": {}}` → `event: "change"`, `value: string`, `inputs` |
| `list` | `items: string[] = []`, `value: string = ""` (initial exact-matched item; min height `120` px) | `{"activate": {}}` → `event: "activate"`, `value: string`, `inputs` |
| `button` | `text: string = node.id`, `variant: "primary" \| "danger" \| "secondary" = "secondary"` | `{"activate": {}}` → `event: "activate"`, `inputs` |

Example structured `result.preview` node (using `column` + `row` + `type_label` + `shortcut_hint` + `label` instead of raw Markdown):
```json
{
  "type": "column",
  "id": "prev-1",
  "props": { "spacing": 8 },
  "children": [
    {
      "type": "row",
      "id": "hdr-1",
      "props": { "spacing": 8 },
      "children": [
        { "type": "type_label", "id": "proto", "props": { "text": "TCP" } },
        { "type": "label", "id": "addr", "props": { "text": "127.0.0.1:8080", "wrap": false } }
      ]
    },
    { "type": "shortcut_hint", "id": "hint", "props": { "keys": "Enter" } }
  ]
}
```

## 6. Essential `kite` CLI Commands

```sh
kite sdk list
kite sdk install <go|rust|zig|python|all>
kite sdk new <id> --lang <lang> [--type <command|inline>] [--dir <path>] [--with-catalog] [--with-git]

kite source list | add <name> <url-or-path> | remove <name> | refresh [name]
kite catalog list [--source <name>] [--type <command|inline>] | search <query> [--source <name>] [--type <command|inline>]

kite plugin install <id|source/id|path|git-url|gh:owner/repo[#subpath]> [--build] [--install-deps|--no-deps] [-y]
kite plugin update [id] [--build]
kite plugin list [--type <command|inline>] [--enabled|--disabled] | info <id> | config <id> | deps <id> [--install] [-y] | uninstall <id>

kite skill list | install <name|path|gh:owner/repo[#subpath]> [--local] [--dir <path>] [--remote] | uninstall <name> | path [name]
```
