# Gopass plugin integration

**Using Passwords? Start with [HOWTO.md](HOWTO.md).** KITE displays that task-first user guide in How to. This file covers installation and developer details.

## Install the example

For a development checkout, run `bash install.sh --link-example gopass` from KITE's root. This explicitly links the installed package to canonical example source and retains an existing package in a private backup. Alternatively install this complete directory under `~/.local/share/kite/plugins/gopass/`. Do not hand-maintain both copies.

Packages you author can instead live directly under `~/.config/kite/plugin/gopass/`; remove a conflicting installed copy/link first. Keep `plugin.json`, `__init__.py`, `backend.py` and `HOWTO.md` together. Restart KITE for discovery changes. This package uses API v2 and requires systemd user/cgroup containment. Plugins still have your user privileges; review them before installing.

Gopass must already be installed and configured. To select a mounted store, add this to `~/.config/kite/config.yaml`:

```yaml
plugins:
  gopass:
    enabled: true
    config:
      store: work
```

Leave `store` empty or omit it for normal gopass default behavior. Legacy `gopass.store` configuration remains supported. Vaults are UI grouping labels for existing folders, not new stores or renamed paths.

## UI integration

- `Catalog` and `Result` supply Vault/account browsing; `Result.tag` adds borderless context labels.
- `Action(..., push=True)` records routing metadata for Escape, never a decrypted view.
- A root `form` node supplies full-width creation with shared controls and discard confirmation.
- `View.actions` publishes Create / Sync while browsing and Cancel while creating. `MenuAction.shortcut` registers only for the active view.
- `Toast` reports sync errors without replacing the current screen. `View.toast` accompanies refreshed content after a successful sync.
- `HOWTO.md` is the user-facing manual; README is only the compatibility fallback for plugins without one.

See KITE's `docs/frontend.md` for every UI component, and `docs/plugins.md` for a complete plugin integration example.

## Password safety

Browsing lists names only. Unlocking requires entry selection; copying requires a separate explicit action. Creation uses stdin, refuses overwrites and never puts passwords in argv. Navigation stores only mode/query/selection metadata. Never put decrypted values in titles, notifications or logs.

Metadata commands have a 5-second limit; unlock/create/sync allow up to 120 seconds. API-v2 workers add hard deadlines and systemd control-group cleanup, including detached CLI descendants; cooperative process-group cancellation remains in the backend as well. A cancelled operation may already have committed. Sync validates the selected store's remote at activation, never during browsing.

## Foreground backend check

From the KITE project directory:

```sh
uv run python examples/gopass/backend.py
```

This exercises mocked command calls only. It does not use credentials, clipboard or real sync.

For isolated sync verification:

```sh
uv run --locked --no-sync python -m tests.check_gopass_sync
```

This uses a fake Gopass executable with real Git pull/rebase/push between temporary local repositories. It isolates HOME/Git configuration, allows only the local-file Git protocol, and tests selected-store routing, missing remotes/binaries, remote-check/transport failures, cancellation, timeout, no replay, and success/error UI responses. No password entries are decrypted and no live store, network, GitHub credentials or user Git configuration are used. This verifies KITE's adapter, not the installed Gopass implementation or GitHub authentication.

Remote-check failures now retain their actual backend error instead of being mislabeled as an absent remote. Only a successful empty remote listing means “No Git remote configured.”
