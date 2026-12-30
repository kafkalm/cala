"""Two independent Cores, with a proxy that can lose a committed write's response."""
import http.client
import base64
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import uuid
from contextlib import ExitStack, closing
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlencode

ROOT = Path(__file__).resolve().parents[1]


class Core:
    def __init__(self, tmp, name):
        self.token = str(uuid.uuid4())
        with closing(socket.socket()) as sock:
            sock.bind(('127.0.0.1', 0))
            self.port = sock.getsockname()[1]
        self.env = dict(os.environ, CALA_TOKEN=self.token, CALA_DATA_DIR=str(tmp/name),
                        CALA_LISTEN=f'127.0.0.1:{self.port}',
                        CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'))
        self.process = None

    def request(self, path, data=None, key=None, expected=200, method=None):
        headers = {'Authorization': 'Bearer '+self.token, 'Content-Type': 'application/json'}
        if key:
            headers['Idempotency-Key'] = key
        with closing(http.client.HTTPConnection('127.0.0.1', self.port, timeout=12)) as conn:
            conn.request(method or ('GET' if data is None else 'POST'), path,
                         None if data is None else json.dumps(data), headers)
            response = conn.getresponse()
            body = response.read()
            assert response.status in (expected if isinstance(expected, tuple) else (expected,)), (path, response.status, body)
            return json.loads(body) if response.getheader("Content-Type","").startswith("application/json") else body

    def start(self, binary=ROOT/"target/debug/cala-core"):
        self.process = subprocess.Popen([binary], env=self.env)
        for _ in range(150):
            assert self.process.poll() is None
            try:
                self.request('/health')
                return
            except ConnectionRefusedError:
                time.sleep(.04)
        raise AssertionError('startup timed out')

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.terminate()
            self.process.wait(timeout=6)


def exercise(tmp, stack):
    book, mini = Core(tmp, 'book'), Core(tmp, 'mini')
    log = tmp/'remote-catalog.log'
    mini.env['CALA_TEST_CATALOG_LOG'] = str(log)
    for core in (book, mini):
        # Native subscription discovery stays inside the temporary fixture environment.
        core.env.update(CALA_AGY_BIN=str(tmp/'missing-agy'), CALA_CLAUDE_BIN=str(tmp/'missing-claude'),
                        CODEX_HOME=str(tmp/'codex'),
                        CLAUDE_CONFIG_DIR=str(tmp/'claude'), OPENCODE_AUTH_CONTENT='{}')
        stack.callback(core.stop)
        core.start()

    drop_next = threading.Event()
    revalidated = threading.Event()
    pause_board, refreshing = threading.Event(), threading.Event()

    class Relay(BaseHTTPRequestHandler):
        def relay(self):
            payload = self.rfile.read(int(self.headers.get('Content-Length', 0)))
            try:
                with closing(http.client.HTTPConnection('127.0.0.1', mini.port, timeout=10)) as conn:
                    conn.request(self.command, self.path, payload, dict(self.headers))
                    response = conn.getresponse()
                    body = response.read()
                    status = response.status
            except ConnectionRefusedError:
                status, body = 523, b'{}'
            if self.path.startswith('/v1/snapshot?active=true&revision=') and json.loads(body).get('unchanged'):
                revalidated.set()
            if self.path.startswith('/v1/snapshot?active=true') and pause_board.is_set():
                pause_board.clear()
                refreshing.set()
                time.sleep(.15)
            if self.command == 'POST' and drop_next.is_set():
                drop_next.clear()
                self.close_connection = True
                return
            self.send_response(status)
            self.send_header('Content-Type',response.getheader('Content-Type') if status != 523 else 'application/json')
            self.send_header('Content-Length', str(len(body)))
            if self.path == '/v1/pairing/host' and status == 200:
                self.send_header('Cala-Peer-Protocol', response.getheader('Cala-Peer-Protocol'))
            self.end_headers()
            if 'path=slow-preview.pdf' in self.path and status == 200:
                for offset in range(0, len(body), 1024):
                    self.wfile.write(body[offset:offset+1024])
                    self.wfile.flush()
                    if offset+1024 < len(body):
                        time.sleep(1)
            else:
                self.wfile.write(body)

        do_PUT = do_POST = do_DELETE = do_GET = relay

        def log_message(self, *args):
            pass

    relay = ThreadingHTTPServer(('127.0.0.1', 0), Relay)
    threading.Thread(target=relay.serve_forever, daemon=True).start()
    stack.callback(relay.server_close)
    stack.callback(relay.shutdown)
    invite = mini.request('/v1/pairing/invites', {'local_url': f'http://127.0.0.1:{relay.server_port}'})
    peer = book.request('/v1/peers', {'qr_payload': invite['qr_payload'], 'device_name': 'Book', 'name': 'Mini'})
    prefix = '/v1/hosts/'+peer['host_id']
    def cli(*args, stdin=None):
        return subprocess.run([str(ROOT/'target/debug/cala'), *args], input=stdin,
                              text=True, capture_output=True, timeout=10,
                              env=dict(book.env, CALA_URL=f'http://127.0.0.1:{book.port}'))
    mini.request('/v1/device/info')  # Both snapshots must see the same completed detection.
    forwarded = json.loads(cli('--host', peer['host_id'], 'snapshot').stdout)
    telemetry = '/spaces/personal/monitor?from_ms=0&to_ms=1000&project_id=inspiration'
    report = book.request(prefix+telemetry)
    assert report == mini.request('/v1'+telemetry)
    assert report['host_id'] == peer['host_id'] and 'complete' not in report
    assert (report['from_ms'], report['to_ms'], report['total_tokens'], report['output_tokens_per_second']) == (0, 1000, 0, None)
    mini.request('/v1/spaces/personal/monitor?from_ms=2&to_ms=1',expected=400)
    direct = mini.request('/v1/snapshot')
    assert forwarded.pop('snapshot_at') <= direct.pop('snapshot_at') and direct == forwarded
    assert cli('api', 'GET', '/missing-route').returncode != 0
    # The second refresh should validate the existing offline copy over
    # the wire. A concurrent catalog sync can legitimately change a revision.
    path = '/v1/workspace/spaces/personal/snapshot'
    for _ in range(6):
        reading = book.request(path)
        if revalidated.is_set():
            break
    assert revalidated.is_set() and not reading['unavailable']
    assert any(p['hostId'] == peer['host_id'] for p in reading['projects'])
    def conditional(reading):
        for _ in range(8):
            assert reading.get('revision'), list(reading)
            url = path + '?' + urlencode({'revision':reading['revision']})
            reading = book.request(url)
            if reading == {'unchanged':True}:
                return url
        raise AssertionError('two idle hosts never reached a stable revision')
    url = conditional(reading)
    # Two simultaneous clients must not classify a busy refresh as a disconnection.
    with ThreadPoolExecutor(max_workers=2) as pool:
        pause_board.set()
        first = pool.submit(book.request, url)
        assert refreshing.wait(2)
        second = pool.submit(book.request, url)
        for result in (first.result(), second.result()):
            assert not result.get('unavailable'), result.get('unavailable')
    project = mini.request('/v1/projects', {'name':'Cala Test', 'workdir':str(tmp)})
    changed = book.request(url)
    assert any(p['name'] == 'Cala Test' and p['hostId'] == peer['host_id'] for p in changed['projects'])
    assert any(not p['hostId'] for p in changed['projects'])
    url = conditional(changed)
    book.request('/v1/topics', {'project_id':'inspiration', 'title':'Local only', 'worktree':False})
    local = book.request(url)
    assert any(t['title'] == 'Local only' for t in local['topics'])
    assert any(p['name'] == 'Cala Test' and p['hostId'] == peer['host_id'] for p in local['projects'])
    # A second client already advanced the offline copy. This stale cursor
    # still needs a complete snapshot, even if the peer now answers unchanged.
    assert [t['id'] for t in book.request(url)['topics']] == [t['id'] for t in local['topics']]
    print('PASS: conditional multi-host board and independent local and remote changes')
    radar = prefix+'/projects/'+project['id']+'/radar'
    assert book.request(radar)['auto_start'] is False
    for action, running in [('stop', False), ('start', True)]:
        result = cli('--host', peer['host_id'], 'radar', action, project['id'])
        assert result.returncode == 0, result.stderr
        assert json.loads(result.stdout)['running'] is running
        assert book.request(radar)['running'] is running
    source = book.request(radar+'/sources', {'kind':'push','target':'feedback'}, str(uuid.uuid4()))
    assert book.request(radar)['sources'][0]['id'] == source['id']
    topic = book.request(prefix+'/topics', {'title':'Deploy', 'project_id':project['id']}, str(uuid.uuid4()))
    assert topic['entry_task_id'] is None and topic['status']=='working'
    for command, state in [('archive','archived'),('restore','working')]:
        result=cli('--host', peer['host_id'], '--json','topic',command,topic['id'])
        assert result.returncode==0,result.stderr
        assert json.loads(result.stdout)['status']==state
        assert next(t for t in mini.request('/v1/snapshot')['topics'] if t['id']==topic['id'])['status']==state
    archive = prefix+'/topics/'+topic['id']+'/archive'
    restore_key = str(uuid.uuid4())
    book.request(archive, {}, str(uuid.uuid4()))
    restored = book.request(archive, {}, restore_key, method='DELETE')
    assert book.request(prefix+'/operations/'+restore_key)['result'] == restored
    archived = book.request(archive, {}, str(uuid.uuid4()))
    assert book.request(archive, {}, restore_key, method='DELETE') == restored
    book.request(archive, {}, restore_key, expected=409)
    assert next(t for t in mini.request('/v1/snapshot')['topics'] if t['id']==topic['id'])['status'] == archived['status'] == 'archived'
    book.request(archive, {}, str(uuid.uuid4()), method='DELETE')
    data = {'title':'Run', 'prompt':'approve', 'topic_id':topic['id']}
    key = str(uuid.uuid4())
    drop_next.set()
    unknown = book.request(prefix+'/tasks', data, key, 502)
    assert unknown == {'state':'delivery_unknown', 'operation_id':key}
    receipt = book.request(prefix+'/operations/'+key)
    assert receipt['state'] == 'finished'
    task = receipt['result']
    assert book.request(prefix+'/tasks', dict(reversed(list(data.items()))), key) == task
    book.request(prefix+'/tasks', dict(data, title='Other'), key, 409)
    assert len(mini.request('/v1/snapshot')['tasks']) == 1
    path = prefix+'/tasks/'+task['id']
    # The proxy must forward even an individually oversized legacy exchange.
    history = path+'/session/side/history'
    legacy = {'turns':[{'question':'First','answer':'x'*135000}]}
    assert book.request(history, legacy, str(uuid.uuid4())) == {'imported':1}
    assert book.request(history, legacy, str(uuid.uuid4())) == {'imported':0}
    imported = mini.request('/v1/tasks/'+task['id']+'/session/side/history')
    assert book.request(history) == imported
    assert [t['answer'] for t in imported['turns']] == ['x'*135000]
    started = cli('--host', peer['host_id'], 'task', 'run', task['id'], '-', stdin='{}')
    assert started.returncode == 0 and 'Idempotency-Key:' in started.stderr, started.stderr
    for _ in range(150):
        requests = book.request(path+'/requests')['requests']
        if requests:
            break
        time.sleep(.04)
    device = ['--host', peer['host_id']]
    assert project['name'] in cli(*device, 'board').stdout
    assert topic['id'] in cli(*device, 'topic', 'list', project['id']).stdout
    listed = json.loads(cli(*device, '--json', 'task', 'list', topic['id']).stdout)
    assert [t['id'] for t in listed] == [task['id']]
    assert 'approve' in cli(*device, 'task', 'read', task['id']).stdout
    assert json.loads(cli(*device, 'changes', '0').stdout)['next_cursor'] > 0
    approval, = requests
    decision = path+'/requests/'+approval['id']+'/respond'
    book.request(decision, {'response':{'kind':'approval','action_id':'accept'}}, str(uuid.uuid4()))
    for _ in range(150):
        if book.request(path)['status'] == 'completed':
            break
        time.sleep(.04)
    assert mini.request('/v1/tasks/'+task['id'])['status'] == 'completed'
    compact_path=path+'/session/compact'
    assert book.request(compact_path)['can_compact']
    op=book.request(compact_path,{},str(uuid.uuid4()))
    for _ in range(80):
        state=book.request(compact_path)
        if state['operation']['status']!='running': break
        time.sleep(.03)
    assert state['operation']['status']=='succeeded' and state['operation']['id']==op['id']
    agents = book.request(prefix+'/agents')['agents']
    assert next(a for a in agents if a['id']=='codex')['capabilities']['provider_kinds']==['subscription','api']
    assert book.request(prefix+'/providers?agent=claude')['providers'][0]['id']=='native-claude'
    quotas = cli(*device, '--json', 'provider', 'usage')
    assert quotas.returncode == 0, quotas.stderr
    usage = json.loads(quotas.stdout)
    assert usage['host_id'] == peer['host_id']
    assert {row['id'] for row in usage['providers']} >= {'native-codex','native-claude'}
    assert all('quota' in row and 'usage' not in row for row in usage['providers'] if row['kind']=='subscription')
    before = log.read_text() if log.exists() else ''
    models = book.request(prefix+'/agents/codex/models')
    assert models['status']=='available' and models['models']
    assert mini.request('/v1/agents/codex/models?provider_id=native-codex') == models
    assert log.read_text() == before + 'model/list\n', 'Remote and direct requests share discovery on Mini'
    entry = book.request(prefix+'/topics/'+topic['id']+'/run', {}, str(uuid.uuid4()))
    assert entry['topic_id']==topic['id']
    assert entry['id']==book.request(prefix+'/topics/'+topic['id']+'/run', {}, str(uuid.uuid4()))['id']
    assert not book.request('/v1/snapshot')['tasks']
    assert mini.request('/v1/tasks/'+entry['id'])['title']=='Deploy'
    # Upload through the Book, then verify the provider receives an image on the Mini.
    sample=b'fixture-pixels'*15000
    upload={'name':'screen.png','data':base64.b64encode(sample).decode()}
    op=str(uuid.uuid4())
    item=book.request(prefix+'/attachments',upload,op)
    assert book.request(prefix+'/attachments',upload,op)==item
    book.request(prefix+'/attachments',dict(upload,name='../escape'),str(uuid.uuid4()),400)
    book.request(path+'/reply',{'prompt':'fixture-attachment','attachments':[item]},str(uuid.uuid4()))
    for _ in range(150):
        if book.request(path)['status']=='completed':break
        time.sleep(.04)
    assert book.request(path)['status']=='completed'
    assert not (Path(book.env['CALA_DATA_DIR'])/'attachments').exists()
    task_workdir=Path(book.request(path)['worktree'])
    (task_workdir/'remote-report.pdf').write_bytes(b'%PDF-test')
    assert book.request(path+'/file?path=remote-report.pdf')==b'%PDF-test'
    note = task_workdir/'review.md'
    note.write_text('original')
    edit = dict(path='review.md',expected='original',text='draft'*30000)
    assert book.request(path+'/changes?head=true&path=review.md')['text']==''
    assert book.request(path+'/file',edit,str(uuid.uuid4()),method='PUT')['saved']
    book.request(path+'/file',dict(edit,text='stale'),str(uuid.uuid4()),409,method='PUT')
    assert note.read_text()==edit['text']
    slow_pdf = b'%PDF'+bytes(9*1024)
    (task_workdir/'slow-preview.pdf').write_bytes(slow_pdf)
    assert book.request(path+'/file?path=slow-preview.pdf') == slow_pdf

    book.stop()
    book.start()
    hosts = book.request('/v1/workspace/snapshot')['hosts']
    assert len(hosts) == 2 and hosts[1]['snapshot']['tasks'][0]['id'] == task['id']
    mini.stop()
    cached = book.request('/v1/workspace/snapshot')['hosts'][1]
    assert cached['stale'] and cached['snapshot']['snapshot_at'] == hosts[1]['snapshot']['snapshot_at']
    assert cached['snapshot']['tasks'] == hosts[1]['snapshot']['tasks']
    assert hosts[0]['snapshot']['device']['name']
    for entry in (hosts[1], cached):
        card_device = entry['snapshot']['topics'][0]['device']
        assert card_device['host_id'] == peer['host_id'] and card_device['name'] == 'Mini'
        assert card_device['state'] == entry['peer']['state']
    mini.start()
    assert mini.request('/v1/operations/'+key)['result'] == task

    for _ in range(200):
        if any(p['host_id']==peer['host_id'] and p['state']=='online' for p in book.request('/v1/peers')['peers']):
            break
        time.sleep(.03)
    # A lost combined response cannot create a second Topic, Session, or first turn.
    start = prefix+'/topics/start'
    goal = {'project_id': project['id'], 'title': 'Pause at approval', 'prompt': 'approve'}
    key = str(uuid.uuid4())
    before = mini.request('/v1/snapshot')
    book.request(start, dict(goal, orchestrate=True), str(uuid.uuid4()), 400)
    # After restart, the background Git scan can finish between these two snapshots.
    def topic_records(snapshot):
        return [{k:v for k,v in topic.items() if k != 'git'} for topic in snapshot['topics']]
    assert topic_records(mini.request('/v1/snapshot')) == topic_records(before)
    drop_next.set()
    book.request(start, goal, key, 502)
    result = book.request(start, goal, key)
    entry = result['task']['id']
    assert entry == result['topic']['entry_task_id']
    book.request(start, dict(goal, title='changed'), key, 409)
    assert len(mini.request('/v1/snapshot')['tasks']) == len(before['tasks'])+1
    assert len(mini.request('/v1/snapshot')['topics']) == len(before['topics'])+1
    path = prefix+'/tasks/'+entry
    for _ in range(150):
        if book.request(path+'/requests')['requests']:
            break
        time.sleep(.03)
    assert book.request(path+'/requests')['requests']
    session = book.request(path)['session']
    book.request(path+'/resume', {}, str(uuid.uuid4()), 409)
    book.request(path+'/interrupt', {}, str(uuid.uuid4()))
    for _ in range(150):
        if book.request(path)['status'] == 'interrupted':
            break
        time.sleep(.03)
    assert book.request(path)['status']=='interrupted'
    assert not book.request(path+'/requests')['requests']
    mini.stop()
    mini.start()
    assert mini.request('/v1/operations/'+key)['result'] == result
    resume_key = str(uuid.uuid4())
    resumed = book.request(path+'/resume', {}, resume_key)
    assert book.request(path+'/resume', {}, resume_key) == resumed
    for _ in range(150):
        if book.request(path)['status']=='completed':
            break
        time.sleep(.03)
    final = book.request(path)
    assert final['status']=='completed'
    assert final['session']['id']==session['id'] and final['session']['native_session_id']==session['native_session_id']
    book.request(path+'/resume', {}, str(uuid.uuid4()), 409)

    sent = cli(*device, 'task', 'send', entry, 'Follow up from terminal')
    assert sent.returncode == 0, sent.stderr
    assert 'Follow up from terminal' in cli(*device, 'task', 'read', entry).stdout
    launched = cli(*device, '--json', 'topic', 'start', project['id'], 'CLI launch')
    assert launched.returncode == 0, launched.stderr
    assert json.loads(launched.stdout)['topic']['title'] == 'CLI launch'
    flow = mini.request('/v1/orchestrations', dict(topic_id=topic['id'],title='Plan',prompt='Delegate',
                        commander={'agent':'codex'},worker={'agent':'codex'}))
    query = '/orchestrations?topic_id='+topic['id']
    assert book.request(prefix+query) == mini.request('/v1'+query)
    assert any(f['id']==flow['id'] for f in book.request(prefix+query))
    assert book.request(prefix+'/orchestrations?topic_id=other') == []

    # A terminal targets a commander on the other device. Polls must retain
    # that device, including after a retry and across both types of receipt.
    def remote(*args):
        result = cli(*device, '--json', *args)
        assert result.returncode == 0, (args, result.stdout, result.stderr)
        return json.loads(result.stdout)

    remote_topic = mini.request('/v1/topics', {'project_id':'inspiration','title':'Remote coordination'})
    commander = mini.request('/v1/orchestrations', dict(topic_id=remote_topic['id'],title='Commander',
        prompt='fixture-cli-hold', commander={'agent':'codex'},worker={'agent':'codex'}))['id']
    remote('task','run',commander)
    target = ['--commander',commander]
    assign = ['task','dispatch',*target,'--request','review','--wait','Check details']
    done = remote(*assign)
    assert done['status']=='completed' and done['commander_task_id']==commander
    assert remote(*assign) == remote('task','result','review',*target) == done
    updated = remote('task','rework',done['task_id'],*target,'--request','update','--wait','Check again')
    assert updated['session_id']==done['session_id']
    race = remote('race','start',*target,'--request','variants','--agent','codex','--agent','codex',
                  '--wait','Consider two solutions')
    assert len(race['entries'])==2 and remote('race','get',race['race_id'])==race
    assert remote('race','choose',race['race_id'],'original')['decision']=='original'
    remote('task','interrupt',commander)
    print('PASS: remote CLI dispatch, retry, result, rework, race and selection')

    profile = book.request(prefix+'/providers', dict(kind='subscription',agent='codex',name='Remote'),str(uuid.uuid4()))
    assert 'login' in profile['actions']
    login = prefix+'/providers/'+profile['id']+'/login'
    op = str(uuid.uuid4())
    assert book.request(login, {}, op) == {'started':True}
    assert book.request(login, {}, op) == {'started':True}
    for _ in range(100):
        profiles = book.request(prefix+'/codex-accounts')
        if any(a['name']=='Remote' and a['ready'] and a['login']=='complete' for a in profiles):
            break
        time.sleep(.04)
    else:
        raise AssertionError(profiles)
    assert all(a['name']!='Remote' for a in book.request('/v1/codex-accounts'))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        exercise(Path(tmp), stack)
    print('PASS: peer pairing, lost response, idempotency, remote approval, restart, offline cache')
