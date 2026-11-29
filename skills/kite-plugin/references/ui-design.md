# KITE Plugin UI Design & Component Principles

KITE renders all plugin UI natively inside a crisp, desktop-neutral Qt6 frame (`750x520` default window). Good KITE plugins feel **focused, scannable, and keyboard-first**—never cramped, noisy, or overloaded with redundant widgets.

---

## 1. Know KITE's Exact Renderer Constraints First

Before picking a layout or component, account for how `kite-shell` renders items:

1. **Default `results.layout` is `"inline"` (1-line rows):**
   - In standard `"list"` and `"list_detail"` rows, `ResultDelegate::paintStandardRow` renders **only `icon/glyph` + `title` + `tag` (`subtitle` is hidden unless the user configures `results.layout: stacked`)**.
   - **Rule:** Put essential identifying info in `title` concisely (e.g. `exp · 2026-12-01 (in 2h)`), NOT `title: "exp"` with the value hidden inside `subtitle`!
2. **`expression` triggers KITE's `122px` Math/Conversion Card:**
   - Setting non-empty `expression` on a `"copy"` result triggers `paintMathCard`: a 122px split card (`subtitle` on the left labeled `"Question"` → `→` arrow → `title` in 24px font on the right labeled `"Answer"`).
   - **When to use `expression`:** ONLY for genuine `input → output` calculations or conversions (e.g. `10$ to inr → ₹929.80`, `25 * 4 → 100`, `1732761600 → 2024-11-28 UTC`) where the right side is a short copyable answer.
   - **When NOT to use `expression`:** Do NOT set `expression` on diagnostics, summaries, multi-field tokens, or long status strings—they clip awkwardly inside the 24px `"Answer"` column. Leave `expression` empty so KITE renders a clean standard row.
3. **`list_detail` narrows the list to 40% (~290px):**
   - The left pane only gets ~40% of `window.width`. Long titles (`> ~28–32` chars) get elided (`…`), especially when a `tag` is present.
   - `result.preview` inside `list_detail` renders inside compact `NodeView` (`12px/10px` padding, `DetailPanel` metadata footer hidden).

---

## 2. When to Choose Which View Layout

Suggest and use the **simplest layout** that fits the data:

