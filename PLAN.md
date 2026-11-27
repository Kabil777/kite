# Plan: Separate Rust Frontend Launcher & Python Core Plugin Architecture

## Context
KITE currently combines its Wayland desktop UI (PySide6 / Qt6) and backend logic (desktop app scanning, calculation engines, plugin host) in a single Python runtime. Although the resident daemon mode brought hotkey latency down to ~2–6 ms, it maintains ~100–140 MB of RAM in the background.

The goal is to split the architecture into two dedicated repositories:
1. **Frontend (`kite-shell` / new repo)**: A lightweight, native Rust launcher supporting Wayland `wlr-layer-shell` on Hyprland. It natively handles desktop application indexing, fuzzy search, launching, and UI rendering with near-instant cold boot (<10 ms) and **0 MB idle RAM** (or an ultra-light <15 MB idle footprint).
2. **Backend (`kite` / existing repo)**: Retained as the Python core and plugin host. It powers calculation engines (natural math, SymPy, units, datetime, colors, finance), custom plugins, settings management, and the catalog marketplace via standard JSON-RPC.

---

## Approach

### 1. Technology Choices for the Rust Frontend
- **Windowing & Layer-Shell**: `gtk4-rs` + `gtk4-layer-shell`.
  - Native Wayland `zwlr_layer_shell_v1` integration on Hyprland (exclusive keyboard grabs, overlay placement above all windows, multi-monitor focus awareness).
  - Built-in GTK CSS styling matching KITE's dark glass aesthetic (rounded corners, accent borders, translucent surfaces).
  - Built-in freedesktop icon theme loader (`gtk::IconTheme`).
- **Application Indexing & Parsing**:
  - Direct scanning of `/usr/share/applications`, `/usr/local/share/applications`, and `~/.local/share/applications`.
  - Use `freedesktop-desktop-entry` crate to parse `.desktop` entries, `NoDisplay`, `Exec`, and `Icon` keys.
  - Asynchronous background file-watching using `notify` to update the cache when new applications are installed or removed.
- **Fuzzy Search & Ranking**:
  - `nucleo-matcher` (high-performance multithreaded fuzzy matcher from the Helix editor) for sub-millisecond query matching across app names, executables, and keywords.
  - Frecency scoring (combining frequency and recency of app launches).
- **Process Launching**:
  - Launch applications detached via `fork`/`exec` or `gio launch` / `xdg-open` so child apps outlive the launcher.

### 2. Python Backend Integration (Headless Core)
- Add a headless mode to `kite`: `kite query "<input>"` and a lightweight headless socket server (`kite-headless-worker`) that excludes PySide6/Qt6 entirely.
- Cold-start fallback: If no daemon is running and user enters a non-application query (e.g. `52% of 900` or `? weather`), the Rust frontend spawns `kite query --json` or connects to the lightweight socket.
- The wire format follows KITE's existing JSON-RPC 2.0 protocol (`docs/plugin-protocol.md`).

### 3. Unified YAML Configuration (`config.yaml`) & Plugin Integration
- **Shared Configuration Contract**:
  - The Rust frontend reads `main/defaults.yaml` (embedded in the binary via `include_str!`) and merges user overrides from `${XDG_CONFIG_HOME:-~/.config}/kite/config.yaml` using `serde` and `serde_yaml`.
  - Mapped to typed Rust structs:
    - `window`: width, height, padding, radius -> configures GTK Layer-Shell window dimensions and layout.
    - `search`: height, padding, font_family, font_size, placeholder -> styles the search bar widget.
    - `results`: row_height, layout (`inline` vs `stacked`), padding, gap, limit, font_family, font_size -> configures result list rendering.
    - `icons`: theme (e.g., `WhiteSur-dark`), size, search_size -> configures `gtk::IconTheme`.
    - `colors`: background, search, selected, text, muted, border, accent -> dynamically generates GTK CSS styles at runtime.
    - `favorites` & `aliases`: candidate IDs and custom shortcuts (e.g. `cb` -> `cmd:clipboard`) mapped into the root matcher.
    - `plugins`: per-plugin enable flags and configuration dictionaries (`plugins.<id>.enabled`, `plugins.<id>.config.<key>`).
- **Live Configuration Hot-Reload**:
  - Rust uses the `notify` crate to watch `~/.config/kite/config.yaml`.
  - When the user edits `config.yaml` or when KITE's Settings saves new plugin preferences via `main/plugin_settings_store.py`, the Rust frontend detects the change, re-parses the YAML, re-injects dynamic GTK CSS, and refreshes favorites/aliases without restarting the process.
- **Plugin System Compatibility**:
  - Executable and Python plugins defined in `docs/plugin-protocol.md` and `docs/plugin-settings.md` remain fully compatible.
  - Rust launcher passes active plugin configuration snapshots to the backend when routing plugin activation events (`event.payload.settings`).


