# KITE CLI Reference (`kite` & `kite-shell`)

Complete reference for the `kite` management/utility CLI and `kite-shell` Qt6 Wayland launcher.

---

## Synopsis

```text
kite [COMMAND] [OPTIONS]
kite-shell [OPTIONS]
```

Running `kite` with no arguments launches `kite-shell`.

---

## Launcher & Utilities

| Command | Alias | Description |
| --- | --- | --- |
| `kite` / `kite launch [args]` | — | Launch `kite-shell`, forwarding any extra flags |
| `kite dmenu [options]` | `-d`, `--dmenu` | Read newline-separated items from `stdin` and print selection to `stdout` |
| `kite pinentry` | `pinentry-kite` | Run GPG Assuan pinentry loop over `stdin`/`stdout` |
| `kite clipboard-watch` | — | Run built-in Wayland clipboard watcher (`wl-paste --watch`) |
| `kite clipboard-store --kind <text\|image>` | — | Store a clipboard payload read from `stdin` directly into KITE history |
| `kite help` | `-h`, `--help` | Print CLI summary and exit |

### `kite dmenu` / `kite-shell` Flags

| Flag | Description |
| --- | --- |
| `-d`, `--dmenu` | Enable dmenu mode (reads items from `stdin`) |
| `-p`, `--prompt <TEXT>` / `--prompt=<TEXT>` | Set search bar prompt / placeholder text |
| `-l`, `--lines <N>` / `--lines=<N>` | Display up to `N` result rows |
| `-i`, `--insensitive` | Case-insensitive matching (enabled by default) |
| `--index` | Print 0-based line index instead of matched line text |
| `--only-match` | Disallow submitting free-form text when no item matches |
| `--password` | Mask typed input characters |
| `--self-test` | Run internal Qt6/Rust UI & FFI verification checks and exit |

Example:
```sh
printf "staging\nproduction\n" | kite dmenu -p "Deploy target" --only-match
```

---

## Clipboard History (`kite clipboard`)

History is stored in `$XDG_DATA_HOME/kite/clipboard/` (`~/.local/share/kite/clipboard/`).

| Command | Alias | Description |
| --- | --- | --- |
| `kite clipboard list [query]` | default | List recent clipboard entries (`ID`, `TYPE`, `PREVIEW`) |
| `kite clipboard pin <id>` | — | Toggle pinned state on an entry |
| `kite clipboard delete <id>` | `rm` | Delete a clipboard entry |
| `kite clipboard clear [--all\|-a]` | — | Remove unpinned entries, or all entries with `--all` / `-a` |

---

## Configuration & Themes (`kite config`, `kite theme`)

Config lives at `$XDG_CONFIG_HOME/kite/config.yaml` (`~/.config/kite/config.yaml`).

| Command | Description |
| --- | --- |
| `kite config [effective\|current\|all] [--json]` | Print resolved configuration including core defaults and all installed plugin defaults/overrides (YAML, or JSON with `--json`) |
| `kite config defaults [--json]` | Print raw built-in core + bundled plugin defaults |
| `kite config path` | Print resolved path to `config.yaml` |
| `kite theme list` | List all 12 built-in themes (`default`, `tokyo-night`, `catppuccin-mocha`, etc.) and mark the active theme (`*`) |

---

## Catalog Sources (`kite source`, `kite catalog`)

| Command | Description |
| --- | --- |
| `kite source list` | List configured catalog sources (`SOURCE`, `ENABLED`, `URL / PATH`) |
| `kite source add <name> <url-or-path>` | Validate, index, and save a catalog source (`catalogue.json` URL or local dir/file) into `config.yaml` |
| `kite source remove <name>` | Remove a catalog source from `config.yaml` and clear its cached index |
| `kite source refresh [name]` | Fetch & re-hydrate schema-2 pointer catalogs into `$XDG_CACHE_HOME/kite/catalogs/` |
| `kite catalog list [--source <name>] [--type <command\|inline>]` | List catalog plugins with upstream `plugin.json` version, type (`Command` / `Command + Inline`), and install status |
| `kite catalog search <query> [--source <name>] [--type <command\|inline>]` | Search cached catalog plugins by ID, name, or description |

---

## Plugin Management (`kite plugin`)

Manual symlinks live in `~/.config/kite/plugin/<id>` and always override managed installs in `~/.local/share/kite/plugins/<id>`. Compiled `go`, `rust`, and `zig` SDK plugins build binaries into `~/.local/share/kite/bin/<id>`.

| Command | Description |
| --- | --- |
| `kite plugin list [--type <command\|inline>] [--enabled \| --disabled]` | List installed/linked plugins (`ID`, `VERSION`, `TYPE`, `ENABLED`, `ORIGIN`, `SHORTCUT`, `INLINE`, `PATH`) and active `search.inline` / shortcut conflict notes |
| `kite plugin info <id>` | Show catalog metadata, install location, effective config JSON, and dependency status |
| `kite plugin config <id>` | Print an installed plugin's bundled default `config.yaml` |
| `kite plugin install <target> [flags]` | Install from `<id>`, `<source>/<id>`, local directory (`<path>`), Git URL, or `gh:owner/repo[#subpath]` |
| `kite plugin update [id] [flags]` | Refresh sources and update managed/Git/local plugins when upstream `plugin.json` `"version"` is newer |
| `kite plugin deps <id> [--install] [-y\|--yes]` | Check missing CLI/Python (`pip_requires`) deps or install them |
| `kite plugin uninstall <id>` | Also `remove`: delete managed plugin dir and any compiled binary in `~/.local/share/kite/bin/<id>` |

