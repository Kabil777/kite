# KITE Plugin UI & Worker Protocol (API v2)

KITE renders **all UI natively in Qt6** (`LauncherWindow`, `QListView`, `ResultDelegate`, `DetailPanel`, `NodeView`, `ActionPalette`). Plugins in **any language** (`go`, `rust`, `zig`, `python`, or any executable speaking NDJSON/JSON-RPC) communicate with the host purely via JSON over `stdin` / `stdout`—no Qt bindings or shared libraries required.

---

## 1. Manifest (`plugin.json`)

Every plugin lives in its own directory (`~/.config/kite/plugin/<id>/` or `~/.local/share/kite/plugins/<id>/`) containing a `plugin.json`:

```json
{
  "id": "my-tool",
  "name": "My Tool",
  "api_version": 2,
  "entrypoint": ["./bin/my-tool"],
  "glyph": "\uf120",
  "configuration": [
    {
      "key": "endpoint",
      "label": "API Endpoint",
      "type": "text",
      "default": "http://localhost:8080"
    }
  ]
}
```

### Entrypoint modes
All interactive plugins run as child processes speaking one of the two wire protocols below (`"sdk": "go" | "rust" | "zig"` plugins omit `"entrypoint"` and compile on install into `~/.local/share/kite/bin/<id>`; Python plugins with `"sdk": "python"` or `__init__.py` infer `python3 -m plugin_api`):