---

## Architecture Diagram

```
 ┌─────────────────────────────────────────────────────────────┐
 │                Rust Frontend (`kite-shell`)                 │
 │  - Native Wayland wlr-layer-shell overlay (Hyprland)        │
 │  - Instant cold-start (<10 ms) -> 0 MB RAM when closed      │
 │  - Native .desktop indexer, icon resolver & frecency        │
 │  - Sub-millisecond fuzzy search (nucleo-matcher)            │
 │  - Modern UI: Search bar, results list, keyboard navigation │
 └──────────────────────────────┬──────────────────────────────┘
                                │ JSON-RPC / CLI IPC
                                ▼
 ┌─────────────────────────────────────────────────────────────┐
 │              Python Core Backend (`kite`)                   │
 │  - Natural language math, units, datetime, colors, finance  │
 │  - Plugin runtime & marketplace manager                     │
 │  - Headless CLI / daemon mode (no Qt6/PySide6 dependencies) │
 └─────────────────────────────────────────────────────────────┘
```

---

## Repositories & Files to Modify

### 1. New Repository: `/home/kabil/Projects/kite-shell`
- `Cargo.toml`: Package definition with dependencies:
  - `gtk4 = "0.9"`
  - `gtk4-layer-shell = "0.4"`
  - `nucleo-matcher = "0.3"`
  - `freedesktop-desktop-entry = "0.5"`
  - `serde = { version = "1.0", features = ["derive"] }`
  - `serde_yaml = "0.9"`
  - `serde_json = "1.0"`
  - `tokio = { version = "1", features = ["full"] }`
  - `notify = "6.1"`
- `src/main.rs`: Application entry point, layer-shell window configuration, keybinding listeners (`Escape`, `Enter`, `Down`, `Up`).
- `src/config.rs`: YAML config parser, `defaults.yaml` fallback merger, user `~/.config/kite/config.yaml` loader, and live file watcher.
- `src/theme.rs`: Dynamic GTK CSS generator applying colors, typography, borders, and geometry from loaded YAML config.
- `src/apps.rs`: Desktop entry scanner, cache builder, icon resolver, and launcher.
- `src/ranking.rs`: Nucleo fuzzy matcher and frecency score aggregator.
- `src/ui/`:
  - `window.rs`: Layer-shell container, margins, anchors, auto-centering.
  - `search_input.rs`: Search bar text entry with live debounce.
  - `result_list.rs`: Scrollable results list, selection highlight, keyboard navigation.
  - `style.css`: Base GTK CSS theme defining dark palette, border radii, accent focus ring, and typography.
- `src/backend.rs`: IPC client querying the Python backend for calculator results and plugin items with active YAML settings snapshot.
- `README.md` & `Makefile` / `install.sh`: Build instructions and Hyprland keybinding configuration.

### 2. Existing Repository: `/home/kabil/Projects/kite`
- `main/headless.py` (New): Headless CLI entry point that imports `main.core` / `main.calculator` without initializing any Qt modules (`PySide6.QtWidgets`, `QApplication`).
- `main/core.py`: Expose clean entry point `run_headless_query(query_text)` returning serialized JSON matching KITE's standard DTO.
- `install.sh`: Add option to install backend alongside `kite-shell`.
- `tests/check_headless.py` (New): Unit tests verifying headless query parsing and JSON serialization without Qt dependencies.

---

