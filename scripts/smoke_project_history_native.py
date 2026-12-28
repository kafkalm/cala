"""Use two isolated Cores and installed clients with local-only model responses.

The reader has no Cala tasks from the writer. Only the native Agent profile
and Git repo are shared, just as when opening an external conversation.
"""
import http.server
import sys
import tempfile
import threading
import time
import uuid
from pathlib import Path
from urllib.parse import urlencode

from smoke_bot_native import AGENTS, Model, environment
from smoke_peers import Core


def completed(core, task):
    for _ in range(400):
        result = core.request('/v1/tasks/' + task)
        if result['status'] == 'completed':
            return result
        if result['status'] == 'failed':
            events = core.request('/v1/events?task_id=' + task)['events']
            raise AssertionError([e['payload'].get('error') for e in events if e['kind'] == 'failed'])
        time.sleep(.1)
    raise AssertionError('Task did not finish')


def exercise(agent, home, model):
    model.agent, model.requests, model.color = agent, [], None
    threading.Thread(target=model.serve_forever, daemon=True).start()
    env = environment(agent, home, f'http://127.0.0.1:{model.server_port}')
    env['AGY_CLI_FORCE_FILE_TOKEN_STORAGE'] = 'true'
    for other in AGENTS:
        if other != agent:
            env['CALA_' + other.upper() + '_BIN'] = str(home / 'absent')

    def host(name):
        core = Core(home, name)
        core.env = dict(env, CALA_LISTEN=core.env['CALA_LISTEN'], CALA_TOKEN=core.token,
                        CALA_DATA_DIR=str(home / name))
        return core

    writer, reader = host('writer'), host('reader')
    try:
        writer.start()
        original = writer.request('/v1/projects', dict(name='Source'))
        first = 'Remember the blue window'
        later = 'Unrelated red window'
        body = dict(project_id=original['id'], title='Source', prompt=first,
                    agent=agent, provider_id='native-' + agent)
        if agent == 'agy':
            body['permission_mode'] = 'ask_for_approval'
        task = writer.request('/v1/topics/start', body)['task']['id']
        completed(writer, task)
        writer.request('/v1/tasks/' + task + '/reply', dict(prompt=later))
        done = completed(writer, task)
        thread = done['session']['native_session_id']
        reader.start()
        call = reader.request
        project = call('/v1/projects', dict(name='Reader', workdir=original['workdir']))['id']
        path = '/v1/project-sessions?project_id=' + project
        # Some clients persist their directory asynchronously after a turn.
        for _ in range(40):
            listing = call(path + '&history=local')
            row = next((v for v in listing['items'] if v['thread'] == thread), None)
            if row and not row['active']:
                break
            time.sleep(.25)
        assert row and row['agent'] == agent and row['title'].strip(), listing
        writer.stop()
        params = dict(history=agent, account=row['account'], thread=thread)
        url = path + '&' + urlencode(params)
        other = call('/v1/projects', dict(name='Other'))['id']
        call(url.replace(project, other), expected=400)
        page = call(url)
        messages = page['messages']
        assert first in messages[0]['text'] and later in messages[2]['text'], messages
        assert 'turn' not in messages[0] and 'turn' in messages[1], messages
        selection = dict(agent=agent, account=row['account'], thread=thread,
                         turn=messages[1]['turn'], commit=page['files']['commit'])
        payload = dict(project_id=project, title='Copy', prompt='Continue the work', from_session=selection)
        for change in [dict(turn='missing'), dict(commit='old'), dict(account='other')]:
            call('/v1/topics/start', dict(payload, from_session={**selection, **change}), expected=400)
        assert not call('/v1/snapshot')['tasks']
        model.requests = []
        key = str(uuid.uuid4())
        created = call('/v1/topics/start', payload, key)
        assert created == call('/v1/topics/start', payload, key)
        copy = completed(reader, created['task']['id'])
        assert copy['session']['agent'] == agent and copy['session']['native_session_id'] != thread
        assert copy['worktree'] != done['worktree']
        assert model.instructions.count(first) == 1 and 'FRONTEND_OK' in model.instructions
        assert later not in model.instructions
        assert 'Continue the work' in model.user
        assert call(url)['messages'] == messages
        assert [r['thread'] for r in call(path + '&history=local')['items']] == [thread]
        reader.stop()
        reader.start()
        model.requests = []
        call('/v1/tasks/' + copy['id'] + '/reply', dict(prompt='Continue after restart'))
        resumed = completed(reader, copy['id'])
        assert resumed['session']['native_session_id'] == copy['session']['native_session_id']
        assert model.requests and 'Continue after restart' in model.user
        assert model.instructions.count(first) == 1 and 'FRONTEND_OK' in model.instructions
        assert later not in model.instructions
        print('PASS', agent, 'project discovery, preview, selected reply, separate checkout and restart', flush=True)
    finally:
        writer.stop()
        reader.stop()
        model.shutdown()


if __name__ == '__main__':
    for kind in sys.argv[1:] or ('claude', 'opencode', 'pi', 'dsh', 'agy'):
        with tempfile.TemporaryDirectory(prefix='cala-history-') as tmp, \
                http.server.ThreadingHTTPServer(('127.0.0.1', 0), Model) as server:
            exercise(kind, Path(tmp).resolve(), server)
