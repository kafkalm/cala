"""Exercise account-scoped discovery, preview and an independent native fork."""
from pathlib import Path
import tempfile
import time
import uuid
from smoke_peers import Core

def run(core):
    call = core.request
    path = '/v1/project-sessions?project_id=inspiration'
    external = path + '&history=codex'
    linked = path + '&history=linked'
    assert not call(linked)['items']
    assert call(path) == []
    item, = call(external)['items']
    assert item['thread'] == 'external-session'
    assert not call(external + '&search=missing')['items']
    account = item['account']
    page = call(external + '&thread=external-session&account=' + account)
    assert [m.get('turn') for m in page['messages']] == [None, 'ready', None]
    assert not call('/v1/snapshot')['tasks']
    source = dict(thread=item['thread'], account=account, turn='ready', commit=page['files']['commit'])
    body = dict(project_id='inspiration', title='Export', prompt='Carry on', from_session=source)
    for changed in [dict(turn='live'), dict(commit='old'), dict(thread='other'), dict(account='other')]:
        call('/v1/topics/start', dict(body, from_session={**source, **changed}), expected=400)
    assert not call('/v1/snapshot')['tasks']
    key = str(uuid.uuid4())
    started = call('/v1/topics/start', body, key)
    assert started == call('/v1/topics/start', body, key)
    task = started['task']['id']
    for _ in range(100):
        row = call('/v1/tasks/' + task)
        if row['status'] != 'running':
            break
        time.sleep(.1)
    assert row['status'] == 'completed', row
    assert row['session']['native_session_id'] != item['thread']
    events = call('/v1/events?task_id=' + task)['events']
    fork = next(e['payload']['params'] for e in events if e['payload'].get('method') == 'fixture/fork')
    assert fork == dict(parent=item['thread'], turn='ready'), fork
    entry, = call(linked)['items']
    assert entry['open'] and entry['task'] == task
    messages = call(linked + '&ready=' + entry['ready'])['messages']
    assert [m['role'] for m in messages] == ['user','assistant'], messages
    assert len(call(path)) == 1
    assert not call(linked + '&search=missing')['items']
    print('PASS project history filtering, no writes on preview, account, turn and checkout validation, independent fork and linked history')

if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        core = Core(Path(tmp), 'history')
        core.env['CALA_TEST_PROJECT_HISTORY'] = '1'
        try:
            core.start()
            run(core)
        finally:
            core.stop()
