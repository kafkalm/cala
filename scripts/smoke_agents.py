#!/usr/bin/env python3
"""HTTP integration tests: two clients, CLI protocol, recovery, exclusion, errors."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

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
               CALA_RUN_TIMEOUT_SECS='2')
    process = None
    log = tempfile.TemporaryFile()

    def request(path, body=None, status=200, token=TOKEN, method=None):
        headers = {'Content-Type': 'application/json'}
        if token:
            headers['Authorization'] = f'Bearer {token}'
        req = urllib.request.Request(base+path, data=None if body is None and method!="PUT" else json.dumps(body).encode(), headers=headers, method=method)
        try:
            response = urllib.request.urlopen(req, timeout=5)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            payload = response.read()
            assert response.status in (status if isinstance(status,tuple) else (status,)), (path, response.status, payload)
            if response.status == 422:
                return payload.decode()
            return json.loads(payload)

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


    peer=str(ROOT/'scripts/fixtures/other_agent.py')
    env.update(CALA_CLAUDE_BIN=peer,CALA_OPENCODE_BIN=peer,CALA_GEMINI_BIN=peer)
    driver = Path(tmp) / 'cua-driver fixture'
    driver.write_text("""#!/usr/bin/env python3
import json, sys
assert sys.argv[1:] == ['mcp']
request = json.loads(sys.stdin.readline())
assert request['method'] == 'tools/list'
print(json.dumps({'jsonrpc': '2.0', 'id': request['id'], 'result': {'tools': [{'name': 'list_apps'}]}}))
""")
    driver.chmod(0o755)
    env.update(CALA_CUA_DRIVER_BIN=str(driver), CALA_TEST_DRIVER=str(driver))
    def create(provider,prompt):
        value=request('/v1/tasks',{'topic_id':topic_id,'title':prompt,'prompt':prompt,'provider':provider})
        assert value['session']['provider']==provider
        assert value['autonomy']=='supervised'
        request('/v1/tasks/'+value['id']+'/run',{})
        return value['id']
    try:
        start()
        # Two different models, then two different providers, sharing one checkout per run.
        repo=work/'repo'
        sub=repo/'src'
        sub.mkdir(parents=True)
        (sub/'seed').write_text('committed')
        def git(*args):
            return subprocess.check_output(['git','-C',str(repo),*args],text=True).strip()
        git('init','-q')
        git('add','src/seed')
        git('-c','user.name=Cala','-c','user.email=test@example.invalid','commit','-qm','seed')
        (sub/'seed').write_text('dirty')
        project=request('/v1/projects',{'name':'Repository','workdir':str(sub),'default_model':'fixture-lead'})
        codex_models=request('/v1/providers/codex/models')
        assert [item['id'] for item in codex_models['models']]==['fixture-lead','fixture-worker']
        assert request('/v1/providers/claude/models')['models'][0]['id']=='fixture-claude'
        assert request('/v1/providers/gemini/models')['status']=='unsupported'
        defaults='/v1/projects/'+project['id']
        assert project['default_model']=='fixture-lead'
        assert request(defaults,{'default_provider':'codex','default_worktree':True},method='PATCH')['default_model']=='fixture-lead'
        assert request(defaults,{'default_model':'fixture-worker'},method='PATCH')['default_model']=='fixture-worker'
        direct=request('/v1/topics',{'project_id':project['id'],'title':'Test shared tree','prompt':'hello'})
        assert direct['worktree'] and direct['entry_task_id'] is None
        shared=Path(tmp).resolve()/'data'/'worktrees'/direct['id']
        assert not shared.exists()
        run='/v1/topics/'+direct['id']+'/run'
        from concurrent.futures import ThreadPoolExecutor
        with ThreadPoolExecutor(2) as pool:
            first, duplicate=pool.map(lambda _:request(run,{}),range(2))
        assert first['id']==duplicate['id']
        second=request('/v1/tasks',{'topic_id':direct['id'],'title':'Second','prompt':'hello'})
        assert first['session']['model']==second['session']['model']=='fixture-worker'
        def new_task(**choice):
            return request('/v1/tasks',dict(topic_id=direct['id'],title='Model',prompt='hello',**choice))['session']
        assert new_task(model='fixture-lead')['model']=='fixture-lead'
        assert new_task(provider='claude')['model'] is None
        assert request(defaults,{'default_provider':'claude'},method='PATCH')['default_model'] is None
        request(defaults,{'default_provider':'codex','default_model':'fixture-lead'},method='PATCH')
        assert request(defaults,{'default_model':None},method='PATCH')['default_model'] is None
        assert Path(second['worktree'])==Path(first['worktree'])==shared
        request('/v1/tasks/'+second['id']+'/run',{})
        wait(first['id'])
        wait(second['id'])
        path='/v1/tasks/'+second['id']
        selected=dict(provider='claude',model='fixture-claude',account=None,access='supervised',reviewer='user')
        old=request(path)['session']
        assert request(path+'/session/config',selected,method='PUT')['effective']['provider']=='codex'
        assert request(path)['status']=='completed'
        stop(); start()
        assert request(path+'/session/config')['selected']==selected
        request(path+'/reply',{'prompt':'Continue in Claude'})
        switched=wait(second['id'])['session']
        assert switched['effective_config']==selected and switched['id']==old['id'] and switched['provider_id']!=old['provider_id']
        assert request(run,{})['id']==first['id']
        trees=[]
        for provider in ['codex','gemini','claude','opencode']:
            goal=request('/v1/topics',{'project_id':project['id'],'title':'Delegation','prompt':'fixture-delegation','orchestrate':provider=='gemini','worktree':True})
            if provider=='gemini':
                settings='/v1/projects/'+project['id']+'/orchestrator'
                body={'topic_id':goal['id'],'title':'Delegate','prompt':'fixture-delegation','worktree':True,
                      'provider':'codex','model':'fixture-worker','autonomy':'workspace-write'}
                assert request(settings) is None
                request('/v1/tasks',{**body,'orchestrate':True},status=409)
                config={'provider':provider,'model':'fixture-lead'}
                request(settings,config,method='PUT')
                assert request(settings)==config
                plain=request('/v1/tasks',body)
                assert not plain['orchestrate'] and plain['orchestration_id'] is None
                selected=request('/v1/topics/'+goal['id']+'/run',{'provider':'codex','model':'fixture-worker','autonomy':'workspace-write'})
                assert selected['orchestrate']
                flow=request('/v1/orchestrations/'+selected['orchestration_id'])
                assert flow['id']==selected['id']
                assert request(settings)==config
                request(settings,None,method='PUT')
                assert request(settings) is None
                assert request('/v1/topics/'+goal['id']+'/run',{})['id']==selected['id']
            else:
                flow=request('/v1/orchestrations',{'topic_id':goal['id'],'title':'Delegate','prompt':'fixture-delegation',
                    'worktree':True,'commander':{'provider':provider,'model':'fixture-lead'},
                    'worker':{'provider':'codex','model':'fixture-worker','autonomy':'workspace-write'}})
                assert flow['phase']=='queued'
                request('/v1/tasks/'+flow['id']+'/run',{})
            for _ in range(180):
                state=request('/v1/orchestrations/'+flow['id'])
                if state['phase'] in ('completed','failed','interrupted'):break
                time.sleep(.05)
            assert state['phase']=='completed' and state['result']=='Verified by commander',state
            assert len(state['dispatched_task_ids'])==2
            worker='/v1/tasks/'+state['dispatched_task_ids'][0]
            worker_task=request(worker)
            assert 'parent_task_id' not in worker_task and worker_task['topic_id']==goal['id'] and worker_task['orchestration_id']==flow['id']
            api='/v1/tasks/'+flow['id']+'/delegations'
            first=request(api+'/write')
            revised=request(api+'/revise')
            assert first['session_id']==revised['session_id']==worker_task['session']['id']
            children_api='/v1/tasks/'+flow['id']+'/dispatches'
            assert request(children_api,{'request_id':'write','instructions':'Write fixture marker'})==first
            request(children_api,{'request_id':'write','instructions':'Changed'},status=409)
            revision=dict(request_id='revise', instructions='Revise fixture marker', task_id=first['task_id'])
            assert request(children_api+'/rework', revision)==revised
            request(children_api+'/rework',dict(revision, request_id='write',instructions='Write fixture marker'),status=409)
            assert 'task_id' in request(children_api+'/rework',{'request_id':'missing','instructions':'Revise'},status=422)
            assert 'task_id' in request(children_api, revision,status=422)
            lead=request('/v1/tasks/'+state['commander_task_id'])
            tree=Path(worker_task['worktree'])
            assert tree == Path(lead['worktree']) and tree not in trees
            assert worker_task['session']['id']!=lead['session']['id']
            assert lead['session']['model']=='fixture-lead' and worker_task['session']['model']=='fixture-worker'
            (tree/'src'/'result.md').write_text('# Worker result')
            preview=request(worker+'/file',dict(path='result.md'))
            assert preview['path']=='result.md' and preview['task_id']==worker_task['id']
            assert not (sub/'result.md').exists()
            assert (tree/'src'/'worker-marker').read_text()=='done'
            assert (tree/'src'/'seed').read_text()=='committed'
            assert (sub/'seed').read_text()=='dirty' and not (sub/'worker-marker').exists()
            trees.append(tree)
        assert len(request('/v1/orchestrations?topic_id='+goal['id']))==1
        stop(); start()
        assert request('/v1/orchestrations/'+flow['id'])['phase']=='completed'
        request(worker+'/reply',{'prompt':'continue'})
        assert Path(wait(worker_task['id'])['worktree'])==trees[-1]
        # An approval remains attached to the worker, and interrupting it ends the flow.
        managed=request('/v1/orchestrations',{'topic_id':goal['id'],'title':'Human review',
            'prompt':'fixture-managed-approval','commander':{'provider':'codex'},'worker':{'provider':'codex'}})
        request('/v1/tasks/'+managed['id']+'/run',{})
        waiting_id=None
        for _ in range(120):
            children=request('/v1/orchestrations/'+managed['id'])['dispatched_task_ids']
            if children:waiting_id=children[0]
            if waiting_id and request('/v1/tasks/'+waiting_id)['status']=='waiting_for_approval':break
            time.sleep(.05)
        assert pending(waiting_id)
        route='/v1/orchestrations/'+managed['id']
        current=request(route)
        assert current['phase']=='running' and current['dispatched_task_ids']==[waiting_id]
        for target in [worker_task['id'],waiting_id,'unknown',managed['id']]:
            request('/v1/tasks/'+managed['id']+'/dispatches/rework',dict(request_id='wrong',instructions='Revise',task_id=target),status=409)
        assert request(route)['dispatched_task_ids']==[waiting_id]
        children_api='/v1/tasks/'+managed['id']+'/dispatches'
        created=request(children_api,dict(request_id='http-create',instructions='hello'))
        child_id=created['task_id']
        def wait_receipt(key):
            for _ in range(100):
                receipt=request('/v1/tasks/'+managed['id']+'/delegations/'+key)
                if receipt['status']=='completed':return receipt
                time.sleep(.03)
            raise AssertionError(receipt)
        wait_receipt('http-create')
        session=request('/v1/tasks/'+child_id)['session']
        assert session['provider_id']
        revision=request(children_api+'/rework',dict(request_id='http-revise',instructions='continue',task_id=child_id))
        assert revision['task_id']==child_id and revision['session_id']==session['id']
        wait_receipt('http-revise')
        assert request('/v1/tasks/'+child_id)['session']==session
        assert request(route)['dispatched_task_ids']==[waiting_id,child_id]
        time.sleep(2.3)
        assert request(route)['phase']=='running' and pending(waiting_id)
        stop(); start()
        assert request(route)['phase']=='running' and pending(waiting_id)
        answer(waiting_id,pending(waiting_id)[0]['id'],{'decision':'accept'})
        wait(managed['id'])

        # Opting in outside a repository reports the Git error, without invoking an agent.
        bad_topic=request('/v1/topics',{'project_id':'inspiration','title':'Non-repository','worktree':True})
        bad=request('/v1/tasks',{'topic_id':bad_topic['id'],'title':'No Git','prompt':'hello','worktree':True})
        request('/v1/tasks/'+bad['id']+'/run',{})
        wait(bad['id'],'failed')
        assert not Path(bad['worktree']).exists()
        print('PASS: model selection, commander delegation and review, isolated Git worktrees, resume')
        caps=request('/v1/providers')['providers']
        assert {p['id'] for p in caps}=={'codex','claude','opencode','gemini'}
        assert all(not p['capabilities']['steer'] for p in caps if p['id']!='codex')
        topic_id=request('/v1/topics',{'project_id':'inspiration','title':'Adapters'})['id']
        request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','provider':'unknown'},status=400)
        # Replace a live Codex at approval, then switch back after a Core restart.
        tid=start_task('approve')
        old=wait(tid,'waiting_for_approval')['session']
        expired=pending(tid)[0]['id']
        route='/v1/tasks/'+tid
        switch=route+'/switch-agent'
        spec={'request_id':'takeover','provider':'claude','model':'fixture','prompt':'review handoff fixture'}
        request(switch,spec)
        for _ in range(120):
            state=request(route)
            if state['session']['provider']=='claude' and state['status']=='completed':break
            time.sleep(.03)
        assert state['status']=='completed' and state['session']['provider']=='claude',state
        assert state['session']['id']==old['id'] and state['session']['provider_id']!=old['provider_id']
        assert not pending(tid)
        answer(tid,expired,{'decision':'accept'},status=409)
        assert request(switch,spec)['status']=='delivered'
        request(switch,{**spec,'prompt':'different'},status=409)
        history=request(route+'/session/history?limit=1')
        assert history['entries'][0]['text']=='approve' and history['next_after']
        later=request(route+'/session/history?after='+str(history['next_after']))['entries']
        assert any(e['role']=='assistant' and 'Completed fixture' in e['text'] for e in later)
        stop(); start()
        request(switch,{'request_id':'back','provider':'codex','prompt':'continue'})
        back=wait(tid)
        assert back['session']['id']==old['id'] and back['session']['provider_id']!=old['provider_id']
        events=request('/v1/tasks/'+tid+'/session/history')['entries']
        assert sum(e['role']=='handoff' for e in events)==2
        assert request(switch,spec)['status']=='delivered' and request(route)['session']==back['session']
        print('PASS: live agent switch, approval expiry, portable history, native Codex history injection, restart and idempotency')
        for provider in ['claude','opencode','gemini']:
            request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','provider':provider,'autonomy':'read-only'},status=400)
            tid=create(provider,'hello')
            first=wait(tid)
            identity=first['session']
            media=request('/v1/attachments',{'name':'input.png','data':'dGVzdA=='})
            request('/v1/tasks/'+tid+'/reply',{'prompt':'fixture-media','attachments':[media]})
            assert wait(tid)['session']==identity
            initial_events=request('/v1/events?after=0')['events']
            assert sum(e['task_id']==tid and e['kind']=='session.ready' for e in initial_events)==1
            for decision in ['accept','decline','cancel']:
                approval=create(provider,'approve')
                wait(approval,'waiting_for_approval')
                item=pending(approval)[0]
                result={'decision':decision} if provider=='claude' else ({'cancelled':True} if decision=='cancel' else {'option_id':'allow' if decision=='accept' else 'deny'})
                if provider!='claude':answer(approval,item['id'],{'option_id':'always'},status=409)
                answer(approval,item['id'],result)
                wait(approval,'interrupted' if decision=='cancel' else 'completed')
                answer(approval,item['id'],result,status=409)
            if provider=='claude':
                question=create(provider,'question')
                wait(question,'needs_input')
                item=pending(question)[0]
                answer(question,item['id'],{'answers':{}},status=409)
                assert item['interaction']['questions'][0]['options'][0]['description']=='First'
                answer(question,item['id'],{'kind':'question','answers':[{'question_id':'q0','option_ids':['o0']}]})
                wait(question)
            holding=create(provider,'hold')
            turn=active(holding)
            request('/v1/tasks/'+holding+'/steer',{'prompt':'new','expected_turn_id':turn},status=409)
            assert request('/v1/tasks/'+holding)['status']=='running'
            request('/v1/tasks/'+holding+'/stop',{})
            wait(holding,'interrupted')
            for failure in ['failed','crash','slow']:
                failing=create(provider,failure)
                wait(failing,'failed')
            approval=create(provider,'approve')
            wait(approval,'waiting_for_approval')
            stale=pending(approval)[0]['id']
            original=request('/v1/tasks/'+approval)['session']
            stop(); start()
            assert request('/v1/tasks/'+approval)['status']=='waiting_for_approval'
            answer(approval,stale,{'decision':'accept'} if provider=='claude' else {'option_id':'allow'})
            recovered=wait(approval)['session']
            assert recovered['id']==original['id'] and recovered['provider_id']==original['provider_id'] and recovered['provider']==provider
            print('PASS:',provider,'session continuity, approvals, cancellation, failures, questions/capabilities, restart')
        # Both CLI adapters consume the same executor-owned OpenRouter connection.
        connections = '/v1/model-connections'
        key = 'fixture-router-secret'
        router = request(connections, {'name':'Router','kind':'openrouter','api_key':key})
        rid = router['id']
        assert key not in json.dumps([router,request(connections)])
        path = data/'model-keys'/rid
        assert path.read_text() == key and (os.name=='nt' or path.stat().st_mode & 0o077 == 0)
        project = request('/v1/projects', {'name':'Router','default_connection_id':rid})
        topic = request('/v1/topics/start', {'project_id':project['id'],'title':'Connected task'})
        tid = topic['task']['id']
        current = wait(tid)['session']
        assert current['effective_config']['connection_id']==rid
        assert current['effective_config']['model']=='openrouter/auto'
        service_config={'provider':'claude','model':'fixture/router','connection_id':rid,'reviewer':'user','access':'supervised'}
        config_path='/v1/tasks/'+tid+'/session/config'
        result=request(config_path,service_config,method='PUT')
        assert result['effective']['provider']=='codex' and result['selected']==service_config|{'account':None}
        stop(); start()
        request('/v1/tasks/'+tid+'/reply',{'prompt':'continue'})
        switched=wait(tid)['session']
        assert switched['id']==current['id'] and switched['effective_config']['provider']=='claude'
        assert switched['effective_config']['connection_id']==rid
        selected=request(config_path,{'provider':'claude','model':'second-model','access':'supervised','reviewer':'user'},method='PUT')['selected']
        assert selected['connection_id']==rid
        assert key not in json.dumps(request('/v1/snapshot'))
        request(connections+'/'+rid,method='DELETE',status=409)
        class Catalog(BaseHTTPRequestHandler):
            def log_message(self, *args): pass
            def do_GET(self):
                if self.path!='/v1/models' or self.headers.get('Authorization')!='Bearer '+key:
                    self.send_error(401)
                    return
                self.send_response(200)
                self.end_headers()
                self.wfile.write(b'{"data":[{"id":"sample/model","name":"Sample Model"}]}')
        with ThreadingHTTPServer(('127.0.0.1',0),Catalog) as catalog:
            threading.Thread(target=catalog.serve_forever,daemon=True).start()
            try:
                spare=request(connections,{'kind':'responses','base_url':f'http://127.0.0.1:{catalog.server_port}/v1','api_key':key,'name':'Spare'})
                listing=request('/v1/providers/codex/models?connection_id='+spare['id'])
                assert listing['models']==[{'id':'sample/model','name':'Sample Model'}]
            finally:
                catalog.shutdown()
        native=request('/v1/tasks',{'title':'Native','prompt':'test','topic_id':topic['topic']['id'],'connection_id':None})
        assert native['session']['connection_id'] is None
        request('/v1/providers/claude/models?connection_id='+spare['id'],status=400)
        request(connections+'/'+spare['id'],{'name':'Rotated','api_key':'fixture-rotated'},method='PATCH')
        assert (data/'model-keys'/spare['id']).read_text()=='fixture-rotated'
        request(connections+'/'+spare['id'],method='DELETE')
        assert not (data/'model-keys'/spare['id']).exists()
        print('PASS: model connections, executor secrets, Project defaults, Codex/Claude launch and Session handoff')
        # Resume must fail visibly when an ACP peer does not advertise history loading.
        stop()
        env['CALA_TEST_NO_LOAD']='1'
        start()
        tid=create('opencode','hello')
        original=wait(tid)['session']
        stop(); start()
        request('/v1/tasks/'+tid+'/reply',{'prompt':'continue'})
        recovered=wait(tid,'failed')['session']
        assert recovered['id']==original['id'] and recovered['provider_id']==original['provider_id']
        print('PASS: unsupported ACP resume preserves identity and refuses new history')
    finally:
        if process and process.poll() is None:
            process.terminate()
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:process.kill();process.wait()
        log.close()
