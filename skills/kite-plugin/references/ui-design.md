# KITE Plugin UI Design & Component Principles

KITE renders all plugin UI natively inside a crisp Qt6 frame (`750x520` default window). Good KITE plugins look **structured, intentional, and uncluttered**—with clear visual hierarchy (`Header → Body → Bottom Actions`), clean alignment, and zero redundant hints or misused widgets.

---

## 1. Know KITE's Exact Renderer Behavior First

Before choosing a layout or `Node` type, account for how `kite-shell` renders every element:

1. **Default `results.layout` is `"inline"` (1-line rows):**
   - In `"list"` and `"list_detail"` rows, `ResultDelegate::paintStandardRow` renders **only `icon/glyph` + `title` + `tag` (`subtitle` is hidden unless the user sets `results.layout: stacked`)**.
   - **Rule:** Put essential identifying info concisely in `title` (e.g. `exp · 2026-12-01 (in 2h)`), NOT `title: "exp"` with the value hidden inside `subtitle`.
2. **`expression` triggers KITE's `122px` Math/Conversion Card:**
   - Non-empty `expression` on a `"copy"` result triggers `paintMathCard`: a 122px split card (`subtitle` on the left labeled `"Question"` → `→` arrow → `title` in 24px font on the right labeled `"Answer"`).
   - **Use `expression` ONLY** for genuine `input → output` calculations/conversions (`10$ to inr → ₹929.80`, `25 * 4 → 100`). Never set `expression` on summaries, token headers, or status text.
3. **`list_detail` narrows the left list to 40% (~290px):**
   - Long titles (`> ~28–32` chars) elide (`…`). Keep left-hand titles short, and render `result.preview` inside compact `NodeView` (`12px/10px` padding; `DetailPanel` metadata footer is hidden).
4. **KITE already renders a native bottom `FooterBar` (`Enter` + `Ctrl+K Actions` + `Esc Back`):**
   - Do **not** add fake `"Esc to go back"` badges or bare `shortcut_hint("Enter")` pills onto every preview/form—they duplicate the host footer bar and clutter the canvas.

---

## 2. Visual Anatomy & Component Placement (`Header → Body → Bottom`)

Inside `view.nodes` and structured `result.preview`, `NodeView` stacks widgets top-to-bottom and pushes content upward (`addStretch(1)` at the bottom of the root `QVBoxLayout`). **Never scatter buttons, badges, or labels randomly in the middle or top.** Follow this strict 3-zone structure:

```text
┌───────────────────────────────────────────────────────────┐
│  1. HEADER ZONE (Top)                                     │
│     • Short title / heading OR compact 1-row pill group   │
│     • Max 2–3 short status pills (no instructions)        │
├───────────────────────────────────────────────────────────┤
│  2. BODY ZONE (Middle)                                    │
│     • Main metadata labels OR 1 focused markdown/code     │
│     • OR a self-contained form / input controls           │
├───────────────────────────────────────────────────────────┤
│  3. ACTION / FOOTER ZONE (Bottom ONLY)                    │
│     • Bottom-right action buttons: [Secondary] [Primary]  │
│     • OR 1 concise bottom hint row (only if non-obvious)  │
└───────────────────────────────────────────────────────────┘
```

### Placement Rules (Critical)
- **Buttons ALWAYS belong at the bottom:**
  - Group action buttons in a **single `row` at the very bottom** of the `column` / `view.nodes` (primary CTA last, e.g. `[Back/Clear, Apply/Verify]`). `NodeView` automatically right-aligns button rows (`align: "right"` default when all children are buttons).
  - Inside a `form`, **do not** add another submit button—use `form.props.submit_text`, which KITE automatically places at the bottom-right of the bordered card.
  - **Never** place buttons at the top, between metadata labels, or inside list previews when `Enter` (`Copy` / `Activate`) or `Ctrl+K` (`view.actions`) already executes the action.
- **Labels and Pills belong in clear zones—not floating everywhere:**
  - Put status badges (`HS256`, `VALID`, `ACTIVE`) in **one** header `row` (`[type_label, type_label]`, left-aligned cleanly—`NodeView` automatically keeps non-expanding badge rows compact on the left).
  - **Never** float orphaned pills above a `form` card (`"Token alg: HS256"`, `"Esc to go back"` above the card). Put form context inside `form.props.title` and `form.props.description`.
  - Keep metadata lines tidy: prefer `label` (`"Issued: 2026-11-29 UTC (2m ago)"`) over mixing multi-line raw dumps with badges and shortcut pills.
  - Put multi-line JSON/code/tokens inside **one** `markdown` block (```json``` fence), NOT raw unformatted strings packed into `label`.
- **Keyboard hints (`shortcut_hint`) go at the bottom or are omitted:**
  - `shortcut_hint` appends a trailing stretch (`addStretch(1)`). Always put `shortcut_hint` **at the end** of a bottom `row` after a short `label` (`[label("Verify signature"), shortcut_hint("Ctrl+Shift+V")]`) or on its own bottom line.
  - Never put bare `shortcut_hint("Enter")` alone with no text—KITE's `FooterBar` already shows the primary `Enter` action.

---

## 3. Exact Component Rendering Guide (`Node` Behavior in Qt6)

