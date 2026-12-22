"""Offline API routing through a real Pi / DSH and isolated Core. No paid keys."""
import argparse
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import tempfile
import threading
import time
import uuid

from smoke_bot_native import Model, environment
from smoke_peers import Core


class Gateway(Model):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(json.dumps({'data': [
            {'id': 'legacy/text', 'supported_endpoints': ['/v1/completions']},
            {'id': self.server.chat, 'supported_endpoints': ['/v1/chat/completions']},
            {'id': 'vendor/responses', 'supported_endpoints': ['/v1/responses'], 'reasoning_efforts': ['high']},
            {'id': 'vendor/messages', 'supported_endpoints': ['/v1/messages']},
        ]}).encode())

    def model_request(self, body):
        self.server.last_body = body
        self.server.calls.append((self.path.split('?')[0], self.headers.get('Authorization') or
                                  self.headers.get('x-api-key'), body['model']))
        return super().model_request(body)


def exercise(agent, home, server):
    url = f'http://127.0.0.1:{server.server_port}'
    core = Core(home, 'data')
    # A native profile exists but points to a different endpoint and key.
    env = environment(agent, home, url + '/native')
    env.update(CALA_TOKEN=core.token, CALA_LISTEN=f'127.0.0.1:{core.port}', CALA_SESSION_IDLE_SECS='1')
    core.env = env
    files = [home/'pi'/name for name in ('settings.json', 'models.json')] if agent == 'pi' else [home/'dsh/.env']
    original = [f.read_bytes() for f in files]
    server.agent, server.color, server.calls, server.requests = agent, None, [], []
    server.chat = 'vendor/chat'
    threading.Thread(target=server.serve_forever, daemon=True).start()
    api = core.request
    core.start()
    try:
        project = api('/v1/projects', dict(name='Cala Test'))
        topic = api('/v1/topics', dict(project_id=project['id'], title='API', worktree=False))
        for protocol, name, endpoint in [('openai-completions', 'chat', 'chat/completions'),
                                         ('openai-responses', 'responses', 'responses'),
                                         ('messages', 'messages', 'messages')]:
            key = 'test-key-' + name
            model = 'vendor/' + name
            route = '/gateway/' + name + '/v1'
            connection = api('/v1/providers', dict(kind='api', source='custom', protocol=protocol,
                                                    base_url=url+route, api_key=key))
            assert agent in connection['agents'] and key not in str(connection)
            provider = connection['id']
            catalog = f'/v1/agents/{agent}/models?provider_id={provider}'
            assert [m['id'] for m in api(catalog)['models']] == [model]
            choice = dict(agent=agent, provider_id=provider)
            if name != 'chat':
                choice['model'] = model
            if name == 'responses':
                choice['reasoning_effort'] = 'high'
            task = api('/v1/tasks', dict(topic_id=topic['id'], title=name, prompt='First API message', **choice))
            path = '/v1/tasks/' + task['id']
            expected = (route + '/' + endpoint, key if name == 'messages' else 'Bearer '+key, model)

            def check_turn(action, body):
                server.calls.clear()
                api(path + action, body)
                deadline = time.monotonic() + 30
                while time.monotonic() < deadline:
                    result = api(path)
                    if result['status'] != 'running':
                        break
                    time.sleep(.05)
                assert result['status'] == 'completed', (agent, name, result, server.calls)
                assert server.calls == [expected], (agent, expected, server.calls)
                config = result['session']['effective_config']
                assert config['model'] == expected[2] and config['provider_id'] == provider, config
                assert key not in str(result)
                if name == 'responses':
                    assert config['reasoning_effort'] == 'high', config
                    assert server.last_body['reasoning']['effort'] == 'high'
                return result['session']['native_session_id']

            thread = check_turn('/run', {})
            assert api(catalog)['models'][0]['verified']
            if name == 'chat':
                server.chat = 'other/default'
                time.sleep(1.6)
                assert check_turn('/reply', dict(prompt='Continue')) == thread
                new_model = 'manual/other'
                api(path+'/session/config', dict(**choice, model=new_model, permission_mode=task['permission_mode']), method='PUT')
                expected = (*expected[:2], new_model)
                check_turn('/reply', dict(prompt='Switch model'))
                assert 'First API message' in str(server.last_body)
                assert 'Continue' in str(server.last_body)
                api('/v1/providers/'+provider, dict(api_key='rotated'), method='PATCH')
                expected = (expected[0], 'Bearer rotated', new_model)
                check_turn('/reply', dict(prompt='Use rotated key'))
                for bot_model in ('bot/one', 'bot/two'):
                    server.calls.clear()
                    flow = api('/v1/bot/send', dict(**choice, model=bot_model, id=str(uuid.uuid4()),
                                                    text='Bot request', space='personal'))['flow']
                    deadline = time.monotonic()+30
                    while time.monotonic() < deadline:
                        item = api('/v1/workspace/activity?flow='+flow)['items'][0]
                        if item['state'] != 'running':
                            break
                        time.sleep(.05)
                    assert item['state'] == 'idle' and server.calls == [(*expected[:2], bot_model)], (item, server.calls)
            assert [f.read_bytes() for f in files] == original
            print('PASS', agent, protocol, flush=True)
    finally:
        core.stop()
        server.shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('agents', nargs='+', choices=['pi', 'dsh'])
    for agent in parser.parse_args().agents:
        with tempfile.TemporaryDirectory(prefix='cala-api-') as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Gateway) as server:
            exercise(agent, Path(tmp).resolve(), server)
