#!/usr/bin/env python3
"""Stable launcher entry point."""
import json
import os
import socket
import subprocess
import sys
from importlib import import_module


_MODES = {'root', 'calc', 'emoji', 'clipboard', 'web', 'files', 'windows'}


def forward_to_running_launcher():
    """Forward ordinary invocations without importing Qt/PySide6 first."""
    arguments = sys.argv[1:]
    if 'plugins' in arguments or 'query' in arguments or '--dmenu' in arguments or '--daemon' in arguments:
        return False
    positional = []
    action = None
    index = 0
    valid = True
    while index < len(arguments):
        argument = arguments[index]
        if argument == '--config':
            index += 2
            valid = index <= len(arguments)
            continue
        if argument.startswith('--config='):
            index += 1
            continue
        if argument == '--toggle':
            action = 'toggle'
            index += 1
            continue
        if argument == '--quit':
            action = 'quit'
            index += 1
            continue
        if argument.startswith('-'):
            valid = False
            break
        positional.append(argument)
        index += 1
    if not valid or len(positional) > 1 or positional and positional[0] not in _MODES:
        return False
    runtime = os.environ.get('XDG_RUNTIME_DIR')
    if not runtime:
        return False
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
            client.settimeout(.15)
            client.connect(os.path.join(runtime, 'kite-qt'))
            payload = {'mode': positional[0] if positional else 'root'}
            if action:
                payload['action'] = action
            client.sendall((json.dumps(payload) + '\n').encode())
        return True
    except OSError:
        return False


if __name__ == '__main__':
    if forward_to_running_launcher():
        sys.exit(0)
    if sys.argv[1:2] == ['plugins']:
        # Dispatch before importing the launcher: package management never needs Qt.
        sys.exit(import_module('main.plugin_manager').cli(sys.argv[2:]))
    if sys.argv[1:2] == ['query']:
        sys.exit(import_module('main.headless').cli(sys.argv[2:]))

    try:
        launcher_main = import_module('main.launcher').main
        sys.exit(launcher_main())
    except (OSError, ValueError, RuntimeError) as error:
        print('KITE:', error, file=sys.stderr)
        subprocess.run(['notify-send', 'KITE configuration/startup error', str(error)], check=False)
        sys.exit(1)
    except Exception as error:
        import yaml
        if not isinstance(error, yaml.YAMLError):
            raise
        print('KITE:', error, file=sys.stderr)
        subprocess.run(['notify-send', 'KITE configuration/startup error', str(error)], check=False)
        sys.exit(1)
