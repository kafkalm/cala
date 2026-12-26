"""Optional macOS acceptance with installed Codex and ChatGPT, loopback model only."""
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from time import monotonic, sleep

from bench_sessions import Endpoint, configure_helpers
from smoke_bot_native import Model, environment
from smoke_peers import Core
from smoke_reclamation import eventually


class Tools(Model):
    def model_request(self, body):
        action = self.server.action
        if action:
            self.server.action = None
            return action
        self.server.confirmed = 'probe-output' in str(body['input'][-1])

    def event(self, event=None, **payload):
        if event in ('response.output_item.added', 'response.output_item.done'):
            item = payload['item']
            if item['type'] == 'function_call':
                if item['name'] == 'exec':
                    del item['arguments']
                    item.update(type='custom_tool_call', input="text('probe-output')")
                else:
                    item['namespace'] = 'mcp__test_repl_0'
        super().event(event, **payload)


def check(home, model):
    core = Core(home, 'data')
    env = environment('codex', home, f'http://127.0.0.1:{model.server_port}')
    env.update(CALA_TOKEN=core.token, CALA_LISTEN=core.env['CALA_LISTEN'], CALA_SESSION_IDLE_SECS='2')
    configure_helpers(home)
    core.env = env
    api = core.request
    try:
        core.start()
        model.action = ('exec', {}, 'call_code')
        model.confirmed = False
        row = api('/v1/topics/start', dict(project_id='inspiration', title='Helpers', prompt='Test',
                  agent='codex', provider_id='native-codex', permission_mode='full_access'))
        route = '/v1/tasks/' + row['task']['id']

        def tree():
            return api(route + '/session/processes')['processes']

        def completed():
            eventually(lambda: api(route)['status'] == 'completed')
            assert model.confirmed
            return api(route)['session']['native_session_id']

        native = completed()
        before = tree()
        names = [p['name'] for p in before]
        assert names.count('node_repl') == 2 and 'codex-code-mode-host' in names, names
        begin = monotonic()
        eventually(lambda: not tree())
        print('PASS released', names, round(sum(p['rss_kib'] for p in before)/1024, 1),
              'MiB RSS in', round(monotonic()-begin, 2), 's')

        for i, code in enumerate(["var marker=42; nodeRepl.write('probe-output')",
                                  "nodeRepl.write(marker===42?'probe-output':'lost')"]):
            model.confirmed = False
            model.action = ('js', dict(code=code, title='Checking session state'), f'call_repl_{i}')
            api(route + '/reply', dict(prompt='Check state', expected_idle=True))
            assert completed() == native
            if i == 0:
                active = tree()[0]['pid']
                assert active != before[0]['pid']
                sleep(4.5)
            assert tree()[0]['pid'] == active
        print('PASS resumed native thread and retained a real REPL variable across two idle periods')
    finally:
        core.stop()


if __name__ == '__main__':
    with TemporaryDirectory(prefix='cala-test-helpers-') as tmp, Endpoint(('127.0.0.1', 0), Tools) as model:
        model.agent = 'codex'
        Thread(target=model.serve_forever, daemon=True).start()
        try:
            check(Path(tmp).resolve(), model)
        finally:
            model.shutdown()
