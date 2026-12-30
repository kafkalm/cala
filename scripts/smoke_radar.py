"""Real Core and SQLite, Project Agent CLI fixtures."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
import json
import os
from pathlib import Path
import select
import sqlite3
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def wait_for(check, seconds=15):
    for _ in range(seconds*10):
        value = check()
        if value:
            return value
        time.sleep(.1)
    raise AssertionError('Timed out waiting for Radar')


with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
    with closing(socket.socket()) as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    token = 'radar-test-only-' * 3
    agy = Path(directory)/'agy'
    agy.symlink_to(ROOT/'scripts/fixtures/other_agent.py')
    env = dict(os.environ, CALA_DATA_DIR=directory, CALA_LISTEN=f'127.0.0.1:{port}', CALA_TOKEN=token,
               CALA_CLAUDE_BIN=str(ROOT/'scripts/fixtures/other_agent.py'),
               CALA_AGY_BIN=str(agy),
               CALA_OPENCODE_BIN=str(ROOT/'scripts/fixtures/other_agent.py'),
               CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'))

    trace = Path(directory)/'radar-calls.jsonl'
    env['CALA_TEST_RADAR_TRACE'] = str(trace)
    env.pop('CALA_CLI_DIR',None)  # Keep CLI requests on the isolated test Core.
    env.pop('CALA_FEISHU_WORKER',None)
    env.pop('FEISHU_APP_ID',None)
    env.pop('FEISHU_APP_SECRET',None)

    def api(path, data=None, method=None, expected=200):
        req = urllib.request.Request(f'http://127.0.0.1:{port}'+path,
                                     data=None if data is None else json.dumps(data).encode(), method=method,
                                     headers={'Authorization':'Bearer '+token, 'Content-Type':'application/json'})
        try:
            response = urllib.request.urlopen(req, timeout=5)
        except urllib.error.HTTPError as e:
            response = e
        with response:
            assert response.status == expected, (path, response.status, expected)
            if expected == 422:
                return response.read().decode()
            return json.load(response)

    def start():
        proc = subprocess.Popen([ROOT/'target/debug/cala-core'], env=env)
        def stop():
            if proc.poll() is None:
                proc.terminate()
                proc.wait(5)
        stack.callback(stop)
        def ready():
            assert proc.poll() is None
            try:
                return api('/health')
            except urllib.error.URLError:
                return False
        wait_for(ready)
        return stop

    stop = start()
    google = '/v1/connectors/gmail'
    assert api(google+'/accounts') == {'accounts': []}
    api(google+'/finish', {'state':'unknown','code':'test'}, expected=400)
    api(google+'/preview?address=test%40gmail.com', expected=400)
    mail = '/v1/connectors/email'
    assert api(mail+'/accounts') == {'accounts': []}
    for domain, expected in [('gmail.com','imap.gmail.com'), ('yahoo.com','imap.mail.yahoo.com'), ('unknown.invalid',None), ('qq.com','imap.qq.com'), ('126.com','imap.126.com'), ('icloud.com','imap.mail.me.com'), ('fastmail.com','imap.fastmail.com')]:
        assert api(mail+'/discover?address=a%40'+domain)['host'] == expected
    outlook = api(mail+'/discover?address=test%40hotmail.com')
    assert outlook['auth']=='oauth2' and not outlook['supported']
    api(mail+'/accounts', {'address':'test@hotmail.com','password':'fixture'}, expected=400)
    api(mail+'/accounts', {'address':'me@example.org','password':'fixture'}, expected=400)
    api(mail+'/folders?address=a%40example.org', expected=400)
    assert api(mail+'/accounts') == {'accounts': []}
    p = '/v1/projects/inspiration/radar'
    assert api(p)['auto_start'] is False
    api(p+'/sources', {'kind':'feishu'}, expected=400)
    accounts = '/v1/connectors/feishu/accounts'
    bindings = '/v1/connectors/feishu/bindings'
    binding = {'project_id':'inspiration','kind':'chat','target':'oc_fixture'}
    assert api(accounts) == []
    api(bindings, binding, expected=400)
    # Only project chat bindings are supported. Distinguish request
    # extraction (no project) from validation of an unsupported kind.
    assert 'project_id' in api(bindings, {'space_id':'personal','kind':'base','target':'base'}, expected=422)
    api(bindings, {'project_id':'inspiration','kind':'base','target':'base'}, expected=400)
    api(p+'/sources', {'kind':'feishu','target':'oc_fixture'}, expected=400)
    api(p+'/sources', {'kind':'feishu','target':'oc_fixture','account':'default'}, expected=400)
    profile = Path(directory)/'feishu-account.json'
    profile.write_text('{}')
    api(bindings, binding)
    assert api(p)['project_group_account'] == 'default'
    profile.unlink()
    api(p+'/sources', {'kind':'feishu'}, expected=400)
    api(bindings+'/inspiration/chat', method='DELETE')
    assert 'project_group_account' not in api(p)
    profile.write_text('{}')
    api(bindings, binding)
    def radar(*args):
        result = subprocess.run([ROOT/'target/debug/cala','radar',*args],
                                capture_output=True, text=True, env=dict(env,CALA_URL=f'http://127.0.0.1:{port}'))
        assert result.returncode == 0, result.stderr
        return json.loads(result.stdout)
    def group(*args):
        return radar('feishu','add','inspiration',*args)['id']
    scanners = '/v1/radar/scanners'
    assert {s['channel']:s['concurrency'] for s in radar('scanners')['scanners']} == dict.fromkeys(['feishu','gmail','imap','reddit','x','github'],2)
    assert radar('concurrency','imap','1')['concurrency'] == 1
    repo=radar('github','add','inspiration','https://github.com/Octo/Feedback/')['id']
    assert radar('github','add','inspiration','octo/feedback')['id']==repo
    assert radar('github','list','inspiration')['sources'][0]['target']=='octo/feedback'
    assert radar('github','remove','inspiration',repo)['removed']==repo
    api(p+'/sources', {'kind':'github','target':'owner/../bad'}, expected=400)
    bound=group()
    assert group('oc_fixture') == bound
    additional=group('oc_second')
    assert additional != bound
    assert {s['id'] for s in radar('feishu','list','inspiration')['sources']} == {additional,bound}
    assert radar('feishu','remove','inspiration','oc_second')['removed'] == additional
    assert [s['id'] for s in radar('feishu','list','inspiration')['sources']] == [bound]
    api(p+'/sources/'+additional,{'enabled':True},'PATCH',expected=404)
    assert group('oc_second') == additional
    api(p+'/sources', {'kind':'email','account':'WORK','target':'INBOX'}, expected=400)
    email = radar('email','add','inspiration','feedback@example.com','Feedback')['id']
    assert radar('email','list','inspiration')['sources'][0]['account'] == 'feedback@example.com'
    assert radar('email','remove','inspiration',email)['removed'] == email
    api(p+'/sources', {'kind':'feishu','account':'different'}, expected=400)
    for source_id in [bound,additional]:
        api(p+'/sources/'+source_id,{'enabled':False},'PATCH')
    def source(name):
        return api(p+'/sources', {'kind':'push','target':name})['id']
    a, b = source('first'), source('second')
    def feed(source_id, key, text):
        api(f'{p}/sources/{source_id}/messages', {'external_id':key,'text':text})
    def finding(title, count):
        return next((f for f in api(p)['findings'] if f['title']==title and f['evidence_count']==count), None)

    api('/v1/projects/inspiration', {'default_model':'radar-codex'}, 'PATCH')
    assert api(p)['running']
    # Leave evidence queued before stop. It should survive a Core restart.
    feed(a, 'paused', 'Thanks!')
    for _ in range(2):
        assert api(p+'/stop', {}) == {'running':False}
    stop()
    stop = start()
    assert not api(p)['running']
    api(p+'/restart', {}, expected=409)
    assert not api(p)['running'] and api(p)['analysis_pending']==1
    assert next(s['concurrency'] for s in api(scanners)['scanners'] if s['channel']=='imap') == 1
    api(f'{p}/sources/{a}/messages', {'external_id':'1','text':'Login failed'}, expected=409)
    for _ in range(2):
        assert api(p+'/start', {}) == {'running':True}
    feed(a, 'held', 'hold analysis')
    wait_for(lambda: trace.exists() and 'hold analysis' in trace.read_text())
    held = api(p)['analysis_pending']
    feed(a, '1', 'Login failed')
    feed(a, '1', 'Login failed')
    feed(b, '1', 'Cannot sign in')
    feed(b, '2', 'Thanks!')
    assert trace.read_text().count('hold analysis')==1
    status = api(p+'?include_findings=false')
    assert status['analysis_pending']==held+3 and status['analysis_elapsed_ms']>=0
    with closing(sqlite3.connect(Path(directory)/'cala.sqlite')) as db:
        def collection():
            return db.execute("SELECT generation,running FROM project_radars WHERE project='inspiration'").fetchone()
        original = collection()
        assert radar('restart','inspiration')=={'restarted':True}
        feed(a, 'while-restarting', 'Thanks!')
        wait_for(lambda: trace.read_text().count('hold analysis')==2)
        current = api(p)
        assert current['analysis_id']!=status['analysis_id'] and current['analysis_pending']==held+4
        assert api(p+'/restart?analysis_id='+status['analysis_id'], {})=={'restarted':False}
        assert api(p)['analysis_id']==current['analysis_id'] and collection()==original
        assert db.execute("SELECT sum(attempts) FROM radar_evidence").fetchone()==(0,)
    print('PASS: restart replaces a held analysis, preserves ingestion and ignores stale clicks')
    api(p+'/stop', {})
    Path(str(trace)+'.release').touch()
    api(p+'/start', {})
    wait_for(lambda: trace.read_text().count('hold analysis')==3)
    f = wait_for(lambda: finding('Login fails', 2))
    assert api(p)['analysis_pending']==0 and 'analysis_id' not in api(p)
    assert api(p+'/restart', {})=={'restarted':False}
    path = p+'/findings/'+f['id']
    assert len(api(p)['findings']) == 1 and f['status']=='pending'
    assert len(api(path+'/evidence')['evidence']) == 2
    api(path+'/archive', {})
    api(p, {'auto_start':True}, 'PATCH')
    feed(b, '3', 'Login still broken')
    assert wait_for(lambda: finding('Login fails', 3))['status']=='archived'
    api(path+'/start', {}, expected=409)
    api(path+'/restore', {})
    with ThreadPoolExecutor(2) as pool:
        ids = list(pool.map(lambda _: api(path+'/start', {})['topic_id'], range(2)))
    assert ids[0] == ids[1]
    feed(a, '4', 'Please add PDF export')
    wait_for(lambda: (finding('Export as PDF', 1) or {}).get('topic_id'))
    feed(b, '4', 'Login fails again')
    assert wait_for(lambda: finding('Login fails', 4))['topic_id'] == ids[0]
    assert len(api('/v1/snapshot')['topics']) == 2
    task = next(t['id'] for t in api('/v1/snapshot')['tasks'] if t['topic_id'] == ids[0])
    route = '/v1/tasks/' + task
    def turns():
        return [e['payload'] for e in api('/v1/events?task_id='+task)['events'] if e['kind']=='started']
    wait_for(lambda: len(turns()) == 2 and api(route)['status'] == 'completed')
    session = api(route)['session']['id']
    assert turns()[1]['resumed'] and 'Login fails again' in turns()[1]['prompt']
    assert 'Login still broken' not in turns()[1]['prompt']
    feed(b, '4', 'Login fails again')
    stop()
    stop = start()
    assert api(path+'/start', {})['topic_id'] == ids[0]
    assert len(api('/v1/snapshot')['tasks']) == 2
    assert any(e['kind']=='radar.feedback' for e in api('/v1/events')['events'])
    assert len(turns()) == 2

    # Hold the original Task at an approval. Follow-ups must not answer it,
    # steer the current turn or turn into separate Topics.
    api(route+'/reply', {'prompt':'approve'})
    request = wait_for(lambda: api(route+'/requests')['requests'])[0]
    feed(a, 'details', 'Login fails on iOS')
    feed(b, 'logs', 'Login timeout logs')
    wait_for(lambda: finding('Login fails', 6))
    api(p+'/stop', {})
    assert api(route)['status'] == 'waiting_for_approval' and len(turns()) == 3
    api(route+'/requests/'+request['id']+'/respond', {'response':{'kind':'approval','action_id':'accept'}})
    wait_for(lambda: api(route)['status']=='completed')
    stop()
    start()
    assert len(turns()) == 3
    api(p+'/start', {})
    wait_for(lambda: len(turns()) == 4 and api(route)['status']=='completed')
    assert api(route)['session']['id'] == session
    assert turns()[-1]['resumed'] and all(s in turns()[-1]['prompt'] for s in ('Login fails on iOS','Login timeout logs'))

    api(p, {'auto_start':False}, 'PATCH')
    feed(a, 'manual', 'Login manual-only report')
    wait_for(lambda: finding('Login fails', 7))
    api(p, {'auto_start':True}, 'PATCH')
    archive = '/v1/topics/'+ids[0]+'/archive'
    api(archive, {})
    feed(a, 'archive', 'Login archive-only report')
    wait_for(lambda: finding('Login fails', 8))
    api(archive, method='DELETE')
    for provider in ['claude','opencode','agy']:
        api('/v1/projects/inspiration', {'default_agent':provider,'default_model':'radar-'+provider}, 'PATCH')
        previous = finding('Login fails', 8 + ['claude','opencode','agy'].index(provider))
        feed(a, provider, 'Login failed')
        wait_for(lambda: finding('Login fails', previous['evidence_count']+1))
    wait_for(lambda: 'Login failed' in turns()[-1]['prompt'])
    assert not any('only report' in t['prompt'] for t in turns())
    # Put both matching findings beyond the recent window. A differently
    # worded new title must not recover it by hitting the title UNIQUE constraint.
    with closing(sqlite3.connect(Path(directory)/'cala.sqlite')) as db:
        db.execute("INSERT INTO radar_findings (id,project,title,kind,auto_start) VALUES ('old-cjk','inspiration','保存草稿后闪退','issue',0)")
        db.executemany("INSERT INTO radar_findings (id,project,title,kind,auto_start) VALUES (?,'inspiration',?,'issue',0)",
                       [(f'other-{i}',f'Other {i}') for i in range(205)])
        db.executemany("INSERT INTO radar_evidence(source,external_id,body,finding,analyzed) VALUES (?,?,?, ?,1)",
                       [(a,f'bulk-{i}',f'Report {i}',f['id']) for i in range(110)])
        db.commit()
    feed(a,'historical','Historical login regression')
    wait_for(lambda: finding('Login fails',122))
    feed(b,'old-cjk','每次保存草稿都会直接闪退')
    wait_for(lambda: finding('保存草稿后闪退',1))
    def calls():
        return [json.loads(line) for line in trace.read_text().splitlines()]
    for report in ['Historical login regression','每次保存草稿都会直接闪退']:
        assert [c['count'] for c in calls() if report in c['reports']] == [32]
    evidence = radar('evidence','inspiration',f['id'])['evidence']
    assert len(evidence) == 122 and evidence[-1]['external_id'] == 'historical'
    assert len({(e['source_id'], e['external_id']) for e in evidence}) == 122
    # Stage a single burst atomically so a slow HTTP client cannot split it.
    api(p, {'auto_start':False}, 'PATCH')
    api('/v1/projects/inspiration', {'default_agent':'codex','default_model':'radar-codex'}, 'PATCH')
    with closing(sqlite3.connect(Path(directory)/'cala.sqlite')) as db:
        def burst(prefix, texts, failed=None):
            with db:
                db.executemany("INSERT INTO radar_evidence(source,external_id,body) VALUES(?,?,?)",
                               [(a if i%2 else b, prefix+str(i), text) for i,text in enumerate(texts)])
                if failed is not None:
                    db.execute("UPDATE radar_evidence SET retry_at=unixepoch()-1,error='Missing Radar decision',attempts=1,retry_size=1 "
                               "WHERE external_id=?", [prefix+str(failed)])
        def settled(prefix):
            return db.execute("SELECT e.external_id,e.analyzed,e.error,f.title FROM radar_evidence e "
                              "LEFT JOIN radar_findings f ON f.id=e.finding WHERE e.external_id LIKE ? ORDER BY e.rowid",
                              [prefix+'%']).fetchall()
        start_call=len(calls())
        texts=[['Login failed','Please add PDF export','Thanks!'][i%3]+' #'+str(i) for i in range(100)]
        burst('batch-',texts)
        wait_for(lambda: all(row[1] for row in settled('batch-')))
        batches = calls()[start_call:]
        assert len(batches)<5 and len(batches[0]['reports'])>20, batches
        assert len({c['pid'] for c in batches})==len(batches)
        assert sorted(r for c in batches for r in c['reports'])==sorted(texts)
        assert [row[3] for row in settled('batch-')]==[['Login fails','Export as PDF',None][i%3] for i in range(100)]
        print('PASS: 100 reports,',len(batches),'Agent sessions, correct grouping across sources')
        start_call=len(calls())
        burst('partial-', ['Thanks!', 'incomplete', 'Add PDF export'])
        wait_for(lambda: settled('partial-')[1][2])
        assert [row[1] for row in settled('partial-')]==[1,0,1]
        Path(str(trace)+'.retry').touch()
        db.execute("UPDATE radar_evidence SET retry_at=unixepoch() WHERE external_id='partial-1'")
        db.commit()
        wait_for(lambda: settled('partial-')[1][1])
        assert [c['reports'] for c in calls()[start_call:]]==[['Thanks!', 'incomplete', 'Add PDF export'],['incomplete']]
        assert settled('partial-')[1][2:]==(None,'Login fails')
        print('PASS: incomplete response only retries missing evidence')
        for prefix, texts, expected, failed in [
            ('distinct-', ['Distinct issue '+str(i) for i in range(100)], 100, None),
            ('same-', ['Freeze A']*20+['Unresponsive A']*20, 1, None),
            ('retry-', ['Freeze B']*20+['Unresponsive B']*20, 1, 20),
        ]:
            start_call = len(calls())
            burst(prefix, texts, failed)
            wait_for(lambda: all(row[1] for row in settled(prefix)), seconds=25)
            batches = calls()[start_call:]
            assert [r for c in batches for r in c['reports']] == texts
            if failed is not None:
                assert batches[1]['reports'] == [texts[failed]]
            titles = {row[3] for row in settled(prefix)}
            assert len(titles) == expected and None not in titles, titles
            print('PASS:', prefix, len(texts), 'reports,', len(batches), 'sessions, findings:', len(titles))
        # Corrupt responses split in half. Unrelated feedback keeps moving.
        start_call=len(calls())
        burst('damaged-', ['broken output','Thanks!','Add PDF export','Login fails'])
        wait_for(lambda: all(row[2] for row in settled('damaged-')))
        feed(a,'healthy','Login fails')
        wait_for(lambda: settled('healthy')[0][1])
        for size in (2,1):
            with db:
                db.execute("UPDATE radar_evidence SET retry_at=unixepoch() WHERE external_id LIKE 'damaged-%' AND analyzed=0")
            if size==2:
                wait_for(lambda: settled('damaged-')[2][1] and db.execute(
                    "SELECT attempts FROM radar_evidence WHERE external_id='damaged-0'").fetchone()[0]==2)
            else:
                wait_for(lambda: all(row[1] for row in settled('damaged-')))
        assert [len(c['reports']) for c in calls()[start_call:]] == [4,1,2,2,1,1]
        print('PASS: malformed replies split 4 -> 2 -> 1 without blocking healthy reports')
        # An Agent exit delays the project. Bring the retry forward for this test.
        start_call = len(calls())
        burst('exit-', ['disconnect', 'Add PDF export'])
        wait_for(lambda: all(row[2] for row in settled('exit-')))
        assert db.execute("SELECT analysis_retry_at>unixepoch() FROM project_radars WHERE project='inspiration'").fetchone() == (1,)
        assert api(p+'/restart?analysis_id=', {})=={'restarted':True}
        wait_for(lambda: all(row[1] for row in settled('exit-')))
        assert [c['reports'] for c in calls()[start_call:]] == [['disconnect', 'Add PDF export'], ['disconnect'], ['Add PDF export']]
        assert [row[2:] for row in settled('exit-')] == [(None, 'Login fails'), (None, 'Export as PDF')]
        print('PASS: restart during backoff retries failed feedback in smaller batches')
        # Use the selected native model's advertised window once discovery has run.
        connection = db.execute("SELECT provider_id FROM project_provider WHERE id='inspiration'").fetchone()[0]
        catalog = api('/v1/agents/codex/models?provider_id='+connection)
        assert catalog['models'][0]['context_window'] == 4096
        start_call = len(calls())
        texts = ['Thanks! '+str(i)+' word'*1800 for i in range(3)]
        burst('small-window-', texts)
        wait_for(lambda: all(row[1] for row in settled('small-window-')))
        assert [c['reports'] for c in calls()[start_call:]] == [[t] for t in texts]
        print('PASS: 4096-token model splits long reports without losing text')
    # Each slow mailbox has its own local endpoint. Hold the TLS handshakes
    # open to check actual concurrency, not just how many tasks were scheduled.
    listeners = []
    config = {}
    source_ids = []
    for k in range(3):
        server = stack.enter_context(socket.socket())
        server.bind(('127.0.0.1',0))
        server.listen()
        server.settimeout(5)
        listeners.append(server)
        address = f'local{k}@test.invalid'
        config[address] = dict(host='127.0.0.1',port=server.getsockname()[1],password='fixture')
        source_ids.append(api(p+'/sources',dict(kind='email',target='INBOX',account=address))['id'])
    (Path(directory)/'imap.json').write_text(json.dumps(config))
    with closing(sqlite3.connect(Path(directory)/'cala.sqlite')) as db:
        db.executemany('UPDATE radar_sources SET since=0 WHERE id=?',[(s,) for s in source_ids])
        db.commit()
    first = stack.enter_context(listeners[0].accept()[0])
    assert not select.select(listeners,[],[],0.25)[0]
    radar('concurrency','imap','2')
    second = stack.enter_context(listeners[1].accept()[0])
    assert not select.select(listeners,[],[],0.25)[0]
    # A different channel can finish a scan while both IMAP slots are occupied.
    isolated = api(p+'/sources',dict(kind='feishu',target='oc_local_fixture'))['id']
    with closing(sqlite3.connect(Path(directory)/'cala.sqlite')) as db:
        db.execute("UPDATE radar_sources SET since=0 WHERE id=?", [isolated])
        db.commit()
    wait_for(lambda: any(s['id']==isolated and s['error'] for s in api(p)['sources']))
    radar('concurrency','imap','1')
    second.close()
    assert not select.select(listeners,[],[],0.4)[0]
    first.close()
    third = stack.enter_context(listeners[2].accept()[0])
    api(p+'/stop',{})
    third.close()
    time.sleep(.3)
    assert next(s for s in api(p)['sources'] if s['id']==source_ids[2])['error'] is None
    print('PASS: Radar starts and follows up in one session, including duplicate delivery, approval, pause, restart, manual mode and archive')
