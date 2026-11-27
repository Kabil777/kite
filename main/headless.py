"""Qt-free headless CLI query runner and backend interface for KITE."""
import argparse
import json
import sys
from pathlib import Path
from typing import Any

from .core import Result, calculate, load_config, DATA, IncompleteMathInput

from .plugin_api import load_plugins, plugin_root, user_plugin_root, validate_view
from .host_services import context, plugin_row, rows as host_rows


def _get_plugins(cfg: dict) -> dict[str, tuple[dict[str, Any], Any]]:
    """Discover and load bundled and installed plugins without Qt."""
    loaded = {}
    try:
        bundled = load_plugins(DATA / 'bundled_plugins', on_error=lambda n, e: None, config=cfg)
        for manifest, mod in bundled:
            loaded[manifest['id']] = (manifest, mod)
    except Exception:
        pass
    try:
        installed = load_plugins(plugin_root(), on_error=lambda n, e: None, config=cfg)
        for manifest, mod in installed:
            loaded[manifest['id']] = (manifest, mod)
    except Exception:
        pass
    try:
        user_plugins = load_plugins(user_plugin_root(), on_error=lambda n, e: None, config=cfg)
        for manifest, mod in user_plugins:
            loaded[manifest['id']] = (manifest, mod)
    except Exception:
        pass
    return loaded


def run_headless_query(query: str, config: dict | None = None, plugin_id: str | None = None, settings: dict | None = None) -> dict[str, Any]:
    """Evaluate query without initializing any Qt or PySide6 components.
    
    Returns a dictionary with status, result type, and serialized Result items.
    """
    if config is None:
        try:
            config = load_config()
        except Exception:
            config = {}

    clean_query = query.strip()
    target_plugin = plugin_id
    subquery = clean_query

    if not target_plugin:
        if clean_query.startswith('?'):
            target_plugin = 'web'
            subquery = clean_query[1:].strip()
        elif clean_query.startswith('plugin:'):
            parts = clean_query[7:].split(None, 1)
            target_plugin = parts[0]
            subquery = parts[1] if len(parts) > 1 else ''

    if not target_plugin and not clean_query:
        return {'status': 'empty', 'type': 'none', 'results': []}

    if target_plugin:
        if settings and isinstance(settings, dict):
            config.setdefault('plugins', {}).setdefault(target_plugin, {})['config'] = settings
        plugins = _get_plugins(config)

        if target_plugin in plugins:
            manifest, module = plugins[target_plugin]
            ctx = context(config)
            try:
                view = module.search(subquery, ctx)
                validate_view(view)
                converted_rows = [plugin_row(target_plugin, item).json() for item in view.results]
                return {
                    'status': 'ok',
                    'type': 'plugin',
                    'plugin_id': target_plugin,
                    'results': converted_rows
                }
            except Exception as error:
                return {
                    'status': 'error',
                    'type': 'plugin',
                    'plugin_id': target_plugin,
                    'error': str(error),
                    'results': []
                }
        else:
            return {
                'status': 'error',
                'type': 'plugin',
                'plugin_id': target_plugin,
                'error': f'Plugin "{target_plugin}" not found or not enabled',
                'results': []
            }

    # 2. Math / Natural language calculation engine
    try:
        exact, approx = calculate(clean_query)
        subtitle = (approx + ' · ' if approx else '') + clean_query
        result_item = Result(
            id='math',
            title=exact,
            subtitle=subtitle,
            icon='accessories-calculator',
            kind='copy',
            value=exact,
            expression=clean_query,
        )
        return {
            'status': 'ok',
            'type': 'math',
            'results': [result_item.json()]
        }
    except IncompleteMathInput as error:
        return {
            'status': 'incomplete',
            'type': 'math',
            'error': str(error),
            'results': []
        }
    except (ValueError, ZeroDivisionError, OverflowError) as error:
        if clean_query.startswith('='):
            return {
                'status': 'error',
                'type': 'math',
                'error': str(error),
                'results': []
            }
        return {'status': 'no_match', 'type': 'none', 'results': []}
    except Exception as error:
        if clean_query.startswith('='):
            return {
                'status': 'error',
                'type': 'math',
                'error': str(error),
                'results': []
            }
        return {'status': 'no_match', 'type': 'none', 'results': []}


def cli(argv: list[str] | None = None) -> int:
    """Command-line interface for headless queries."""
    if argv is None:
        argv = sys.argv[1:]

    parser = argparse.ArgumentParser(prog='kite query', description='Evaluate headless queries')
    parser.add_argument('query', nargs='?', default='', help='Query string to evaluate')
    parser.add_argument('--plugin', dest='plugin_id', default=None, help='Target a specific plugin ID')
    parser.add_argument('--settings', dest='settings', default=None, help='JSON snapshot of plugin configuration')
    parser.add_argument('--json', action='store_true', default=True, help='Output results as JSON')

    args = parser.parse_args(argv)
    if not args.query and not args.plugin_id:
        print(json.dumps({'status': 'empty', 'results': []}))
        return 0

    settings_dict = None
    if args.settings:
        try:
            settings_dict = json.loads(args.settings)
        except Exception:
            pass

    response = run_headless_query(args.query, plugin_id=args.plugin_id, settings=settings_dict)
    print(json.dumps(response, indent=2 if not args.json else None))

    return 0 if response['status'] in ('ok', 'empty', 'no_match', 'incomplete') else 1


if __name__ == '__main__':
    sys.exit(cli())
