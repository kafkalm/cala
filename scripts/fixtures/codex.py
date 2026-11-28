#!/usr/bin/env python3
"""Deterministic Codex protocol fixture. Never calls a model."""
import json
import pathlib
import sys
import time

args = sys.argv[1:]
prompt = sys.stdin.read()
assert args[0] == 'exec'
assert '--ignore-user-config' in args
assert args[args.index('--sandbox') + 1] in ('read-only', 'workspace-write')
assert '--json' in args and args[-1] == '-'
assert '--last' not in args
resumed = 'resume' in args
thread = args[args.index('resume') + 1] if resumed else 'fixture-thread'
assert thread == 'fixture-thread'
if prompt.startswith('spawn_failure'):
    sys.exit(23)
print(json.dumps({'type': 'thread.started', 'thread_id': thread}), flush=True)
if prompt.startswith('fail'):
    print('fixture failure', file=sys.stderr)
    sys.exit(7)
if prompt.startswith('slow'):
    time.sleep(30)
if prompt.startswith('hold'):
    time.sleep(0.8)
if prompt.startswith('malformed'):
    print('not json', flush=True)
    sys.exit(0)
result = {'outcome': 'needs_input' if prompt.startswith('question') else 'completed',
          'summary': 'Continued original session' if resumed else 'Fixture completed'}
pathlib.Path(args[args.index('--output-last-message') + 1]).write_text(json.dumps(result))
print(json.dumps({'type': 'item.completed', 'item': {'type': 'agent_message', 'text': json.dumps(result)}}), flush=True)
print(json.dumps({'type': 'turn.completed', 'usage': {'input_tokens': 1, 'output_tokens': 1}}), flush=True)