1. **`"entrypoint"`** (string or `[cmd, ...args]`):
   Spawns a persistent child process speaking **NDJSON** (1 JSON object per line on `stdin`/`stdout`; logs on `stderr`). Relative executables resolve inside the plugin directory, and `KITE_PLUGIN_ID`, `KITE_PLUGIN_DIR`, `KITE_SDK_DIR`, and `PYTHONPATH` are passed in env.
   - Python plugins using [`plugin_api.py`](file:///home/kabil/Projects/kite_plugins/plugin_api.py) declare `"sdk": "python"` (or omit `"entrypoint"` when `__init__.py` exists), or run standalone scripts with `"entrypoint": ["python3", "main.py"]`.
   - Compiled SDK plugins (`examples/go-ports`) declare `"sdk": "go" | "rust" | "zig"` cleanly with no `"entrypoint"` field.
2. **`"command"`** (string or `[cmd, ...args]`):
   Spawns a persistent child process speaking **JSON-RPC 2.0** (`initialize`, `search`, `handle_event`) for compatibility with JSON-RPC child workers.

### Inline Root-Search Providers (`"plugin_type"` & `"inline"`)
Every plugin opens as a **Command** view (via command list, prefix, or shortcut). Plugins with `"inline"` triggers have type **`Command + Inline`** (`"plugin_type": "command+inline"`) and also respond inline in root search when typed input matches declarative predicates—only plugins whose triggers match are woken up:

```json
{
  "plugin_type": "command+inline",
  "inline": {
    "enabled": true,
    "priority": 100,
    "min_chars": 2,
    "debounce_ms": 40,
    "triggers": {
      "require_digit": false,
      "starts_with": ["b64:", "jwt:"],
      "contains_any": ["+", "-", "*", "/", "^", "%", "=", "$"],
      "keywords": ["usd", "inr", "contrast"],
      "digit_with_any": [" in ", " to ", "usd", "px"]
    }
  }
}
```
- Matching plugins are fanned out concurrently with a bounded per-worker deadline (`search.inline.timeout_ms`, default `250ms`), and only the **single highest-priority** plugin returning non-empty results answers the root query (with optional `"expression"` on result rows for native math/card rendering).
- Configure conflict resolution and behavior in `~/.config/kite/config.yaml`:
  - `search.inline.enabled`: global enable/disable for inline root queries.
  - `search.inline.provider`: pin one **`Command + Inline`** plugin ID so no other plugin runs inline.
  - `search.inline.priority`: ordered list of plugin IDs to break overlaps deterministically without editing plugin files.
  - `plugins.<id>.inline: false` / `plugins.<id>.inline_priority`: per-plugin overrides.

---

## 2. NDJSON Protocol (`"entrypoint"`)

### Host → Plugin (`stdin`)

- **Search**:
  ```json
  {"op": "search", "query": "pods", "settings": {"namespace": "prod"}}
  ```
- **Inline** (sent when root input matches `"inline.triggers"`):
  ```json
  {"op": "inline", "query": "10$ in inr", "settings": {"base_currency": "INR"}}
  ```
- **Event** (result activation, filter selection, menu action, or interactive `Node` event):
  ```json
  {
    "op": "event",
    "result_id": "create-form",
    "event": "submit",
    "value": "",
    "inputs": {"entry": "work/db", "password": "secret"},
    "query": "",
    "settings": {}
  }
  ```

### Plugin → Host (`stdout`)

#### A. View Response
Return a list/grid/carousel (`results`), a split preview pane (`layout: "list_detail"` + `result.preview`), or an interactive component view (`nodes`):

```json
{
  "status": "ok",
  "catalog": {
    "layout": "list_detail",
    "placeholder": "Search services…",
    "empty": "No matching services",
    "selection_style": "border"
  },
  "results": [
    {
      "id": "svc:api",
      "title": "api-gateway",
      "subtitle": "healthy · 3 replicas",
      "icon": "network-server",
      "kind": "copy",
      "value": "https://api.internal",
      "tag": "Service",
      "preview": {
        "type": "markdown",
        "id": "preview-api",
        "props": {"text": "## api-gateway\n\n- Status: **Running**\n- Latency: `12ms`"}
      }
    }
  ],
  "nodes": [],
  "actions": [
    {
      "id": "refresh",
      "title": "Refresh",
      "shortcut": "Ctrl+R",
      "action_type": "plugin_action",
      "action_value": {"result_id": "refresh", "value": ""}
    }
  ],
  "filters": ["All", "Healthy", "Degraded"],
  "error": null,
  "toast": null
}
```

> On `"op": "event"`, include `"type": "view"` (or return `"type": "toast"` / `"type": "ok"`):
> ```json
> {"type": "toast", "title": "Saved", "body": "Entry created", "is_error": false}
> ```

---

## 3. Shared Surface Options (`catalog`)

All fields are optional; omit defaults to keep payloads minimal. Plugins **never** resize or span past the user's configured launcher window (`window.width` × `window.height`).

| Field | Values | Meaning |
| --- | --- | --- |
| `layout` | `"list"` \| `"grid"` \| `"strip"` \| `"list_detail"` \| `"emoji_grid"` | Shared container layout mode |
| `columns` | `1..24` | Grid / strip column count |
| `card_width` | `40..2048` (clamped to viewport) | Card width in `grid` / `strip` |
| `card_height` | `40..2048` (clamped to viewport) | Card height in `grid` / `strip` |
| `spacing` | `0..128` | Spacing between cards |
| `selection_style` | `"border"` \| `"fill"` \| `"zoom"` | Selected card treatment |
| `show_search` | `boolean` | Show or hide top search bar |
| `show_footer` | `boolean` | Show or hide bottom footer bar |
| `placeholder` | `string` | Search input placeholder |
| `empty` | `string` | Empty-state hint |
| `filters` | `string[]` | Dropdown filter pills (triggers `result_id: "catalog"`, `event: "filter"`) |

---

## 4. Result Actions (`kind`)

- `"copy"` — copy `value` (string) to clipboard and close
- `"open"` — open file or URL `value` via `xdg-open` and close
- `"exec"` — spawn command argv array/string `value` detached and close
- `"web"` — open web search for `value`
- `"back"` — pop current stage
- `"query"` — drill into stage query `value`
- `"plugin_action"` (or `"activate"`) — dispatch `op: "event"` back to the plugin (`value`: `{"result_id": "...", "value": ...}`, optional `"push": true` to push a sub-stage)
- `"noop"` — display-only row

---

## 5. Declarative UI Components (`Node`)

Used in `view.nodes` (interactive forms/views) and `result.preview` (`list_detail` split preview pane):

```json
{
  "type": "form",
  "id": "create-form",
  "props": {
    "title": "Create Entry",
    "description": "Fill in fields below.",
    "error": "",
    "submit_text": "Save"
  },
  "events": {"submit": {}},
  "children": [
    {"type": "label", "id": "lbl-1", "props": {"text": "Name"}},
    {"type": "text_input", "id": "name", "props": {"text": "", "placeholder": "e.g. prod-db"}},
    {"type": "text_input", "id": "secret", "props": {"placeholder": "Token", "password": true}}
  ]
}
```

### Supported `Node.type` primitives

| Type | Props | Emitted Events |
| --- | --- | --- |
| `column` / `row` | `spacing` | — (accepts `children`) |
| `form` | `title`, `description`, `error`, `submit_text` | `submit` (sends all child `inputs`) |
| `label` | `text`, `wrap` | — |
| `type_label` | `text` | — |
| `icon` | `name`, `size` | — |
| `shortcut_hint` | `keys` | — |
| `markdown` | `text` | — |
| `image_preview` | `source` (absolute local path), `alt` | — |
| `text_input` | `text`, `placeholder`, `password` | `change` |
| `select` | `options` (`string[]`), `value` | `change` |
| `list` | `items` (`string[]`), `value` | `activate` |
| `button` | `text`, `variant` (`"primary"` \| `"danger"` \| `"secondary"`) | `activate` (sends `inputs`) |
