# KITE Engineering Specification & Roadmap (`SPEC.md`)

**Status:** Active (v0.1 baseline implemented; Phase 1–3 planned)  
**Target Domain:** Linux Systems, DevOps, SRE, and Data Engineering Workbench  
**Architecture:** Rust Core (`libkite_shell.a` + `kite` CLI) + Qt6 Wayland Frontend (`kite-shell`)

---

## 1. Product Thesis & Design Principles

KITE is a **Linux-native engineering command surface**, not a general-purpose desktop widget app. Every architectural decision optimizes for engineers operating across Wayland window managers, terminals, `tmux`, containers, Kubernetes clusters, cloud accounts, and data pipelines.

### Core Invariants
1. **Single-shot UI**: `kite-shell` starts cold per invocation, maps as a Wayland `layer-shell` overlay, and exits immediately upon activation or `Esc`. Persistent background work is strictly limited to headless CLI services (such as `kite clipboard-watch`).
2. **Zero heavy runtimes**: No Electron, Chromium, WebEngine, or Node.js/React runtime. All UI rendering is native Qt6 C++ backed by a static Rust library (`libkite_shell.a`) over C FFI.
3. **Host-enforced security boundaries**:
   - External plugins cannot execute arbitrary host callbacks; they return validated data-only `Action` payloads (`copy`, `open`, `exec`, `activate`, `clipboard`, `web`, `query`, `back`, `noop`).
   - Secrets (`clipboard`, `gopass`, `pinentry-kite`) pass over `stdin` and pipes—never process `argv`.
   - Clipboard capture rejects sensitive MIME hints (`x-kde-passwordManagerHint`, `application/x-password`).
4. **Terminal-native & composable**: KITE complements `tmux`, Neovim, and CLI tools (`kubectl`, `docker`, `systemd`, `duckdb`, `gopass`, `terraform`) instead of replacing them, and provides `kite dmenu` for arbitrary shell scripts.
5. **Keyboard completeness**: Standard and optional modal Vim keybindings are first-class, customizable per mode, and never shadow essential launcher actions.

### Explicit Non-Goals
- **No `@raycast/api` / Node.js React runtime**: Supporting Raycast's TypeScript/React extensions requires maintaining a custom `react-reconciler`, Node runtime overhead, and macOS API shims that conflict with KITE's latency and footprint invariants.
- **No cloud account / telemetry / closed-source sync service**.
- **No consumer widgets** (weather cards, media mini-players, browser bookmark bloat).

---

## 2. Current System Baseline (Implemented)

### 2.1 Rust Core (`src/`)
- **Config & Live Reload (`config.rs`, `defaults.yaml`, `watcher.rs`)**:
  - `DEFAULT_YAML` embedded via `include_str!`; seeded to `~/.config/kite/config.yaml` on initial install/launch if absent.
  - Deep YAML merge with `inotify` watching (`ConfigWatcher`) for live reload of geometry, opacity, `window.blur`, colors, fonts, keybinds, and Vim settings.
- **Search, Ranking & Favorites (`apps.rs`, `ranking.rs`, `favorites.rs`, `commands.rs`)**:
  - Desktop entry scanner + cache, `nucleo-matcher` fuzzy scoring, frecency tracking, aliases, and SQLite-backed favorites (`~/.local/state/kite/favorites.sqlite`).
- **Built-in Clipboard Manager (`clipboard.rs`)**:
  - SQLite (`history.sqlite`) + SHA-256 deduplicated blob store (`blobs/` for images and text ≥ 30,720 bytes) under `~/.local/share/kite/clipboard/`.
  - `kite clipboard-watch` spawns `wl-paste --watch` for text (`text/plain`, `text/uri-list`) and images (`PNG`, `JPEG`, `WEBP`, `GIF`, `BMP`, `TIFF`), parses image dimensions in pure Rust, filters password-manager hints, and supports pinning, deletion, pruning (`max_items`), and clearing.
- **Modal Input & Keybind Engine (`vim.rs`)**:
  - Unified `InputController` supporting Standard mode (`vim.enabled: false` by default) and Modal Vim (`Insert`, `Normal`, `Visual`, `VisualLine`, `Command` `:ex`), plus menu navigation bindings (`FilterMenu`).
- **Plugin Host & Marketplace (`backend.rs`, `catalog.rs`)**:
  - Persistent stdio JSON-RPC workers (`Api2Worker`) for search/tool plugins, catalog fetch/install/update/deps resolution (`kite source`, `kite catalog`, `kite plugin`), and symlink precedence (`~/.config/kite/plugin/` over `~/.local/share/kite/plugins/`).
- **Security & CLI Utilities (`bin/kite.rs`)**:
  - `kite dmenu` wrapper, `pinentry-kite` GPG Assuan protocol loop, `kite clipboard` CLI, and `kite clipboard-watch` systemd user unit.

