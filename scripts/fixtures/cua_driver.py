#!/usr/bin/env python3
"""CuaDriver MCP peer for the Core integration test. Never touches the desktop."""
import json
import sys
from pathlib import Path

assert sys.argv[1:] == ['mcp']
initialized = False
listed = False
for line in sys.stdin:
    request = json.loads(line)
    method = request['method']
    if method == 'initialize':
        assert request['params']['clientInfo']['name'] == 'cala'
        result = {'protocolVersion': request['params']['protocolVersion'], 'capabilities': {'tools': {}},
                  'serverInfo': {'name': 'fixture', 'version': '1'}}
    elif method == 'notifications/initialized':
        initialized = True
        continue
    elif method == 'tools/list':
        assert initialized
        print(json.dumps({'jsonrpc': '2.0', 'method': 'notifications/message',
                          'params': {'level': 'info', 'data': 'ready'}}))
        schema = {'type': 'object', 'properties': {'app': {'type': 'string'}}}
        if request['params'].get('cursor') == 'more':
            result = {'tools': [{'name': 'browser_open', 'inputSchema': schema}]}
            listed = True
        else:
            result = {'tools': [{'name': 'list_apps', 'inputSchema': schema}], 'nextCursor': 'more'}
    else:
        assert method == 'tools/call' and listed
        params = request['params']
        assert params['name'] == 'list_apps'
        app = params['arguments']['app']
        with Path(__file__).with_suffix('.calls').open('a') as trace:
            print(app, file=trace)
        if app == 'exit':
            sys.exit(1)
        if app == 'denied':
            result = {'isError': True, 'content': [{'type': 'text', 'text': 'access denied'}]}
        else:
            result = {'content': [{'type': 'image', 'mimeType': 'image/png', 'data': 'dGVzdA=='}],
                      'structuredContent': {'app': app}}
    print(json.dumps({'jsonrpc': '2.0', 'id': request['id'], 'result': result}), flush=True)
