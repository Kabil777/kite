#!/usr/bin/env python3
"""Validate a KITE API v2 plugin directory and optionally run an NDJSON search probe."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

COMPILED_SDKS = {"go", "rust", "zig"}
SUPPORTED_SDKS = COMPILED_SDKS | {"python"}


def validate_manifest(plugin_dir: Path) -> tuple[dict, list[str], list[str]]:
    errors: list[str] = []
    warnings: list[str] = []

    manifest_path = plugin_dir / "plugin.json"
    if not manifest_path.is_file():
        return {}, [f"Missing plugin.json in {plugin_dir}"], warnings

    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return {}, [f"Invalid plugin.json JSON: {exc}"], warnings

    if not isinstance(manifest, dict):
        return {}, ["plugin.json root must be a JSON object"], warnings

    for key in ("id", "name", "version"):
        val = manifest.get(key)
        if not isinstance(val, str) or not val.strip():
            errors.append(f"plugin.json missing non-empty string field '{key}'")

    if manifest.get("api_version") != 2:
        errors.append(f"plugin.json 'api_version' must be 2 (got {manifest.get('api_version')!r})")

    sdk = manifest.get("sdk")
    entrypoint = manifest.get("entrypoint")
    command = manifest.get("command")

    if sdk is not None:
        if sdk not in SUPPORTED_SDKS:
            errors.append(f"Unsupported sdk {sdk!r}; expected one of {sorted(SUPPORTED_SDKS)}")
        if sdk in COMPILED_SDKS and entrypoint is not None:
            warnings.append(
                f"sdk={sdk!r} plugins compile on install and should normally omit 'entrypoint'"
            )
    elif entrypoint is None and command is None and not (plugin_dir / "__init__.py").is_file():
        errors.append("Must specify 'sdk', 'entrypoint', 'command', or provide '__init__.py'")

    ptype = manifest.get("plugin_type")
    if ptype is not None and ptype not in ("command", "command+inline"):
        errors.append(f"Unsupported plugin_type {ptype!r}; expected 'command' or 'command+inline'")
    if "role" in manifest:
        warnings.append("Deprecated 'role' field; prefer 'plugin_type' ('command' or 'command+inline')")

    inline_cfg = manifest.get("inline")
    if inline_cfg is not None:
        if not isinstance(inline_cfg, dict):
            errors.append("plugin.json 'inline' must be an object")
        else:
            triggers = inline_cfg.get("triggers")
            if not isinstance(triggers, dict):
                errors.append("plugin.json 'inline.triggers' must be an object")
            else:
                has_any = False
                for key in ("starts_with", "contains_any", "keywords", "digit_with_any"):
                    val = triggers.get(key)
                    if val is not None:
                        if not isinstance(val, list) or not all(isinstance(x, str) for x in val):
                            errors.append(f"inline.triggers.{key} must be a list of strings")
                        elif any(x.strip() for x in val):
                            has_any = True
                if "require_digit" in triggers and not isinstance(triggers["require_digit"], bool):
                    errors.append("inline.triggers.require_digit must be a boolean")
                if inline_cfg.get("enabled", True) and not has_any:
                    warnings.append("inline.enabled is true but triggers have no patterns; inline queries will never match")

    for doc_name in ("README.md", "HOWTO.md", "config.yaml"):
        if not (plugin_dir / doc_name).is_file():
            warnings.append(f"Recommended file missing: {doc_name}")

    return manifest, errors, warnings


def probe_ndjson(plugin_dir: Path, manifest: dict, query: str, op: str = "search") -> list[str]:
    errors: list[str] = []
    entrypoint = manifest.get("entrypoint")
    sdk = manifest.get("sdk")
    plugin_id = manifest.get("id", "")

    cmd: list[str] | None = None
    if isinstance(entrypoint, list) and entrypoint:
        cmd = [str(x) for x in entrypoint]
    elif isinstance(entrypoint, str) and entrypoint.strip():
        cmd = [entrypoint]
    elif sdk in COMPILED_SDKS and plugin_id:
        candidates = [
            plugin_dir / plugin_id,
            plugin_dir / "zig-out" / "bin" / plugin_id,
            plugin_dir / "target" / "release" / plugin_id,
            plugin_dir / "target" / "debug" / plugin_id,
        ]
        for cand in candidates:
            if cand.is_file() and os.access(cand, os.X_OK):
                cmd = [str(cand)]
                break
        if cmd is None:
            return [
                f"No compiled binary found for sdk={sdk!r}; build it or test with `kite plugin install {plugin_dir} --build`"
            ]
    elif sdk == "python" or (plugin_dir / "__init__.py").is_file():
        cmd = [sys.executable, "-m", "plugin_api"]
    else:
        return ["Cannot infer executable command for --run (custom 'command' or missing 'entrypoint')"]

    if cmd[0].startswith("./"):
        cmd[0] = str(plugin_dir / cmd[0][2:])

    env = os.environ.copy()
    env.setdefault("KITE_PLUGIN_ID", plugin_id)
    env.setdefault("KITE_PLUGIN_DIR", str(plugin_dir))

    payload = json.dumps({"op": op, "query": query, "settings": {}}) + "\n"
    try:
        proc = subprocess.run(
            cmd,
            input=payload,
            text=True,
            capture_output=True,
            cwd=str(plugin_dir),
            env=env,
            timeout=10,
        )
    except Exception as exc:
        return [f"Failed to run {cmd}: {exc}"]

    if proc.returncode != 0:
        errors.append(f"Plugin exited with code {proc.returncode}; stderr: {proc.stderr.strip()}")

    lines = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    if not lines:
        errors.append("Plugin produced no JSON output line on stdout for search request")
        return errors

    try:
        resp = json.loads(lines[0])
    except json.JSONDecodeError as exc:
        return [f"First stdout line is not valid JSON: {exc}\nLine: {lines[0]}"]

    if not isinstance(resp, dict) or resp.get("status") not in ("ok", "error"):
        errors.append(f"Unexpected response object (missing valid 'status'): {resp!r}")

    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate a KITE plugin directory.")
    parser.add_argument("plugin_dir", type=Path, help="Path to plugin directory")
    parser.add_argument("--run", action="store_true", help="Send a sample NDJSON search request")
    parser.add_argument("--inline", action="store_true", help="Probe op='inline' instead of op='search' with --run")
    parser.add_argument("--query", default="", help="Search query used with --run")
    args = parser.parse_args()

    plugin_dir = args.plugin_dir.resolve()
    manifest, errors, warnings = validate_manifest(plugin_dir)

    if args.run and not errors:
        errors.extend(probe_ndjson(plugin_dir, manifest, args.query, op="inline" if args.inline else "search"))

    for warn in warnings:
        print(f"WARN: {warn}", file=sys.stderr)
    for err in errors:
        print(f"ERROR: {err}", file=sys.stderr)

    if errors:
        return 1

    print(f"OK: {manifest.get('id')} v{manifest.get('version')} ({plugin_dir})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