### 2.2 Qt6 Wayland Frontend (`qt/`)
- Custom `wlr-layer-shell` integration (`kite-layer-shell`) with `xdg-shell` popup fallback.
- Rounded `ext-background-effect-v1` Wayland blur (`WaylandBlurHelper`) synced to `window.blur`, `window.opacity < 1.0`, and `window.radius`.
- Views: Root/Stage `QListView` (List + Grid delegates), `DetailPanel` (text, color swatch, scaled image + metadata), `ActionPalette` (`Ctrl+K`), `FilterMenu` (`/` / `Ctrl+L` / `Ctrl+F`), `MarkdownView` (`HOWTO.md` reader with outline & snippet copy), and `MarketplacePanel` (plugin install + typed settings forms).

---

## 3. Architecture & Protocol Extensions (Phase 1)

To make KITE genuinely powerful for DevOps, SRE, and Data Engineering workflows without sacrificing simplicity, the core host and `plugin_api` need four targeted upgrades:

### 3.1 Generalized `DetailPanel` for All Plugins (`list_detail` layout) — Implemented
- **Implemented baseline**: `DetailPanel` (`qt/src/detail_panel.cpp`) now renders Markdown/key-value/image `preview` nodes for any plugin declaring `layout: "list_detail"` or returning `Result.preview`.
  1. Expose `preview` metadata in `backend.rs` (`BackendResultDto` -> `ResultItem` or `kite_query_preview_json` FFI).
  2. Support structured metadata tables (key/value pairs like `Status`, `Namespace`, `Node`, `Restarts`, `Age`, `Image`) plus syntax-friendly monospaced text/YAML/JSON/Markdown in `DetailPanel` whenever a plugin declares `layout: "list_detail"` or returns a `preview` node.
  3. Lazy-fetch heavy previews on selection change (debounced, matching `scheduleClipboardPreview()`).

### 3.2 Polyglot Native Plugin Workers (`entrypoint` / `command` / `sdk`) — Implemented
- **Implemented baseline**: `Api2Worker` (`src/backend.rs`) spawns NDJSON (`entrypoint` / SDK-inferred) and JSON-RPC 2.0 (`command`) workers across Go, Rust, Zig, Python, or arbitrary executables, with source compilation into `~/.local/share/kite/bin/<id>`.
  1. When `manifest.command` / `manifest.entrypoint` / `manifest.sdk` is specified, spawn or compile that worker directly over stdin/stdout JSON (`{"op": "search", ...}` / `{"op": "event", ...}`).
  2. Keep `python3` + `plugin_api.py` as the zero-boilerplate default when `__init__.py` exists without `command`/`entrypoint`.
  3. Enable high-throughput Rust/Go/Zig binary plugins for heavy infrastructure queries (`kubectl`, `docker`, AWS, DuckDB) with < 5ms response times.

### 3.3 Terminal / `tmux` Execution Action (`exec_terminal`)
- **Current state**: `exec` spawns detached background commands with stdout/stderr redirected to `/dev/null` (`src/backend.rs`), which cannot host interactive commands (`kubectl exec -it`, `ssh`, `docker logs -f`, `psql`, `htop`).
- **Plan**:
  1. Add a host-validated `exec_terminal` action type (`{"type": "exec_terminal", "argv": [...], "cwd": "...", "tmux_mode": "auto|window|pane|external"}`).
  2. Reuse KITE's terminal detector (`find_terminal_emulator()` in `src/config.rs`) and add `terminal.preferred` / `terminal.tmux_integration` config options in `defaults.yaml`.
  3. If `tmux` is active and `tmux_mode` permits, optionally open a new `tmux` window/pane with a descriptive title (e.g. `k8s:pod-name` or `ssh:prod-bastion`); otherwise launch the user's configured terminal emulator (`kitty`, `foot`, `alacritty`, `wezterm`, `ghostty`).

### 3.4 Refreshable & Streaming Tool Views
- **Current state**: Queries only run when the user edits the search box or triggers an action.
- **Plan**:
  1. Allow `BackendQueryResult` to include an optional `refresh_interval_ms` (e.g. `2000` for live container/pod/systemd status) while the stage is active.
  2. Add a `DetailPanel` tail mode (bounded ring buffer, e.g. last 200 lines) for viewing `journalctl` / `kubectl logs` / `docker logs` snapshots with one-key refresh (`Ctrl+R`) or copy-to-clipboard.