### Install & Update Flags

| Flag | Description |
| --- | --- |
| `--build`, `--rebuild` | Force recompilation of source plugins (`go`, `rust`, `zig`) |
| `--install-deps`, `--deps` | Automatically proceed to dependency installation (`uv`/`pip` + distro package manager) |
| `--no-deps`, `--skip-deps` | Skip post-install dependency prompt |
| `-y`, `--yes` | Non-interactive confirmation (`yes`) during dependency installation |

Examples:
```sh
kite plugin install calculator --install-deps
kite plugin install gh:Kabil777/kite_plugins#plugins/wallpapers
kite plugin install ./my-plugin --build
kite plugin update go-ports --build --no-deps
```

---

## Plugin SDKs (`kite sdk`)

Supported canonical SDKs: **`rust`** (`rs`), **`go`** (`golang`), **`zig`**, **`python`** (`py`, `python3`).
Installed SDKs live under `$XDG_DATA_HOME/kite-shell/sdk/<lang>/` (overridable via `KITE_SDK_DIR`).

| Command | Alias | Description |
| --- | --- | --- |
| `kite sdk list` | `ls` | List supported SDKs, install status, version, and local path |
| `kite sdk install <lang\|all> [flags]` | — | Install one or all SDKs from local checkout/tarball or GitHub Releases |
| `kite sdk uninstall <lang\|all>` | `remove`, `rm` | Remove installed SDK directory (`~/.local/share/kite-shell/sdk/<lang>`) |
| `kite sdk path <lang>` | — | Print the install directory for `<lang>` |
| `kite sdk new <id> --lang <lang> [flags]` | `init` | Scaffold a runnable API v2 plugin wired to the installed `<lang>` SDK |

### `kite sdk install` Flags

| Flag | Description |
| --- | --- |
| `--source <dir\|url>` | Local directory or `.tar.gz`/`.tgz` archive to install from |
| `--version <tag>` | Specific SDK release version/tag (e.g. `0.2.0` or `sdk-v0.2.0`) |
| `--remote` | Skip local repository checkouts and fetch release tarballs from GitHub |

### `kite sdk new` Flags

| Flag | Description |
| --- | --- |
| `-l <lang>`, `--lang <lang>` | Target SDK language (`rust`, `go`, `zig`, `python`) |
| `-t <type>`, `--type <type>` | Plugin type: `command` (`Command`, default) or `inline` (`Command + Inline` with starter triggers & `expression` handling) |
| `--dir <path>` | Output directory (defaults to `./<id>`) |
| `--with-catalog` | Create/update `catalogue.json` (`schema: 2` pointer `"."` for standalone, or `"./plugins/<id>"` when under `plugins/<id>`) |
| `--with-git` | Generate `.gitignore` (ignores build outputs & `.kite-sdk`) and run `git init` |

---

## Agent Skills (`kite skill`)

Skills follow the open `SKILL.md` standard and install by default into `~/.agents/skills/<name>` (overridable via `KITE_SKILLS_DIR`, `--local` for `./.agents/skills/<name>`, or `--dir <path>`).

| Command | Alias | Description |
| --- | --- | --- |
| `kite skill list [--local] [--dir <path>]` | `ls` | List installed skills (global `~/.agents/skills` and local `./.agents/skills`) |
| `kite skill install [target] [flags]` | `add` | Install KITE's bundled `kite-plugin` skill (default when omitted), local dir, or Git repo |
| `kite skill uninstall [name] [--local] [--dir <path>]` | `remove`, `rm` | Remove `kite-plugin` (default) or a named installed skill |
| `kite skill path [name] [--local] [--dir <path>]` | — | Print the skills directory or installed skill path |

### `kite skill install` Flags

| Flag | Description |
| --- | --- |
| `--local` | Install into `./.agents/skills/` in the current project instead of `~/.agents/skills/` |
| `--dir <path>` | Custom target skills directory (e.g. `~/.claude/skills`) |
| `--remote` | Skip local checkouts/bundles and clone directly from GitHub |

Examples:
```sh
kite skill install kite-plugin
kite skill install kite-plugin --local
kite skill install gh:owner/repo#skills/my-skill
```

---

## Environment Variables

| Variable | Purpose |
| --- | --- |
| `XDG_CONFIG_HOME` | Overrides `~/.config` (`kite/config.yaml`, `kite/plugin/`) |
| `XDG_DATA_HOME` | Overrides `~/.local/share` (`kite/plugins/`, `kite/bin/`, `kite/clipboard/`, `kite-shell/sdk/`) |
| `XDG_CACHE_HOME` | Overrides `~/.cache` (`kite/catalogs/`, thumbnails, icon path cache) |
| `KITE_SDK_DIR` | Overrides SDK root directory (`~/.local/share/kite-shell/sdk`) |
| `KITE_SKILLS_DIR` | Overrides global Agent Skills root directory (`~/.agents/skills`) |
| `KITE_PLUGIN_API_DIR` | Overrides directory containing shared `plugin_api.py` |
| `KITE_NO_AUTO_WATCH` | Disables auto-starting background clipboard/config watchers |
| `KITE_PROFILE_BOOT` | Prints Qt6/Rust startup timing breakdown (`stderr`) |