| Layout (`view.catalog.layout` / `view.nodes`) | Best For | Avoid When |
| --- | --- | --- |
| **`"list"`** (default) | Commands, hosts, bookmarks, concise key-value diagnostics, quick pickers | Items require large multi-line JSON/logs/images to be understood |
| **`"list_detail"`** | Inspecting multi-line previews (pods, diffs, decoded JSON, notes, git commits) alongside a short left-hand selector list | Rows already fit on one line, OR landing/empty states with only 1 instruction row (don't render a 40/60 split screen for a single placeholder row!) |
| **`view.nodes` (no list)** | Interactive forms (login, verify signature, create secret), structured result dashboards, focused summary views | Browsing/filtering many searchable records |
| **`"grid"` / `"strip"`** | Image/wallpaper/media galleries with local thumbnail paths (`keywords: "/abs/path"`) | Text-heavy records without visual thumbnails |

### Better Combinations
- **Filters instead of mixed-category clutter (`catalog.filters`):** If a view mixes sections (e.g. Claims vs Header vs Actions), expose clean tabs via `filters` (`/` or `Ctrl+F`), e.g. `["All", "Claims", "Header", "Raw"]`, rather than jamming `"Copy X"` buttons, summary rows, and raw data into one noisy list.
- **Secondary actions belong in `view.actions` (`Ctrl+K`):** Put secondary operations (`Verify Signature…`, `Copy Header JSON`, `Copy Raw Token`, `Refresh`) in `view.actions` (`Ctrl+K` Action Palette) rather than adding redundant `"Copy …"` rows into the main list.
- **Sub-stages for forms (`push: true`):** Keep inspection clean and open multi-field input workflows (`Verify Signature…`) via `"kind": "activate"` with `"push": true` so `Esc` pops cleanly back to the inspected view without losing the query.

---

## 3. Component-by-Component `Node` Rules

### Containers (`column`, `row`, `form`)
- **`row`:** Only use for horizontal micro-groups: **1–3 `type_label` pills**, **`icon` + short `label`**, or **2 compact buttons**. Never stuff long wrapping text or multiple wide widgets inside a `row`.
- **`column`:** Primary vertical stack (`spacing: 8` in previews, `10–12` in `view.nodes`).
- **`form`:** Built-in card container with `title`, `description`, `error`, and `submit_text`.
  - Use **`props.error`** to report validation/verification errors *inline inside the form* while preserving the user's current `inputs` values!
  - Prefer `form` for multi-field submit actions so pressing `Enter` inside any `text_input` submits cleanly.

### Display Nodes (`label`, `type_label`, `markdown`, `icon`, `image_preview`, `shortcut_hint`)
- **`type_label`:** Compact `11px` pill badge (`VALID`, `EXPIRED`, `HS256`, `Running`). Keep text **1–2 short words**. Never put sentences in `type_label`.
- **`label`:** Plain crisp text (`wrap: true` for descriptions, `wrap: false` next to badges). Great for clean single-line metadata values without heavy scrollboxes.
- **`markdown`:** Renders a `QTextBrowser` with **`minHeight: 140px` in `preview` and `200px` in `view.nodes`**.
  - Use **at most ONE** `markdown` node per preview/view (ideal for formatted JSON/code blocks or `HOWTO`-style sections).
  - Do NOT combine multiple `markdown` blocks or surround a tall `markdown` block with extra cramped containers—doing so produces awkward nested scroll regions.
  - Do NOT repeat identical boilerplate help lines (`Press Enter to copy...`) inside every row's preview; keep previews focused on data.
- **`shortcut_hint`:** ⚠️ **Internal layout warning:** `NodeView` appends a horizontal stretch (`addStretch(1)`) inside `shortcut_hint`'s `HBoxLayout`.
  - Always place `shortcut_hint` **at the end of a `row`** or **on its own line**—NEVER place a `label` *after* `shortcut_hint` inside the same `row`, or the trailing stretch will push the label away cleanly off-alignment.
- **`image_preview`:** Clamped to `360x240` (`preview`) / `560x320` (`view.nodes`). Use `alt` for caption/fallback when missing.

### Input Nodes (`text_input`, `select`, `list`, `button`)
- **`text_input`:** Single-line `QLineEdit` (`Enter` submits the enclosing `form`).
  - **Password/secrets:** Always set `"password": true` for secrets, tokens, API keys, and passphrases.
  - **Multi-line paste caveat:** Single-line `QLineEdit` strips newlines from pasted PEM keys/certs. Either accept whitespace-normalized keys in backend code and mention it briefly, or split short structured inputs.
- **`select`:** Best for fixed small enums (`2–10` items, e.g., algorithm override, environment, region).
- **`list`:** Scrollable chooser (`minHeight: 120px`) inside a `view.nodes` dashboard when users pick among options before pressing a button.
- **`button`:** Use `"variant": "primary"` for the single main CTA, `"danger"` for destructive actions, and `"secondary"` for helper actions.

---

## 4. Inline Root-Search Card Rules (`"op": "inline"`)

When a plugin supports `"command+inline"`:
- Return **1 concise, high-signal row** (at most 2–3 if directly comparable).
- **Never emit `error` strings or error toasts from `"op": "inline"`.** On incomplete, malformed, or non-matching root text, return `{"status": "ok", "results": []}` quietly so normal root search and other plugins aren't disrupted.
- Set `action` (`kind: "copy"` for immediate value copy, or `kind: "activate"` / `push: true` if pressing `Enter` should open the full plugin stage!). Notice: opening the rich stage on `Enter` is often much better than copying raw JSON when the user wants full inspection! Let the user choose this default.

---

## 5. Give Users Full UI Control (`configuration` + `config.yaml`)

Never lock users into one rigid presentation when preferences vary. Expose sensible UI options in `plugin.json` `"configuration"` + `config.yaml` (rendered automatically in **Plugin marketplace → Settings**):

- **Layout choice (`select`):** e.g. `layout_mode` (`"list"` vs `"list_detail"` vs `"cards"`)
- **Row density / labels (`boolean` / `select`):** e.g. show raw timestamps vs relative deltas, compact vs verbose titles
- **Default `Enter` behavior (`select`):** e.g. on inline root match: `"inspect"` (open full plugin stage) vs `"copy_payload"` / `"copy_summary"`
- **Chrome visibility / sizing (`boolean` / `number`):** e.g. card size or showing helper hints