### 3.5 Pluggable Inline Input Providers & Developer Transforms
- **Current state**: KITE core provides a generic **API v2 Inline Input Provider** layer (`Command` vs `Command + Inline` plugins via `plugin.json` `"inline"` trigger predicates: `require_digit`, `starts_with`, `contains_any`, `keywords`, `digit_with_any`). Matching plugins fan out concurrently via `std::thread::scope` with configurable deadline (`search.inline.timeout_ms`, default `250ms`); the single highest-priority plugin returning non-empty results renders inline in root search (controlled via `search.inline` and `plugins.<id>.inline` / `inline_priority` in `config.yaml`).
- **Roadmap**: Build fast offline developer/data plugins/calculators subscribing via `"inline"` triggers:
  - **Epoch / Timestamps**: `1732761600`, `now`, `now utc`, `epoch` → ISO-8601 UTC + local + relative delta.
  - **Cron Expressions**: `*/15 * * * *` → human description + next 5 execution timestamps.
  - **Encodings & Tokens**: `b64:<str>`, `jwt:<token>` (decode header & claims safely offline, highlight `exp` status), `url:<str>`, `uuid` / `ulid`.
  - **Networking**: `10.24.0.0/22` → network, broadcast, usable host range, netmask, host count.

---

## 4. Domain Plugin Roadmap (`kite_plugins`, Phases 2–3)

Each plugin follows the `kite_plugins` contract (`plugin.json`, `config.yaml`, `HOWTO.md`, typed settings, explicit CLI dependency checks):

### Phase 2 — Linux & Infrastructure Operator Suite
| Plugin ID | Purpose | Key Actions | Dependencies |
| --- | --- | --- | --- |
| `systemd` | Inspect system & user units (`active`, `failed`, `disabled`) | View status + recent `journalctl` lines in `DetailPanel`; start/stop/restart/reload; tail logs in terminal | `systemctl`, `journalctl` |
| `containers` | Unified Docker / Podman containers, Compose stacks, images | Inspect ports/mounts/env in `DetailPanel`; `exec` shell in terminal/`tmux`; stream logs; start/stop/restart | `docker` or `podman` |
| `kubernetes` | Multi-cluster `kubectl` workbench | Switch context/namespace; search pods/deployments/services/ingresses; preview describe/events/YAML; `logs`, `exec`, `port-forward` | `kubectl` |
| `ssh-tmux` | SSH hosts (`~/.ssh/config`) + active `tmux` sessions/windows | Jump into/attach `tmux` session; open SSH host in terminal or new `tmux` window; copy SSH command/IP | `ssh`, optional `tmux` |
| `git-repos` | Fast workspace/worktree & repo status across configured dirs | Open in `$EDITOR`/terminal, copy branch/remote URL, inspect dirty files/recent commits | `git` |

### Phase 3 — Data Engineering & SRE Telemetry Suite
| Plugin ID | Purpose | Key Actions | Dependencies |
| --- | --- | --- | --- |
| `data-inspector` | Local Parquet / CSV / JSON / DuckDB / SQLite inspector | Preview schema (columns + types), row count, and sample rows in `DetailPanel`; launch interactive `duckdb` / `sqlite3` in terminal | `duckdb` or `sqlite3` |
| `cloud-profiles` | AWS (`~/.aws/config`) & GCP (`gcloud`) profile/project switcher | Switch active profile/SSO login, browse EC2/SSM targets or S3 buckets/URIs, copy `aws`/`gsutil` URIs | `aws` or `gcloud` |
| `ci-pipelines` | GitHub Actions / GitLab CI / Airflow / dbt run status | Filter failing runs/DAGs, inspect step errors in `DetailPanel`, open run URL or re-run | `gh` / `glab` / REST API |
| `terraform` | Terraform / OpenTofu workspace & state browser | Switch workspaces, inspect outputs/resources in `DetailPanel`, copy resource addresses | `terraform` or `tofu` |

---

## 5. Quality, Verification & Performance Targets

### 5.1 Performance Budgets
| Metric | Target |
| --- | --- |
| Cold launch to first painted frame (`kite-shell`) | `< 45 ms` |
| Root app/command filter per keystroke | `< 2 ms` |
| Built-in clipboard list query (500 rows) | `< 10 ms` |
| Persistent API-v2 worker round-trip | `< 15 ms` |

### 5.2 Verification Gates
1. **Rust Core & CLI**: `cargo test --no-default-features --lib --bin kite` (config merge/init, ranking/favorites, clipboard store/dedup/pin/clear/dimensions, Vim/keybind dispatch, catalog safety, Assuan pinentry).
2. **Qt6 UI & FFI**: `KITE_NO_AUTO_WATCH=1 kite-shell --self-test` (ActionPalette, FilterMenu Vim navigation, Ex completions, stage stack Esc handling, dmenu modes, UTF-16 scalar cursor parity, MarkdownView parser/outline).
3. **Plugin Contract**: Standalone tests per plugin under `kite_plugins/plugins/<id>/test/` validating `plugin.json`, `config.yaml`, offline failure messages when CLIs are absent, and `Action` schema compliance.