## Reuse of Existing Assets & Protocols
- **Configuration Contract**: `main/defaults.yaml` and `~/.config/kite/config.yaml` schema; persistence via [`main/plugin_settings_store.py`](file:///home/kabil/.local/share/kite/main/plugin_settings_store.py).
- **Wire Protocol**: KITE's existing JSON-RPC 2.0 view envelope (`docs/plugin-protocol.md`).
- **Calculator Logic**: All existing domain engines (`main/calculator.py`, `main/finance.py`, `main/units.py`, `main/datetime_calc.py`, `main/colors.py`) run as-is in the backend.
- **Application Cache Format**: Compatible with `~/.cache/kite/applications.json` defined in [`main/applications.py`](file:///home/kabil/.local/share/kite/main/applications.py#L23-L44).
- **Ranking Concept**: Scoring formula mirroring Flea / KITE root ranking (`examples/rust-ranking`).

---

## Implementation Steps

### Phase 1: Python Core Headless Interface (`kite`)
- [ ] Create `main/headless.py` in `kite` to evaluate queries (math, plugins) and output JSON without loading PySide6.
- [ ] Add `kite query "<query>"` command-line interface.
- [ ] Add test suite `tests/check_headless.py` to verify headless query outputs for math, unit conversions, and errors.

### Phase 2: Scaffold New Rust Repository (`kite-shell`)
- [ ] Initialize git repository at `/home/kabil/Projects/kite-shell`.
- [ ] Create `Cargo.toml` with `gtk4`, `gtk4-layer-shell`, `nucleo-matcher`, `freedesktop-desktop-entry`, `serde`, `serde_yaml`, `notify`.
- [ ] Configure `style.css` with dark glass base styling matching KITE's aesthetics.

### Phase 3: YAML Configuration Engine & Live Hot-Reload (Rust)
- [ ] Define Rust configuration schemas (`WindowConfig`, `SearchConfig`, `ResultsConfig`, `IconsConfig`, `ColorsConfig`, `PluginsConfig`).
- [ ] Implement `src/config.rs`: bundle `main/defaults.yaml`, read and merge `${XDG_CONFIG_HOME:-~/.config}/kite/config.yaml`.
- [ ] Implement `src/theme.rs`: dynamically build and apply GTK CSS rules from the loaded `colors` and `window` configuration.
- [ ] Implement file watcher using `notify` on `config.yaml` for instant live theming and favorites/aliases hot-reloading.

### Phase 4: Desktop Application Engine (Rust)
- [ ] Implement `.desktop` file scanner traversing standard XDG data directories.
- [ ] Extract application name, comment/subtitle, executable, icon name, and keywords.
- [ ] Implement frecency tracking (persisted in `~/.cache/kite/frecency.json`).
- [ ] Implement application launcher via `std::process::Command` (detached).

### Phase 5: UI & Wayland Layer-Shell (Rust)
- [ ] Build Layer Shell window attached to `zwlr_layer_shell_v1` on Hyprland using YAML window geometry.
- [ ] Implement `SearchInput` with autofocus and instant keyboard handling (`Escape` to quit, `Down`/`Up` to select, `Enter` to activate).
- [ ] Implement `ResultList` displaying icon, title, subtitle, and badge with layout controlled by YAML (`inline` vs `stacked`).

### Phase 6: Python Core Integration, Async IPC & Plugin Settings Handshake
- [ ] Implement `backend.rs` in Rust to invoke `kite query` or read from domain socket when input is math or plugin-oriented.
- [ ] Inject current plugin settings snapshot from `config.yaml` (`plugins.<id>.config`) into event payloads sent to the backend.
- [ ] Render calculator/plugin result cards seamlessly below application results.

### Phase 7: Packaging, Install Script & Hyprland Integration
- [ ] Write `install.sh` in `kite-shell` to compile release binary and link to `~/.local/bin/kite-shell`.
- [ ] Document Hyprland keybinding: `bind = $mainMod, SPACE, exec, kite-shell`.
- [ ] End-to-end benchmark: cold-start latency, memory usage, and application launching.

---

## Verification Plan

### Automated Tests
1. **Python Headless Mode**:
   ```bash
   uv run python -m tests.check_headless
   ```
   Validates math calculations, units, and JSON serialization without Qt.
2. **Rust Test Suite**:
   ```bash
   cargo test --manifest-path /home/kabil/Projects/kite-shell/Cargo.toml
   ```
   Validates YAML config parsing/merging, desktop scanner, fuzzy matcher ranking, and IPC serialization.

### Manual & Performance Verification
1. **Cold-Start Latency**:
   - Measure startup time using `hyperfine kite-shell` or internal microsecond timers.
   - Target: First frame rendered in < 15 ms.
2. **Memory Footprint**:
   - Check resident memory using `ps aux | grep kite-shell`.
   - Target: ~15 MB during execution, **0 MB when closed** (process exits on Escape/launch).
3. **YAML Configuration & Dynamic Theming**:
   - Edit `~/.config/kite/config.yaml` (change `colors.accent` or `window.width`).
   - Confirm the launcher hot-reloads the new accent color and window dimensions immediately without restart.
4. **Plugin Configuration Handshake**:
   - Configure a plugin key in `config.yaml` (e.g. `plugins.gopass.config.store: personal`).
   - Confirm backend receives the exact configured setting and filters results accordingly.
5. **Hyprland Layer-Shell Behavior**:
   - Confirm launcher opens centered on the currently focused monitor.
   - Confirm typing works immediately without needing a mouse click (exclusive keyboard grab).
   - Confirm pressing `Escape` closes the launcher immediately.
6. **App Launching**:
   - Search for installed apps (e.g., `firefox`, `kitty`, `code`) and press `Enter`.
   - Confirm app launches properly and survives the launcher's exit.
7. **Calculator Fallback**:
   - Type `25% off $80` or `10ft in m`.
   - Verify calculation result appears in the result list and pressing `Enter` copies the result to clipboard.