| Component | How Qt6 Renders It | Proper Use | Improper Use (Avoid) |
| --- | --- | --- | --- |
| **`column`** | `QVBoxLayout` (`spacing: 8` preview, `10–12` `view.nodes`), `0` inner margins | Vertical grouping of Header / Body / Bottom Action zones | Deeply nested empty columns or single-child wrappers |
| **`row`** | `QHBoxLayout`. **All-button rows** auto-right-align; **badge/label rows** auto-left-align; `align: "left" \| "right" \| "stretch"` overrides | `[type_label, type_label]` in Header, `[Secondary, Primary]` `button`s at Bottom, or `[label, shortcut_hint]` at Bottom | Mixing wrapping paragraphs + badges + buttons in one `row`; placing a `label` *after* `shortcut_hint` |
| **`type_label`** | `11px` rounded pill badge (`QSizePolicy::Maximum`) | **1–2 word** status/type tag (`VALID`, `EXPIRED`, `HS256`, `TCP`) | Putting sentences or hints (`"Esc to go back"`) inside pills |
| **`label`** | Plain `13px` `QLabel` (`wrap: true` by default) | Crisp 1–2 line summary/field values (`"Subject: alice"`, `"Issued: 2m ago"`) | Dumping raw formatted JSON, multi-line secrets, or huge Base64 strings without truncation or markdown framing |
| **`markdown`** | `QTextBrowser` with **`minHeight: 140px` (`preview`) / `200px` (`view.nodes`)** and internal scrollbar | **Max 1** focused block for formatted JSON/code snippets, tabular/structured text, or rich inspection | Using `markdown` just to show 1–2 lines of plain text, or stacking 2+ `markdown` widgets (causes nested scrolling) |
| **`button`** | `QPushButton` (`primary` uses accent fill, `danger` red tint, `secondary` subtle border) | Bottom-right action bar (`view.nodes` footer), max 1 `primary` + 1 optional `secondary`/`danger` | Placing buttons above content, mid-form, or inside `result.preview` instead of `Ctrl+K` actions / `Enter` |
| **`form`** | Rounded bordered card (`#kiteNodeForm`) with `title`, `description`, red inline `error` banner, children, and bottom-right accent submit button | Multi-input workflows (login, signature verification, create entry); re-return with `props.error` + preserved `inputs` | Floating badges above `form`, or duplicating `form.props.submit_text` with an extra `button` child |
| **`shortcut_hint`** | Bordered keycap pills split on `"+"` (`Ctrl`, `Shift`, `V`) + trailing stretch | Bottom row after a descriptive `label` for secondary `Ctrl+K` / stage shortcuts | Placing alone (`"Enter"`) with no label, placing before a label, or using `type_label` for shortcuts |
| **`text_input`** | `34px` single-line `QLineEdit` (`Enter` submits enclosing `form`; strips newlines on paste) | Short inputs, passwords/secrets (`password: true`), whitespace-tolerant PEM keys | Multi-line prose editing; omitting `password: true` for secrets/keys |
| **`select` / `list`** | `34px` `QComboBox` / `120px` `QListWidget` | Fixed small enums (`select`) or scrollable picker (`list`) inside `view.nodes` | Giant dropdowns (`> 12` options) where root `list` search works better |
| **`image_preview`** | Scaled `QPixmap` (`360x240` preview / `560x320` `view.nodes`) + centered `alt` caption | Local image inspection | Remote URLs (expects local absolute file paths) |

---

## 4. Choosing the Right Overall Layout

| Layout | Best For | Avoid When |
| --- | --- | --- |
| **`"list"`** | Fast scanning of commands, key-value claims, hosts, files; full ~730px width | Items require multi-line JSON, diffs, or images to interpret |
| **`"list_detail"`** | Inspecting rich multi-line previews (`result.preview`) next to a short selector list (≤30 chars/row) | Landing states with 1 instruction row, or simple 1-line records |
| **`view.nodes`** | Dedicated forms (`form`), structured dashboards, or single-object inspectors where list selection isn't needed | Searching/filtering many records |
| **`"grid"` / `"strip"`** | Local image/media galleries (`keywords: "/abs/path"`) with `"zoom"` / `"border"` / `"fill"` | Text records |

### Keep Lists Clean With Filters & Action Palette
- **`catalog.filters` (`Ctrl+F` / `/`):** Split categories (`["All", "Claims", "Header", "Raw"]`) into filter tabs instead of crowding everything into one huge list.
- **`view.actions` (`Ctrl+K`):** Put secondary operations (`Verify Signature…`, `Copy Header JSON`, `Copy Raw`, `Refresh`) into the Action Palette instead of cluttering the list with extra `"Copy …"` rows.
- **Landing / empty query state:** Never render a 40/60 `list_detail` split for a single placeholder row. Use clean `"list"` with 1–2 immediate actions (or direct `view.nodes` form/empty hint).
- **Inline root search (`"op": "inline"`):** Return **1 concise row** (or `[]` quietly—never error cards/toasts). Let users configure whether `Enter` copies a value or opens the full stage.

---

## 5. Give Users Full Control Over UI (`configuration` + `config.yaml`)

Expose layout and display preferences in `plugin.json` `"configuration"` + `config.yaml` (**Plugin marketplace → Settings**):
- **`layout_mode` (`select`):** e.g. `["list_detail", "list"]` (or `"cards"`)
- **Row / detail density (`select` / `boolean`):** e.g. timestamp format, raw segments visibility, preview verbosity
- **Inline `Enter` behavior (`select`):** e.g. `"open_stage"` vs `"copy_value"`
- **Chrome toggles (`boolean`):** hide helper hints / adjust strip or grid card size
