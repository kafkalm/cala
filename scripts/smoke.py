#!/usr/bin/env python3
"""HTTP integration tests: two clients, CLI protocol, recovery, exclusion, errors."""
import http.client
import json
from contextlib import closing
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]
TOKEN = 'cala-smoke-token-not-a-real-secret-0000'

with tempfile.TemporaryDirectory(prefix='cala-test-') as tmp:
    data = Path(tmp) / 'data'
    work = Path(tmp) / 'work'
    other = Path(tmp) / 'other'
    work.mkdir()
    other.mkdir()
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    base = f'http://127.0.0.1:{port}'
    env = dict(os.environ, CALA_DATA_DIR=str(data), CALA_TOKEN=TOKEN,
               CALA_LISTEN=f'127.0.0.1:{port}', CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'),
               CALA_RUN_TIMEOUT_SECS='2')  # Legacy settings must not kill live turns.
    process = None
    log = tempfile.TemporaryFile()

    def request(path, body=None, status=200, token=TOKEN, method=None):
        headers = {'Content-Type': 'application/json'}
        if token:
            headers['Authorization'] = f'Bearer {token}'
        req = urllib.request.Request(base+path, data=None if body is None else json.dumps(body).encode(), headers=headers, method=method)
        try:
            response = urllib.request.urlopen(req, timeout=5)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            payload = response.read()
            assert response.status in (status if isinstance(status,tuple) else (status,)), (path, response.status, payload)
            return json.loads(payload)

    def archive_round_trip(space_id, topic_id):
        # A client may send {} in the next packet. Both actions must leave
        # the connection usable for the next request, even in that case.
        path = f'/v1/topics/{topic_id}/archive'
        with closing(http.client.HTTPConnection('127.0.0.1', port, timeout=5)) as connection:
            connection.connect()
            sock = connection.sock
            for method in ('POST', 'DELETE'):
                connection.putrequest(method, path)
                connection.putheader('Authorization', 'Bearer ' + TOKEN)
                connection.putheader('Content-Type', 'application/json')
                connection.putheader('Content-Length', '2')
                connection.endheaders()
                time.sleep(.01)
                connection.send(b'{}')
                response = connection.getresponse()
                result = json.loads(response.read())
                assert response.status == 200, result
                assert (result['status'] == 'archived') == (method == 'POST')
            connection.request('GET', f'/v1/spaces/{space_id}/archive', headers={'Authorization': 'Bearer ' + TOKEN})
            response = connection.getresponse()
            page = json.loads(response.read())
            assert response.status == 200 and page['items'] == [], page
            assert connection.sock is sock

    def start():
        global process
        process = subprocess.Popen([str(ROOT/'target/debug/cala-core')], env=env, stdout=log, stderr=log)
        for _ in range(100):
            if process.poll() is not None:
                log.seek(0)
                raise AssertionError(log.read().decode())
            try:
                request('/health')
                return
            except urllib.error.URLError:
                time.sleep(0.03)
        raise AssertionError('Host did not start')

    def stop():
        process.terminate()
        assert process.wait(timeout=5) == 0

    def task(prompt='hello', topic=None):
        return request('/v1/tasks', {'topic_id': topic or topic_id, 'title': prompt, 'prompt': prompt})

    def wait(task_id, expected='completed'):
        for _ in range(150):
            value = request('/v1/tasks/'+task_id)
            if value['status'] == expected:
                return value
            assert value['status'] in ('running','waiting_for_approval','needs_input'), value
            time.sleep(.03)
        raise AssertionError('Task stuck running')

    def active(task_id):
        for _ in range(100):
            value=request('/v1/tasks/'+task_id)
            if value['session']['active_turn_id']:
                return value['session']['active_turn_id']
            time.sleep(.02)
        raise AssertionError('No active turn')

    def start_task(prompt='hello', topic=None):
        value=task(prompt,topic)
        request('/v1/tasks/'+value['id']+'/run', {})
        return value['id']

    def pending(task_id):
        return request('/v1/tasks/'+task_id+'/requests')['requests']

    def answer(task_id, req_id, response, status=200):
        return request('/v1/tasks/'+task_id+'/requests/'+req_id+'/respond', {'response':response}, status=status)

    try:
        start()
        try:
            with urllib.request.urlopen(base + '/app', timeout=5):
                raise AssertionError('Removed browser workspace is still available')
        except urllib.error.HTTPError as error:
            assert error.code == 404, error.code
        def git_at(directory,*args):
            return subprocess.check_output(['git','-C',str(directory),*args],text=True).strip()
        assert git_at(data/'inspiration','rev-list','--count','HEAD')=='1'
        assert not (data/'worktrees').exists()
        invites = '/v1/pairing/invites'
        claims = '/v1/pairing/claim'
        endpoints = {'local_url':base, 'remote_url':'https://mini.example.org'}
        request(invites, endpoints, status=401, token=None)
        request(invites, dict(endpoints, remote_url='http://mini.example.org'), status=400)
        code = request(invites, endpoints)['qr_payload']['code']
        with sqlite3.connect(data/'cala.sqlite') as db:
            db.execute("UPDATE pairing_invites SET expires_at=?", (int(time.time()) - 1,))
        request(claims, {'code':code,'device_name':'Phone'}, status=401, token=None)
        config_path = '/v1/pairing/endpoints'
        host_id = request('/v1/pairing/host', token=None)['host_id']
        assert request(config_path) == dict(host_id=host_id, local_url=None, remote_url=None)
        request(invites, {}, status=409)
        request(config_path, endpoints, method='PUT', token=None, status=401)
        assert request(config_path, endpoints, method='PUT') == dict(endpoints, host_id=host_id)
        qr = request(invites, {})['qr_payload']
        assert qr['host_id'] == host_id
        assert qr['local_url'] == base and qr['remote_url'] == endpoints['remote_url']
        def redeem(_):
            return request(claims, {'code':qr['code'], 'device_name':'Phone'}, status=(200,401), token=None)
        with ThreadPoolExecutor(2) as pool:
            results = list(pool.map(redeem, range(2)))
        device, = [r for r in results if 'token' in r]
        device_token = device['token']
        first_board = request('/v1/snapshot?active=true')
        if first_board['device']['kind'] is None:
            assert 'revision' not in first_board and 'progress_key' not in first_board
        hardware = request('/v1/device/info')
        paired = request('/v1/snapshot', token=device_token)
        assert paired['device']['kind'] == hardware['kind']
        local = request('/v1/snapshot')
        assert paired.pop('snapshot_at') <= local.pop('snapshot_at') and paired == local, (paired, local)
        assert request(config_path, token=device_token) == dict(endpoints, host_id=host_id)
        listed, = request('/v1/devices')['devices']
        assert listed['online'] is True
        assert listed['id'] == device['device_id'] and listed['name'] == 'Phone'
        device_path = '/v1/devices/'+listed['id']
        for token, status in [(None, 401), ('wrong', 401), (device_token, 403)]:
            for method, path, body in [('POST', invites, endpoints), ('PUT', config_path, endpoints),
                                       ('GET', '/v1/devices', None), ('DELETE', device_path, None)]:
                request(path, body, method=method, token=token, status=status)
        request('/v1/snapshot', status=401, token=None)
        request('/v1/snapshot', status=401, token='wrong')
        assert request('/v1/snapshot')['projects'][0]['id'] == 'inspiration'
        project = request('/v1/projects', {'name': 'Cala Test', 'workdir': str(work)})
        request('/v1/projects', {'name': 'Cala Test', 'workdir': 'relative'}, status=400)
        topic_id = request('/v1/topics', {'project_id': project['id'], 'title': 'First topic'})['id']
        request('/v1/tasks', {'topic_id':'missing','title':'bad','prompt':'bad'}, status=400)
        t = start_task()
        first=wait(t)
        identity=first['session']
        request('/v1/tasks/'+t+'/run', {}, status=409)
        request('/v1/tasks/'+t+'/reply', {'prompt':'hold'})
        turn_id=active(t)
        side_path='/v1/tasks/'+t+'/session/side/'
        history_path=side_path+'history'
        assert request(history_path)=={'turns':[]}
        def ask_side(prompt, request_id=None, **extra):
            side=side_path+(request_id or str(uuid.uuid4()))
            assert request(side,{'prompt':prompt, **extra})=={'accepted':True}
            for _ in range(60):
                result=request(side)
                if not result.get('running'):
                    request(side,method='DELETE')
                    return result
                time.sleep(.01)
            raise AssertionError('Side chat did not finish')
        first_request=str(uuid.uuid4())
        assert ask_side('explain',first_request)=={'text':'Side: explain'}
        assert ask_side('recall')=={'text':'Side: explain'}
        assert 'error' in ask_side('fail')
        side=side_path+str(uuid.uuid4())
        request(side,{'prompt':'hold'})
        time.sleep(2.4)
        assert request(side)=={'running':True}
        request(side,method='DELETE')
        request(side,status=404)
        saved_side=request(history_path, token=device_token)['turns']
        assert [turn['question'] for turn in saved_side]==['explain','recall']
        assert all(turn['answer']=='Side: explain' and turn['agent']=='codex'
                   and turn['sent_at'] and turn['answered_at'] for turn in saved_side)
        assert saved_side[0]['id']==first_request
        # A pre-upgrade client owns its old protocol until it imports the local file.
        assert ask_side('recall',history=[['earlier','prior answer']])=={'text':'prior answer'}
        assert request(history_path)['turns']==saved_side
        legacy={'turns':[{'question':'earlier','answer':'prior answer'},
                         {'question':'recall','answer':'prior answer'}]}
        assert request(history_path,legacy)=={'imported':2}
        assert request(history_path,legacy)=={'imported':0}
        migrated=request(history_path)['turns']
        assert len(migrated)==4 and migrated[2:]==saved_side
        saved_side=migrated
        assert active(t)==turn_id
        assert 'Side: explain' not in json.dumps(request('/v1/events?task_id='+t))
        live = request('/v1/tasks/'+t+'?metrics=true')
        assert list(live)==['session'] and live['session']['active_turn_id']==turn_id
        request('/v1/tasks/'+t+'/steer', {'prompt':'wrong','expected_turn_id':'old'}, status=409)
        request('/v1/tasks/'+t+'/steer', {'prompt':'new direction','expected_turn_id':turn_id})
        assert wait(t)['session']==identity
        all_events=request('/v1/events?after=0')
        runtime=[e for e in all_events['events'] if e['task_id']==t and e['payload'].get('method')=='fixture/runtime']
        assert len(runtime)==1, 'Followup spawned a second app-server'
        assert any(e['kind']=='message.steered' for e in all_events['events'])
        cursor=all_events['next_cursor']
        assert request(f'/v1/events?after={cursor}')['events']==[]

        # More than a full queue on both sides of the steering acknowledgement.
        burst=start_task('hold')
        request('/v1/tasks/'+burst+'/steer', {'prompt':'fixture-burst','expected_turn_id':active(burst)})
        wait(burst)
        after=0
        deltas=[]
        while True:
            page=request(f'/v1/events?task_id={burst}&after={after}')
            if not page['events']: break
            after=page['next_cursor']
            deltas.extend(e['payload']['params']['delta'] for e in page['events']
                          if e['payload'].get('method')=='item/agentMessage/delta')
        assert deltas==list(map(str,range(1536)))
        request('/v1/tasks/'+burst+'/reply', {'prompt':'hello'})
        wait(burst)

        approval=start_task('approve')
        wait(approval,'waiting_for_approval')
        req=pending(approval)[0]
        assert any(r['id']==req['id'] for r in request('/v1/snapshot')['requests'])
        request('/v1/tasks/'+approval+'/run', {}, status=409)
        wait(start_task())
        answer(t, req['id'], {'kind':'approval','action_id':'accept'}, status=409)
        answer(approval, req['id'], {'kind':'approval','action_id':'acceptForSession'}, status=409)
        # A human may spend longer than the execution budget reviewing a request.
        time.sleep(2.2)
        assert request('/v1/tasks/'+approval)['status']=='waiting_for_approval'
        assert set(req)=={'id','task_id','status','interaction'}
        answer(approval,req['id'],{'decision':'accept'},status=409)
        answer(approval,req['id'],{'kind':'approval','action_id':'accept'})
        wait(approval)
        answer(approval,req['id'],{'kind':'approval','action_id':'accept'},status=409)
        assert not pending(approval)
        racing=start_task('approve')
        wait(racing,'waiting_for_approval')
        race_id=pending(racing)[0]['id']
        with ThreadPoolExecutor(max_workers=2) as clients:
            results=list(clients.map(lambda _: answer(racing,race_id,{'kind':'approval','action_id':'accept'},status=(200,409)),range(2)))
        assert sum(result.get('status')=='answered' for result in results)==1
        wait(racing)
        for prompt,decision,expected in [('file','decline','completed'),('approve','cancel','interrupted')]:
            tid=start_task(prompt)
            wait(tid,'waiting_for_approval')
            answer(tid,pending(tid)[0]['id'],{'kind':'approval','action_id':decision})
            wait(tid,expected)

        multi=start_task('multi')
        wait(multi,'waiting_for_approval')
        for _ in range(50):
            reqs=pending(multi)
            if len(reqs)==2: break
            time.sleep(.02)
        assert len(reqs)==2
        answer(multi,reqs[0]['id'],{'kind':'approval','action_id':'accept'})
        assert request('/v1/tasks/'+multi)['status']=='waiting_for_approval'
        answer(multi,reqs[1]['id'],{'kind':'approval','action_id':'decline'})
        wait(multi)

        question=start_task('question')
        wait(question,'needs_input')
        req=pending(question)[0]
        answer(question,req['id'],{'answers':{}},status=409)
        assert req['interaction']['questions'][0]['mode']=='text'
        cfg='/v1/tasks/'+question+'/session/config'
        selected=dict(agent='codex',provider_id=request(cfg)['effective']['provider_id'],model='fixture-worker',permission_mode='full_access')
        queued=request(cfg,selected,method='PUT')
        assert queued['pending'] and queued['selected']==dict(selected,reasoning_effort=None) and queued['effective']['permission_mode']=='approve_for_me'
        thread=request('/v1/tasks/'+question)['session']['native_session_id']
        assert pending(question)[0]['id']==req['id']
        answer(question,req['id'],{'kind':'question','answers':[{'question_id':'q0','text':'A'}]})
        wait(question)
        request('/v1/tasks/'+question+'/reply',{'prompt':'hello'})
        wait(question)
        assert request(cfg)['effective']==dict(selected,reasoning_effort='xhigh') and not request(cfg)['pending']
        assert request('/v1/tasks/'+question)['session']['native_session_id']==thread
        request(cfg,dict(selected,permission_mode='invalid'),method='PUT',status=400)
        wait(question)

        private=start_task('secret')
        wait(private,'needs_input')
        private_req,=pending(private)
        assert private_req['interaction']['questions'][0]['secret']
        answer(private,private_req['id'],{'kind':'question','answers':[{'question_id':'q0','text':'fixture-private-answer'}]})
        wait(private)
        with sqlite3.connect(data/'cala.sqlite') as db:
            row=db.execute('SELECT response FROM requests WHERE id=?',[private_req['id']]).fetchone()
            assert json.loads(row[0])=={'redacted':True}
            assert not db.execute('SELECT 1 FROM events WHERE task_id=? AND payload LIKE ?',[private,'%fixture-private-answer%']).fetchone()
        permissions=start_task('permissions')
        wait(permissions,'waiting_for_approval')
        req=pending(permissions)[0]
        assert [a['id'] for a in req['interaction']['actions']]==['accept','acceptForSession','decline']
        answer(permissions,req['id'],{'kind':'approval','action_id':'acceptForSession'})
        wait(permissions)
        computer=start_task('computer-use')
        wait(computer,'waiting_for_approval')
        req=pending(computer)[0]
        form=req['interaction']
        assert form['kind']=='approval' and form['detail']['reason']=='Allow Computer Use to use "Electron"?'
        assert [a['id'] for a in form['actions']]==['accept','acceptForSession','allow_always','decline','cancel']
        assert any(r['id']==req['id'] for r in request('/v1/snapshot')['requests'])
        answer(computer,req['id'],{'kind':'approval','action_id':'acceptForSession'})
        wait(computer)
        assert not pending(computer)
        answer(computer,req['id'],{'kind':'approval','action_id':'allow_always'},status=409)
        print('PASS: Codex Computer Use approval, session scope and stale response rejection')
        resolved=start_task('resolved')
        active(resolved)
        time.sleep(.1)
        assert not pending(resolved)
        assert request('/v1/tasks/'+resolved)['status']=='running'
        request('/v1/tasks/'+resolved+'/interrupt',{})
        wait(resolved,'interrupted')

        holding=start_task('hold')
        turn_id=active(holding)
        request('/v1/tasks/'+holding+'/run',{},status=409)
        wait(start_task())
        project2=request('/v1/projects',{'name':'Cala Test 2','workdir':str(other)})
        topic2=request('/v1/topics',{'project_id':project2['id'],'title':'Parallel'})['id']
        parallel=start_task(topic=topic2)
        wait(parallel)
        request('/v1/tasks/'+holding+'/reply',{'prompt':'steer via reply'})
        wait(holding)
        rejected=start_task('reject-steer')
        active(rejected)
        request('/v1/tasks/'+rejected+'/reply',{'prompt':'rejected'},status=409)
        assert request('/v1/tasks/'+rejected)['status']=='running'
        request('/v1/tasks/'+rejected+'/interrupt',{})
        wait(rejected,'interrupted')
        child=start_task('wrong-thread')
        active(child)
        time.sleep(.1)
        assert request('/v1/tasks/'+child)['status']=='running'
        request('/v1/tasks/'+child+'/interrupt',{})
        wait(child,'interrupted')
        for prompt in ['crash','malformed','failed']:
            failing=start_task(prompt)
            wait(failing,'failed')
        unknown=start_task('unsupported')
        wait(unknown)
        assert request(f'/v1/events?after={cursor}')['events'][0]['id']>cursor

        interrupted=start_task('approve')
        wait(interrupted,'waiting_for_approval')
        stale=pending(interrupted)[0]['id']
        original=request('/v1/tasks/'+interrupted)['session']['native_session_id']
        multi=start_task('multi')
        wait(multi,'waiting_for_approval')
        multi_ids=[r['id'] for r in pending(multi)]
        assert len(multi_ids)==2
        running=start_task('hold')
        active(running)
        saved=request('/v1/tasks/'+running)['session']
        steered=start_task('fixture-recovery')
        active(steered)
        updates=['frontend allowed','backend still blocked']
        for update in updates:
            request('/v1/tasks/'+steered+'/reply',{'prompt':update})
        question=start_task('question')
        wait(question,'needs_input')
        question_id=pending(question)[0]['id']
        stop()
        start()
        assert request(history_path)['turns']==saved_side
        assert ask_side('explain',first_request)=={'text':'Side: explain'}
        assert request(history_path)['turns']==saved_side
        request('/v1/snapshot', token=device_token)
        assert request('/v1/pairing/host', token=None) == {'host_id':host_id}
        assert request(config_path, token=device_token) == dict(endpoints, host_id=host_id)
        request(config_path, {'local_url':base}, method='PUT')
        assert request(invites, {})['qr_payload']['remote_url'] is None
        request(device_path, method='DELETE')
        request('/v1/snapshot', token=device_token, status=401)
        assert request('/v1/devices')['devices'] == []
        assert request('/v1/tasks/'+interrupted)['status']=='waiting_for_approval'
        assert pending(interrupted)[0]['id']==stale
        resumed=wait(running)['session']
        assert (resumed['id'],resumed['native_session_id'])==(saved['id'],saved['native_session_id'])
        wait(steered)
        history=request('/v1/events?task_id='+steered)['events']
        assert [e['kind'] for e in history if e['kind'] in ('started','message.steered')]==[
            'started','message.steered','message.steered']
        echoes=[e['payload']['params']['item']['content'][0]['text'] for e in history
                if e['payload'].get('method')=='item/started'
                and e['payload']['params']['item']['type']=='userMessage']
        assert echoes==updates[:1]
        result=next(e['payload']['summary'] for e in history if e['kind']=='completed')
        assert json.loads(result)==['fixture-recovery',*updates]
        request('/v1/tasks/'+steered+'/reply',{'prompt':'fresh turn'})
        wait(steered)
        history=request('/v1/events?task_id='+steered)['events']
        assert [e['payload']['summary'] for e in history if e['kind']=='completed']==[result,'Fixture completed']
        print('PASS: recovery preserves echoed and unconsumed steers as ordered context')
        assert request('/v1/tasks/'+question)['status']=='needs_input'
        answer(multi,multi_ids[0],{'kind':'approval','action_id':'decline'})
        assert [r['id'] for r in pending(multi)]==multi_ids[1:]
        process.kill()
        process.wait(timeout=5)
        start()
        assert [r['id'] for r in pending(multi)]==multi_ids[1:]
        answer(multi,multi_ids[1],{'kind':'approval','action_id':'accept'})
        wait(multi)
        assert pending(question)[0]['id']==question_id
        answer(question,question_id,{'kind':'question','answers':[{'question_id':'q0','text':'Blue'}]})
        wait(question)
        answer(interrupted,stale,{'kind':'approval','action_id':'invalid'},status=409)
        answer(interrupted,stale,{'kind':'approval','action_id':'accept'})
        answer(interrupted,stale,{'kind':'approval','action_id':'accept'},status=409)
        assert request('/v1/tasks/'+t)['session']==identity
        assert wait(interrupted)['session']['native_session_id']==original
        second=subprocess.run([str(ROOT/'target/debug/cala-core')],env=env,capture_output=True,timeout=5)
        assert second.returncode!=0 and b'Another Cala host' in second.stderr
        stop()
        with sqlite3.connect(data/'cala.sqlite') as db:
            db.execute("UPDATE tasks SET status='waiting_for_approval' WHERE id=?",(interrupted,))
        start()
        assert request('/v1/tasks/'+interrupted)['status']=='interrupted'
        space = request('/v1/spaces', {'name':'Studio'})
        sid = space['id']
        inspiration=data/'spaces'/sid/'inspiration'
        assert git_at(inspiration,'rev-list','--count','HEAD')=='1'
        initial_head=git_at(inspiration,'rev-parse','HEAD')
        (inspiration/'notes.txt').write_text('pending inspiration')
        idea=request('/v1/topics',{'project_id':space['inspiration_id'],'title':'Only save an idea'})
        assert idea['worktree'] is True and not (data/'worktrees'/idea['id']).exists()
        project = request('/v1/projects', {'name':'Cala Test 3','space_id':sid})
        topic = request('/v1/topics', {'project_id':project['id'],'title':'Build'})
        archive_round_trip(sid, topic['id'])
        assert Path(project['workdir']).is_dir()
        catalog = '/v1/workspace/connections'
        assert not request(catalog)['feishu']
        profile = data/'feishu-account.json'
        profile.write_text('{}')
        assert [row['id'] for row in request(catalog)['feishu']]==['default']
        binding = '/v1/connectors/feishu/bindings'
        request(binding, {'kind':'chat','project_id':project['id'],'target':'oc_space'})
        profile.unlink()
        account = request('/v1/connectors/feishu/accounts', {'name':'Studio Bot'})
        assert not request(catalog)['feishu']
        folder = data/'feishu-accounts'/account['id']
        folder.mkdir(parents=True)
        (folder/'feishu-account.json').write_text('{}')
        assert [row['id'] for row in request(catalog)['feishu']]==[account['id']]
        request('/v1/spaces/'+sid, {'name':'工作','feishu_account':account['id']}, method='PATCH')
        assert not request(binding+'?account=default')['bindings']
        assert not request(binding+'?account='+account['id'])['bindings']
        request('/v1/spaces/'+sid, {'feishu_account':'default'}, method='PATCH')
        chat, = request(binding+'?account=default')['bindings']
        assert (chat['kind'],chat['project_id'],chat['target'])==('chat',project['id'],'oc_space')
        request('/v1/spaces/'+sid,{'default_agent':'claude'},method='PATCH',status=400)
        request('/v1/projects/'+project['id'],{'default_agent':'claude'},method='PATCH')
        created = task(topic=topic['id'])
        assert created['session']['agent']=='claude'
        stop()
        start()
        assert git_at(inspiration,'rev-parse','HEAD')==initial_head
        assert git_at(inspiration,'status','--porcelain')=='?? notes.txt'
        saved = next(s for s in request('/v1/spaces') if s['id']==sid)
        assert saved['name']=='工作' and saved['inspiration_id']==space['inspiration_id']
        scoped = request('/v1/spaces/'+sid+'/snapshot')
        assert {p['id'] for p in scoped['projects']}=={project['id'],space['inspiration_id']}
        workspace = request('/v1/workspace/spaces/'+sid+'/snapshot')
        for field in ('projects', 'topics', 'tasks', 'requests'):
            assert {row['id'] for row in workspace[field]} == {row['id'] for row in scoped[field]}
        assert [k['id'] for k in scoped['tasks']]==[created['id']]
        assert all(k['id']!=created['id'] for k in request('/v1/spaces/personal/snapshot')['tasks'])
        assert request('/v1/tasks/'+t)['session']==identity
        print('PASS: named Spaces, scoped boards, account reuse, Project chat, restart')
        print('PASS: auth, hierarchy, resident session, steering, stale turn rejection, approvals accept/decline/cancel, multi-request routing, user questions, replay, per-task start exclusion, shared-workdir parallelism, interrupt, provider errors, long silent turns, restart, session continuity and pending request recovery')
    finally:
        if process and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        log.close()
