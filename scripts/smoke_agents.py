#!/usr/bin/env python3
"""HTTP integration tests: two clients, CLI protocol, recovery, exclusion, errors."""
import json
import os
from pathlib import Path
import sqlite3
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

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
               CALA_RUN_TIMEOUT_SECS='2', OPENCODE_AUTH_CONTENT='{}')
    process = None
    log = tempfile.TemporaryFile()

    def request(path, body=None, status=200, token=TOKEN, method=None,key=None):
        headers = {'Content-Type': 'application/json'}
        if key: headers["Idempotency-Key"]=key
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
    agy = Path(tmp)/"agy"
    agy.symlink_to(peer)
    from fixtures.acp_clients import CLIENTS, AUTO, DELEGATED
    for agent in ('pi','dsh',*CLIENTS):
        binary=Path(tmp)/agent
        binary.symlink_to(peer)
        env['CALA_'+agent.upper()+'_BIN']=str(binary)
    env["ZCODE_CJS"]=peer
    env.update(CALA_AGY_BIN=str(agy),CALA_CLAUDE_BIN=peer,CALA_OPENCODE_BIN=peer)
    driver = Path(tmp) / 'cua-driver fixture'
    env['CALA_CUA_DRIVER_BIN'] = str(driver)
    def create(provider,prompt):
        value=request('/v1/tasks',{'topic_id':topic_id,'title':prompt,'prompt':prompt,'agent':provider})
        assert value['session']['agent']==provider
        defaults=next(a['defaults'] for a in request('/v1/agents')['agents'] if a['id']==provider)
        assert value['permission_mode']==defaults['permission_mode']
        request('/v1/tasks/'+value['id']+'/run',{})
        return value['id']
    env['CALA_TEST_CODEX_ROOT']=str(work/'repo'/'src')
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
        project=request('/v1/projects',{'name':'Cala Test','workdir':str(sub),'default_model':'fixture-lead','default_reasoning_effort':'low'})
        codex_models=request('/v1/agents/codex/models')
        assert [item['id'] for item in codex_models['models']]==['fixture-lead','fixture-worker']
        assert request('/v1/agents/claude/models')['models'][0]['id']=='fixture-claude'
        request('/v1/agents/unknown/models',status=400)
        defaults='/v1/projects/'+project['id']
        assert project['default_model']=='fixture-lead'
        assert request(defaults,{'default_agent':'codex','default_worktree':True},method='PATCH')['default_model']=='fixture-lead'
        assert project['default_reasoning_effort']=='low'
        assert request(defaults,{'default_reasoning_effort':'high'},method='PATCH')['default_reasoning_effort']=='high'
        request(defaults,{'default_reasoning_effort':'unsupported'},status=400,method='PATCH')
        saved=next(p for p in request('/v1/snapshot?projects_only=true')['projects'] if p['id']==project['id'])
        assert saved['default_reasoning_effort']=='high'
        changed=request(defaults,{'default_model':'fixture-worker'},method='PATCH')
        assert changed['default_model']=='fixture-worker' and changed['default_reasoning_effort'] is None
        direct=request('/v1/topics',{'project_id':project['id'],'title':'Test shared tree','prompt':'hello'})
        assert direct['worktree'] and direct['entry_task_id'] is None
        config_topic=request('/v1/topics',{'project_id':project['id'],'title':'Session config','worktree':False})
        native_default=request('/v1/tasks',{'topic_id':config_topic['id'],'title':'native default','prompt':'hello','model':None})
        assert native_default['session']['model'] is None
        trees=Path(tmp).resolve()/'data'/'worktrees'/'repo'
        assert not trees.exists()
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
        assert new_task(agent='claude')['model'] is None
        request(defaults,{'default_model':'fixture-lead','default_reasoning_effort':'high'},method='PATCH')
        assert new_task()['reasoning_effort']=='high'
        assert new_task(model='fixture-lead',reasoning_effort='low')['reasoning_effort']=='low'
        assert request(defaults,{'default_reasoning_effort':None},method='PATCH')['default_reasoning_effort'] is None
        assert request(defaults,{'default_agent':'claude'},method='PATCH')['default_model'] is None
        request(defaults,{'default_agent':'codex','default_model':'fixture-lead'},method='PATCH')
        assert request(defaults,{'default_model':None},method='PATCH')['default_model'] is None
        shared=Path(first['worktree'])
        assert Path(second['worktree'])==shared and shared.parent==trees and shared.name.isalpha()
        request('/v1/tasks/'+second['id']+'/run',{})
        wait(first['id'])
        wait(second['id'])
        info=request('/v1/tasks/'+first['id']+'/files')['root']
        assert info['name']=='repo' and Path(info['path'])==shared/'src'
        assert Path(info['project_path'])==sub.resolve()
        def native_events(task, method):
            page=request('/v1/events?task_id='+task)
            return [e['payload']['params'] for e in page['events'] if e['payload'].get('method')==method]
        assert [e['name'] for e in native_events(first['id'],'fixture/name')]==['Test shared tree']
        assert [e['name'] for e in native_events(second['id'],'fixture/name')]==['Test shared tree · Second']
        path='/v1/tasks/'+second['id']
        request(path+'/reply',{'prompt':'fixture-reroute'})
        rerouted=wait(second['id'])['session']['effective_config']
        assert rerouted['model']=='fallback' and rerouted['reasoning_effort'] is None
        request(path+'/reply',{'prompt':'normal turn'})
        restored=wait(second['id'])['session']['effective_config']
        assert restored['model']=='fixture-worker' and restored['reasoning_effort']=='xhigh'
        # A live Codex accepts per-turn effort, including a return to the model default.
        config=path+'/session/config'
        original=request(config)['selected']
        pid=native_events(second['id'],'fixture/runtime')[0]['pid']
        for effort in ('medium','high','high',None):
            request(config,dict(original,reasoning_effort=effort),method='PUT')
            request(path+'/reply',{'prompt':'fixture-effort'})
            actual=wait(second['id'])['session']['effective_config']
            assert actual==dict(restored,reasoning_effort=effort or 'xhigh'),actual
            assert native_events(second['id'],'fixture/effort')[-1]==dict(pid=pid,effort=effort or 'xhigh')
        changes=[e['payload'] for e in request('/v1/events?task_id='+second['id'])['events']
                 if e['kind']=='session.ready' and 'previous_configuration' in e['payload']]
        assert [(c['previous_configuration']['reasoning_effort'],c['configuration']['reasoning_effort'])
                for c in changes]==[('xhigh','medium'),('medium','high'),('high','xhigh')],changes
        request(config,dict(original,service_tier='missing'),status=400,method='PUT')
        for tier in ('priority','ultrafast','default',None):
            request(config,dict(original,service_tier=tier),method='PUT')
            request(path+'/reply',{'prompt':'fixture-speed'})
            actual=wait(second['id'])['session']['effective_config']
            assert actual.get('service_tier')==tier and actual['reasoning_effort']=='xhigh',actual
            assert native_events(second['id'],'fixture/speed')[-1]==dict(pid=pid,tier=tier)
        selected=dict(agent='claude',model='fixture-claude',provider_id='native-claude',permission_mode='ask_for_approval')
        old=request(path)['session']
        effective=request(path+'/session/config',selected,method='PUT')['effective']
        assert effective['agent']=='codex' and effective['reasoning_effort']=='xhigh'
        assert request(path)['status']=='completed'
        speed_route='/v1/agents/codex/defaults'
        speed_choice=dict(provider_id='native-codex',model='fixture-worker',reasoning_effort='high',service_tier='ultrafast')
        request(speed_route,speed_choice,method='PUT')
        request(speed_route,dict(speed_choice,service_tier='missing'),method='PUT',status=400)
        stop(); start()
        assert request(speed_route)['selection']==speed_choice
        def project_snapshot():
            return next(p for p in request('/v1/snapshot?projects_only=true')['projects'] if p['id']==project['id'])
        assert project_snapshot()['agent_default']==speed_choice
        assert new_task()['service_tier']=='ultrafast'
        request(defaults,{'default_model':'fixture-worker','default_service_tier':'default'},method='PATCH')
        assert 'agent_default' not in project_snapshot()
        assert new_task()['service_tier']=='default'
        request(defaults,{'default_model':None},method='PATCH')
        assert project_snapshot()['agent_default']==speed_choice
        request(speed_route,method='DELETE')
        assert 'agent_default' not in project_snapshot()
        del env['CALA_TEST_CODEX_ROOT']
        request('/v1/tasks/'+first['id']+'/reply',{'prompt':'Back to Codex'})
        wait(first['id'])
        assert len(native_events(first['id'],'fixture/assigned'))==1
        assert len(native_events(first['id'],'fixture/name'))==1
        assert request(path+'/session/config')['selected']==dict(selected,reasoning_effort=None)
        request(path+'/reply',{'prompt':'Continue in Claude'})
        switched=wait(second['id'])['session']
        assert switched['effective_config']==dict(selected,reasoning_effort='high') and switched['id']==old['id'] and switched['native_session_id']!=old['native_session_id']
        assert request(run,{})['id']==first['id']
        trees=[]
        for provider in ['codex','agy','claude','opencode','pi','dsh']:
            goal=request('/v1/topics',{'project_id':project['id'],'title':'Delegation','prompt':'fixture-delegation','orchestrate':provider=='agy','worktree':True})
            if provider=='agy':
                settings='/v1/projects/'+project['id']+'/orchestrator'
                body={'topic_id':goal['id'],'title':'Delegate','prompt':'fixture-delegation',
                      'agent':'codex','model':'fixture-worker','permission_mode':'ask_for_approval'}
                assert request(settings) is None
                for old_option in ('worktree','orchestrate'):
                    request('/v1/tasks',{**body,old_option:True},status=422)
                config={'agent':provider,'model':'fixture-lead'}
                request(settings,config,method='PUT')
                assert request(settings)==config
                team=request('/v1/tasks',dict(body,collaborate=True,commander_permission_mode='ask_for_approval',permission_mode='approve_for_me'))
                assert team['permission_mode']=='ask_for_approval'
                plain=request('/v1/tasks',body)
                assert not plain['orchestrate'] and plain['orchestration_id'] is None
                selected=request('/v1/topics/'+goal['id']+'/run',{'agent':'codex','model':'fixture-worker','permission_mode':'ask_for_approval'})
                assert selected['orchestrate']
                flow=request('/v1/orchestrations/'+selected['orchestration_id'])
                assert flow['id']==selected['id']
                assert request(settings)==config
                request(settings,None,method='PUT')
                assert request(settings) is None
                assert request('/v1/topics/'+goal['id']+'/run',{})['id']==selected['id']
            else:
                flow=request('/v1/orchestrations',{'topic_id':goal['id'],'title':'Delegate','prompt':'fixture-delegation',
                    'commander':{'agent':provider,'model':'fixture-lead'},
                    'worker':{'agent':'codex','model':'fixture-worker','permission_mode':'ask_for_approval'}})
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
            side='/v1/tasks/'+lead['id']+'/session/side/24592438-e7b6-4f03-b2ab-a18c44aaf99e'
            request(side,{'prompt':'explain','history':[]})
            for _ in range(80):
                side_reply=request(side)
                if not side_reply.get('running'): break
                time.sleep(.02)
            assert side_reply=={'text':'Side: explain'},(provider,side_reply)
            request(side,method='DELETE')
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
            'prompt':'fixture-managed-approval','commander':{'agent':'codex'},'worker':{'agent':'codex'}})
        request('/v1/tasks/'+managed['id']+'/run',{})
        waiting_id=None
        for _ in range(120):
            children=request('/v1/orchestrations/'+managed['id'])['dispatched_task_ids']
            if children:waiting_id=children[0]
            if waiting_id and request('/v1/tasks/'+waiting_id)['status']=='waiting_for_approval':break
            time.sleep(.05)
        assert pending(waiting_id)
        # A CLI timeout must leave the worker and its approval intact. Follow
        # the printed recovery command from a terminal without session context.
        check = ['task','result','approval','--commander',managed['id']]
        terminal = dict(env,CALA_URL=base)
        # A parent Cala session's pipe takes precedence over the test Core URL.
        for key in ('CALA_CLI_DIR','CALA_ROLE','CALA_SESSION_ID','CALA_TASK_ID',
                    'CALA_TOPIC_ID','CALA_PROJECT_ID','CALA_SPACE_ID','CALA_FLOW_ID'):
            terminal.pop(key,None)
        timed_out = subprocess.run([ROOT/'target/debug/cala','--json',*check,'--wait','--timeout','1'],
                                   env=terminal,capture_output=True,text=True,timeout=5)
        assert timed_out.returncode == 1 and not timed_out.stdout, timed_out
        assert 'cala '+' '.join(check) in json.loads(timed_out.stderr)['error'], timed_out
        receipt = json.loads(subprocess.check_output([ROOT/'target/debug/cala','--json',*check],
                                                      env=terminal,timeout=5))
        assert receipt['task_id']==waiting_id and pending(waiting_id), receipt
        route='/v1/orchestrations/'+managed['id']
        current=request(route)
        assert current['phase']=='running' and current['dispatched_task_ids']==[waiting_id]
        # Unknown IDs fail lookup before dispatch eligibility is evaluated.
        for target, status in [(worker_task['id'],409),(waiting_id,409),('unknown',404),(managed['id'],409)]:
            request('/v1/tasks/'+managed['id']+'/dispatches/rework',dict(request_id='wrong',instructions='Revise',task_id=target),status=status)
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
        assert session['native_session_id']
        revision=request(children_api+'/rework',dict(request_id='http-revise',instructions='continue',task_id=child_id))
        assert revision['task_id']==child_id and revision['session_id']==session['id']
        wait_receipt('http-revise')
        assert request('/v1/tasks/'+child_id)['session']==session
        assert request(route)['dispatched_task_ids']==[waiting_id,child_id]
        time.sleep(2.3)
        assert request(route)['phase']=='running' and pending(waiting_id)
        stop(); start()
        assert request(route)['phase']=='running' and pending(waiting_id)
        answer(waiting_id,pending(waiting_id)[0]['id'],{'kind':'approval','action_id':'accept'})
        wait(managed['id'])

        # Exercise the actual startup sweep on an aged, completed Topic and resume its Session.
        stop()
        env['GIT_COMMITTER_DATE']='2000-01-01T00:00:00Z'
        start()
        idle=request('/v1/topics/start',{'project_id':project['id'],'title':'Retain branch','prompt':'hello','worktree':True})
        saved=wait(idle['task']['id'])
        retained=Path(saved['worktree'])
        (retained/'src'/'artifact.txt').write_text('keep this commit')
        git('-C',str(retained),'add','src/artifact.txt')
        subprocess.run(['git','-C',str(retained),'-c','user.name=Cala','-c','user.email=test@example.invalid','commit','-qm','fixture artifact'],env=env,check=True)
        tip=git('-C',str(retained),'rev-parse','HEAD')
        # Collection requires a done Topic. A completed Task may still be
        # checking for a reply, and a restart would leave it for verification.
        for _ in range(100):
            board = request('/v1/snapshot')
            lane = next(t['status'] for t in board['topics'] if t['id']==idle['topic']['id'])
            if lane != 'working': break
            time.sleep(.03)
        assert lane == 'done', request('/v1/tasks/'+saved['id'])
        # An unread result keeps the worktree alive even after the Topic is done.
        unread = next(t['unread_event'] for t in board['tasks'] if t['id']==saved['id'])
        request('/v1/tasks/read', {saved['id']:unread})
        stop()
        with sqlite3.connect(Path(tmp)/'data'/'cala.sqlite') as fixture_db:
            fixture_db.execute("UPDATE topics SET worktree_activity_at=946684800000 WHERE id=?",(idle['topic']['id'],))
        del env['GIT_COMMITTER_DATE']
        start()
        for _ in range(150):
            if not retained.exists(): break
            time.sleep(.03)
        if retained.exists():
            log.seek(0)
            raise AssertionError((git('-C',str(retained),'status','--porcelain','--ignored'),git('-C',str(retained),'reflog','show','-1','--format=%H','HEAD'),log.read().decode()[-1800:]))
        assert git('rev-parse','cala/'+retained.name)==tip
        preview=urllib.request.Request(base+'/v1/tasks/'+saved['id']+'/file?path=artifact.txt',headers={'Authorization':f'Bearer {TOKEN}'})
        with urllib.request.urlopen(preview,timeout=5) as file:
            assert file.read()==b'keep this commit'
        request('/v1/tasks/'+saved['id']+'/reply',{'prompt':'continue'})
        resumed=wait(saved['id'])
        assert resumed['session']['native_session_id']==saved['session']['native_session_id']
        assert git('-C',str(retained),'rev-parse','HEAD')==tip and (retained/'src'/'artifact.txt').read_text()=='keep this commit'
        print('PASS: startup worktree collection, retained branch and session resume')

        # Plain directories are initialized once; legacy flags cannot disable isolation.
        plain=Path(tmp)/'plain-project'
        plain.mkdir()
        (plain/'original.txt').write_text('original')
        initialized=request('/v1/projects',{'name':'Cala Test 2','workdir':str(plain),'default_worktree':False})
        assert initialized['default_worktree'] is True
        assert git('-C',str(plain),'show','HEAD:original.txt')=='original'
        baseline=git('-C',str(plain),'rev-parse','HEAD')
        (plain/'original.txt').write_text('pending change')
        for route in ['/v1/topics','/v1/topics/start']:
            created=request(route,{'project_id':initialized['id'],'title':'Initialized repository','prompt':'hello','worktree':False})
            goal=created.get('topic',created)
            assert goal['worktree'] is True
            if 'task' in created:
                finished=wait(created['task']['id'])
                assert finished['worktree']
        assert git('-C',str(plain),'rev-parse','HEAD')==baseline
        assert (plain/'original.txt').read_text()=='pending change'
        managed=request('/v1/projects',{'name':'Cala Test 3','default_worktree':True})
        assert git('-C',managed['workdir'],'rev-list','--count','HEAD')=='1'
        assert request('/v1/projects/inspiration',{'default_worktree':False},method='PATCH')['default_worktree'] is True
        print('PASS: model selection, commander delegation and review, isolated Git worktrees, resume')
        caps=request('/v1/agents')['agents']
        assert {p['id'] for p in caps}=={'codex','claude','opencode','agy','pi','dsh',*CLIENTS}
        assert all(not p['capabilities']['steer'] for p in caps if p['id']!='codex')
        for agent in ('pi','dsh',*CLIENTS):
            catalog=request('/v1/agents/'+agent+'/models')
            assert [m['id'] for m in catalog['models']]==['fixture-a','fixture-b']
            if agent=='qwen':
                assert [m['is_default'] for m in catalog['models']]==[False,True]
            else:
                assert all(m['reasoning_efforts']==['deep'] for m in catalog['models'])
        topic_id=request('/v1/topics',{'project_id':'inspiration','title':'Adapters'})['id']
        def acp_cli(*args):
            result = subprocess.check_output(
                [ROOT/'target/debug/cala', '--json', 'agent', *args],
                env=terminal, text=True)
            return json.loads(result)
        registered = acp_cli('register','Custom Test',env['CALA_MIMO_BIN'],'acp')['id']
        assert registered=='acp-local-custom-test'
        adapters={a['id']:a for a in acp_cli('list')['agents']}
        assert adapters[registered]['source']=='local'
        assert adapters['hermes']['source']=='builtin'
        assert adapters[registered]['transport']==adapters['hermes']['transport']=='acp'
        assert adapters['codex']['transport']=='app-server'
        assert adapters['claude']['transport']=='stream-json'
        endpoint='/v1/agents/registrations'
        request(endpoint,dict(source='local',name='Custom Test',command='/usr/bin/false'),status=400)
        request(endpoint,dict(source='local',name='Not ACP',command='/usr/bin/false'),status=400)
        def installed_names():
            return {a['id']:a.get('name') for a in request('/v1/agents/installations?executables_only=true')['agents'] if a['installed']}
        assert installed_names()[registered]=='Custom Test'
        def launch_for(agent):
            return next(row['launch'] for row in request('/v1/agents/installations')['agents'] if row['id']==agent)
        assert launch_for(registered)['arguments']=='acp'
        local=dict(source='local',name='With Environment',command=env['CALA_MIMO_BIN'],arguments='acp',environment={'NO_COLOR':'1'})
        request(endpoint,dict(local,environment={'BAD KEY':'1'}),status=400)
        custom=request(endpoint,local)['id']
        launch=launch_for(custom)
        assert launch['arguments']=='acp' and launch['environment']==['NO_COLOR']
        request('/v1/agents/'+custom+'/launch',dict(arguments="'acp'",environment={'NO_COLOR':None},permission_mode=launch['permission_mode']),method='PUT')
        saved=json.loads((data/'agents'/custom/'launch.json').read_text())
        assert saved['environment']==local['environment'] and saved['arguments']=="'acp'"
        assert len(request('/v1/agents/'+custom+'/models')['models'])==2
        assert acp_cli('remove',custom)['removed']
        assert not (data/'agents'/custom/'launch.json').exists()
        assert len(request('/v1/agents/'+registered+'/models')['models'])==2
        custom_task=create(registered,'hello')
        wait(custom_task)
        stop();start()
        assert installed_names()[registered]=='Custom Test'
        request('/v1/tasks/'+custom_task+'/reply',{'prompt':'after restart'})
        wait(custom_task)
        assert acp_cli('remove',registered)['removed']
        assert registered not in installed_names()
        assert request('/v1/tasks/'+custom_task)['session']['agent']==registered
        assert Path(env['CALA_MIMO_BIN']).exists()
        print('PASS: custom ACP registration, model discovery, task, restart and removal')
        # A single Cala server across all transports, with optional desktop tools.
        wait(create('codex', 'fixture-desktop-absent'))
        driver.write_text('#!/bin/sh\nexit 1\n')
        driver.chmod(0o755)
        wait(create('agy', 'fixture-desktop-absent'))
        driver.write_text((ROOT/'scripts/fixtures/cua_driver.py').read_text())
        for agent in caps:
            wait(create(agent['id'], 'fixture-desktop-installed'))
            trace = driver.with_suffix('.calls')
            assert trace.read_text().splitlines() == ['denied', 'Cala', 'exit', 'retry'], agent
            trace.unlink()
        driver.unlink()
        wait(create('claude', 'fixture-desktop-absent'))
        print('PASS: Cala MCP desktop discovery, forwarding and recovery across six adapters')
        for agent in ('codex','claude','opencode','agy'):
            context_task=create(agent,'context sample')
            session=wait(context_task)['session']
            if agent=='claude':
                assert session['output_tokens_per_second']==40 and session['output_rate']['basis']=='model_api'
            else:
                assert session['output_rate']['output_tokens']==21 and session['output_rate']['basis']=='observed_active_turn', agent
                assert session['output_tokens_per_second']>0
            assert session['context_usage']=={'used_tokens':230,'limit_tokens':8192,'remaining_percent':0 if agent=='codex' else 97}, agent
            path='/v1/tasks/'+context_task
            commands=request(path+'/skills').get('commands',[])
            if agent=='agy':
                assert commands[-1]=={'name':'plan','description':'Plan first','hint':'<task>'}
                request(path+'/reply',{'prompt':'/plan check cache'})
                wait(context_task)
                assert request(path+'/skills')['commands']==[]
            elif agent=='claude':
                assert [c['name'] for c in commands]==['review','plugin:check']
            else:
                assert not commands

        request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','agent':'unknown'},status=400)
        # Replace a live Codex at approval, then switch back after a Core restart.
        tid=start_task('approve')
        old=wait(tid,'waiting_for_approval')['session']
        expired=pending(tid)[0]['id']
        route='/v1/tasks/'+tid
        switch=route+'/switch-agent'
        spec={'request_id':'takeover','agent':'claude','provider_id':'native-claude','model':'fixture','prompt':'review handoff fixture'}
        request(switch,spec)
        for _ in range(120):
            state=request(route)
            if state['session']['agent']=='claude' and state['status']=='completed':break
            time.sleep(.03)
        assert state['status']=='completed' and state['session']['agent']=='claude',state
        assert state['session']['id']==old['id'] and state['session']['native_session_id']!=old['native_session_id']
        assert not pending(tid)
        answer(tid,expired,{'kind':'approval','action_id':'accept'},status=409)
        assert request(switch+'?request_id=takeover')['status']=='delivered'
        request(switch+'?request_id=unknown',status=404)
        assert request(switch,spec)['status']=='delivered'
        request(switch,{**spec,'prompt':'different'},status=409)
        history=request(route+'/session/history?limit=1')
        assert history['entries'][0]['text']=='approve' and history['next_after']
        later=request(route+'/session/history?after='+str(history['next_after']))['entries']
        assert any(e['role']=='assistant' and 'Completed fixture' in e['text'] for e in later)
        stop(); start()
        request(switch,{'request_id':'back','agent':'codex','prompt':'continue'})
        back=wait(tid)
        assert back['session']['id']==old['id'] and back['session']['native_session_id']!=old['native_session_id']
        events=request('/v1/tasks/'+tid+'/session/history')['entries']
        assert sum(e['role']=='handoff' for e in events)==2
        assert request(switch+'?request_id=takeover')['status']=='delivered'
        request(switch+'?request_id=unknown',status=404)
        assert request(switch,spec)['status']=='delivered' and request(route)['session']==back['session']
        print('PASS: live agent switch, approval expiry, portable history, native Codex history injection, restart and idempotency')
        for agent in ('claude','pi'):
            tid=start_task('fixture-long-handoff')
            wait(tid)
            route='/v1/tasks/'+tid
            request(route+'/switch-agent',{'request_id':'long','agent':agent,'prompt':'verify long handoff'})
            for _ in range(120):
                state=request(route)
                if state['session']['agent']==agent and state['status']!='running':break
                time.sleep(.03)
            assert state['session']['agent']==agent and state['status']=='completed', (agent,state['status'])
        print('PASS: Claude and Pi recover the original 360 KB tool output from a shortened Codex handoff')
        for agent in request('/v1/agents')['agents']:
            modes=agent['capabilities']['permission_modes']
            check_mode=agent['id'] in CLIENTS or agent['id']=='agy'
            if check_mode:
                expected=['ask_for_approval','full_access']
                if agent['id'] in AUTO or agent['id']=='agy':expected.insert(1,'approve_for_me')
                assert modes==expected,(agent['id'],modes)
            assert agent['defaults']['permission_mode']==('approve_for_me' if 'approve_for_me' in modes else modes[0])
            for mode in ('ask_for_approval','approve_for_me','full_access'):
                payload=dict(topic_id=topic_id,title='permission fixture',prompt='fixture-mode-'+mode if check_mode else 'hello',agent=agent['id'],permission_mode=mode)
                if mode not in modes:
                    request('/v1/tasks',payload,status=400)
                    continue
                task=request('/v1/tasks',payload)
                request('/v1/tasks/'+task['id']+'/run',{})
                assert wait(task['id'])['session']['effective_config']['permission_mode']==mode
                if agent['id'] in CLIENTS:
                    path='/v1/tasks/'+task['id']
                    if agent['id'] in DELEGATED:
                        request(path+'/reply',{'prompt':'approve'})
                        if mode=='ask_for_approval':
                            wait(task['id'],'waiting_for_approval')
                            answer(task['id'],pending(task['id'])[0]['id'],{'kind':'approval','action_id':'option:allow'})
                    else:
                        next_mode='ask_for_approval' if mode=='full_access' else 'full_access'
                        request(path+'/session/config',dict(agent=agent['id'],permission_mode=next_mode),method='PUT')
                        request(path+'/reply',{'prompt':'fixture-mode-'+next_mode})
                    wait(task['id'])
        print('PASS: ACP client arguments, permission modes, MCP instructions and second turns')
        launch='/v1/agents/agy/launch'
        opts=dict(arguments="--test-flag 'two words' $HOME",environment={'TEST_LAUNCH_VALUE':'test private value'},permission_mode='approve_for_me')
        result=request(launch,opts,method='PUT')
        assert result['environment']==['TEST_LAUNCH_VALUE'] and 'test private value' not in str(result)
        for invalid in (dict(arguments="'"),dict(arguments='--dangerously-skip-permissions'),dict(permission_mode='unknown'),dict(environment={'bad key':'x'})):
            request(launch,{**opts,**invalid},method='PUT',status=400)
        opts['environment']['TEST_LAUNCH_VALUE']=None
        assert request(launch,opts,method='PUT')==result
        assert next(a for a in request('/v1/agents')['agents'] if a['id']=='agy')['defaults']['permission_mode']=='approve_for_me'
        assert next(a for a in request('/v1/agents/installations')['agents'] if a['id']=='agy')['launch']==result
        for override in ({},{'permission_mode':'ask_for_approval'}):
            mode=override.get('permission_mode','approve_for_me')
            task=request('/v1/tasks',dict(topic_id=topic_id,title='launch',prompt='fixture-mode-'+mode,agent='agy',**override))
            assert task['permission_mode']==mode
            request('/v1/tasks/'+task['id']+'/run',{})
            assert wait(task['id'])['session']['effective_config']['permission_mode']==mode
        request(launch,dict(arguments='',environment={},permission_mode='ask_for_approval'),method='PUT')
        print('PASS: launch arguments, masked environment, inherited and explicit AGY approvals')
        route='/v1/agents/pi/defaults'
        assert request(route)['selection'] is None
        request(route,{'provider_id':'native-codex'},method='PUT',status=400)
        request(route,{'provider_id':'native-pi','model':'test-model'},method='PUT',status=400)
        assert request(route)['selection'] is None
        selected={'provider_id':'native-pi','model':'fixture-b'}
        request(route,selected,method='PUT')
        inherited=request('/v1/tasks',{'topic_id':topic_id,'title':'Agent default','prompt':'hello','agent':'pi'})
        assert inherited['session']['provider_id']=='native-pi' and inherited['session']['model']==selected['model']
        request(route,method='DELETE')
        assert request(route)['selection'] is None
        assert request('/v1/tasks/'+inherited['id'])['session']['model']==selected['model']
        request('/v1/agents/pi/models?provider_id=native-codex',status=400)
        assert next(p for p in request('/v1/providers')['providers'] if p['id']=='native-codex')['agents']==['codex']
        for provider in ['claude','opencode','agy','pi','dsh']:
            request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','agent':provider,'access':'read-only'},status=422)
            tid=create(provider,'hello')
            first=wait(tid)
            identity=first['session']
            expected_effort=None if provider=='claude' else 'deep'
            card=next(t for t in request('/v1/spaces/personal/snapshot')['tasks'] if t['id']==tid)
            assert card['session']['effective_config']['reasoning_effort']==expected_effort
            media=request('/v1/attachments',{'name':'input.png','data':'dGVzdA=='})
            request('/v1/tasks/'+tid+'/reply',{'prompt':'fixture-media','attachments':[media]})
            assert wait(tid)['session']==identity
            initial_events=[]
            cursor=0
            while True:
                page=request('/v1/events?after='+str(cursor))
                initial_events.extend(page['events'])
                if not page['events']: break
                cursor=page['next_cursor']
            assert sum(e['task_id']==tid and e['kind']=='session.ready' for e in initial_events)==1
            for decision in ['accept','decline','cancel','suggestion:0' if provider=='claude' else 'option:always']:
                approval=create(provider,'approve')
                wait(approval,'waiting_for_approval')
                item=pending(approval)[0]
                action=decision if provider=='claude' else {'accept':'option:allow','decline':'option:deny'}.get(decision,decision)
                assert action in [a['id'] for a in item['interaction']['actions']]
                result={'kind':'approval','action_id':action}
                answer(approval,item['id'],{'kind':'approval','action_id':'option:missing'},status=409)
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
            time.sleep(2.4)  # Still interruptible past the legacy run limit.
            assert request('/v1/tasks/'+holding)['status']=='running'
            request('/v1/tasks/'+holding+'/interrupt',{})
            wait(holding,'interrupted')
            for failure in ['failed','crash']:
                failing=create(provider,failure)
                wait(failing,'failed')
            approval=create(provider,'approve')
            wait(approval,'waiting_for_approval')
            stale=pending(approval)[0]['id']
            original=request('/v1/tasks/'+approval)['session']
            stop(); start()
            assert request('/v1/tasks/'+approval)['status']=='waiting_for_approval'
            answer(approval,stale,{'kind':'approval','action_id':'accept'} if provider=='claude' else {'kind':'approval','action_id':'option:allow'})
            recovered=wait(approval)['session']
            assert recovered['id']==original['id'] and recovered['native_session_id']==original['native_session_id'] and recovered['agent']==provider
            print('PASS:',provider,'session continuity, approvals, cancellation, failures, questions/capabilities, restart')
        # ACP completion must follow prior chunks and precede immediate EOF.
        final=create('opencode','fixture-final-burst')
        wait(final)
        events=request('/v1/events?task_id='+final+'&tail=true')['events']
        assert [e['payload']['summary'] for e in events if e['kind']=='completed']==['x'*128+'done']
        # Both CLI adapters consume the same executor-owned OpenRouter connection.
        connections = '/v1/providers'
        key = 'fixture-router-secret'
        # Offline adapter fixture. API onboarding is tested against a local key endpoint in Rust.
        import sqlite3, uuid
        rid = str(uuid.uuid4())
        (data/'model-keys').mkdir(exist_ok=True)
        with os.fdopen(os.open(data/'model-keys'/rid, os.O_CREAT|os.O_EXCL|os.O_WRONLY, 0o600),'w') as f:
            f.write(key)
        with sqlite3.connect(data/'cala.sqlite') as db:
            db.execute('INSERT INTO model_connections VALUES(?,?,?,?)',(rid,'Router','openrouter','https://openrouter.ai/api/v1'))
        codex_providers=request(connections+'?agent=codex')['providers']
        assert {p['id'] for p in codex_providers}=={'native-codex','chatgpt-pool',rid}
        assert next(p for p in codex_providers if p['id']==rid)['source']=='openrouter'
        assert {p['kind'] for p in codex_providers}=={'subscription','api'}
        request(connections,{'kind':'openrouter','api_key':key},status=422)
        request(connections,{'kind':'api','source':'openrouter','protocol':'messages','api_key':key},status=422)
        request(connections,{'kind':'subscription','agent':'codex','name':'Invalid','api_key':key},status=422)
        assert next(p for p in codex_providers if p['kind']=='subscription' and p['builtin'])['actions']==[]
        request(connections+'/native-codex',method='DELETE',status=409)
        assert key not in json.dumps(request(connections))
        path = data/'model-keys'/rid
        assert path.read_text() == key and (os.name=='nt' or path.stat().st_mode & 0o077 == 0)
        def router_usage():
            report=request(connections+'/usage?source=api')
            assert key not in json.dumps(report)
            return next(row['usage'] for row in report['providers'] if row['id']==rid)
        assert router_usage()['total_tokens']==0 and router_usage()['cost_usd']==0
        project = request('/v1/projects', {'name':'Cala Test 4','default_provider_id':rid})
        topic = request('/v1/topics/start', {'project_id':project['id'],'title':'context sample'})
        tid = topic['task']['id']
        current = wait(tid)['session']
        assert current['effective_config']['provider_id']==rid
        assert current['effective_config']['model']=='openrouter/auto'
        assert router_usage()['total_tokens']==0  # Whole report, including API metering, is cached.
        stop(); start()
        meter=router_usage()
        assert meter['total_tokens']==50000 and meter['cost_usd'] is None, meter
        assert 'cost_complete' not in meter and 'complete' not in meter
        rerouted = request('/v1/tasks', {'topic_id':topic['topic']['id'], 'title':'API reroute',
                                         'prompt':'fixture-reroute', 'provider_id':rid, 'model':'requested'})
        request('/v1/tasks/'+rerouted['id']+'/run',{})
        assert wait(rerouted['id'])['session']['effective_config']['model']=='fallback'
        service_config={'agent':'claude','model':'fixture/router','provider_id':rid,'permission_mode':'ask_for_approval'}
        config_path='/v1/tasks/'+tid+'/session/config'
        result=request(config_path,service_config,method='PUT')
        assert result['effective']['agent']=='codex' and result['selected']==dict(service_config,reasoning_effort=None)
        stop(); start()
        request('/v1/tasks/'+tid+'/reply',{'prompt':'continue'})
        switched=wait(tid)['session']
        assert switched['id']==current['id'] and switched['effective_config']['agent']=='claude'
        assert switched['effective_config']['provider_id']==rid and switched['effective_config']['reasoning_effort'] is None
        with sqlite3.connect(data/'cala.sqlite') as db:
            used = db.execute('SELECT agent,model FROM model_successes WHERE connection_id=?',(rid,))
            assert set(used) == {('codex','openrouter/auto'),('codex','fallback'),('claude','fixture/router')}
        selected=request(config_path,{'agent':'claude','model':'second-model','permission_mode':'ask_for_approval'},method='PUT')['selected']
        assert selected['provider_id']==rid
        assert key not in json.dumps(request('/v1/snapshot'))
        request(connections+'/'+rid,method='DELETE',status=409)
        request(connections,{'kind':'api','source':'custom','api_key':key},status=400)
        spare=request(connections,{'kind':'api','source':'openai','api_key':key,'name':'Spare'})
        assert spare['agents']==['codex','pi','dsh'] and spare['base_url']=='https://api.openai.com/v1'
        messages=request(connections,{'kind':'api','source':'anthropic','api_key':key})
        assert messages['agents']==['claude','pi','dsh'] and messages['base_url']=='https://api.anthropic.com'
        request(connections+'/'+messages['id'],method='DELETE')
        request('/v1/agents/claude/models?provider_id='+spare['id'],status=400)
        native=request('/v1/tasks',{'title':'Native','prompt':'test','topic_id':topic['topic']['id'],'provider_id':'native-codex'})
        assert native['session']['provider_id']=='native-codex'
        request('/v1/tasks/'+native['id']+'/run',{})
        assert wait(native['id'])['session']['effective_config']['provider_id']=='native-codex'
        project_path='/v1/projects/'+project['id']
        assert request(project_path,{'default_provider_id':'native-codex'},method='PATCH')['default_provider_id']=='native-codex'
        inherited=request('/v1/topics/start',{'project_id':project['id'],'title':'Native inherited'})
        assert wait(inherited['task']['id'])['session']['effective_config']['provider_id']=='native-codex'
        request(project_path,{'default_provider_id':'native-claude'},method='PATCH',status=400)
        request('/v1/agents/agy/models?provider_id='+spare['id'],status=400)
        request(connections+'/'+spare['id'],{'name':'Rotated','api_key':'fixture-rotated'},method='PATCH')
        assert (data/'model-keys'/spare['id']).read_text()=='fixture-rotated'
        request(connections+'/'+spare['id'],method='DELETE')
        assert not (data/'model-keys'/spare['id']).exists()
        print('PASS: model connections, executor secrets, Project defaults, Codex/Claude launch and Session handoff')
        # Resume must fail visibly when an ACP peer does not advertise history loading.
        stop()
        marker = Path(tmp) / 'retiring'
        env.update(CALA_TEST_NO_LOAD='1', CALA_TEST_EXTERNAL_HISTORY='1', CALA_SESSION_IDLE_SECS='1', CALA_TEST_RETIRE_MARKER=str(marker))
        start()
        tid=create('opencode','hello')
        original=wait(tid)['session']
        protected=create('codex','fixture-background')
        wait(protected)
        approval=create('codex','approve')
        wait(approval,'waiting_for_approval')
        approval_id=pending(approval)[0]['id']
        idle=create('codex','hello')
        saved=wait(idle)['session']
        def processes(worker):
            return request('/v1/tasks/'+worker+'/session/processes')['processes']
        tree=processes(protected)
        assert len(tree)==2 and tree[1]['parent']==tree[0]['pid'],tree
        for _ in range(6):
            time.sleep(.25)
            assert [r['pid'] for r in processes(protected)]==[r['pid'] for r in tree]
            processes(idle)
        assert not processes(idle) and len(processes(approval))==1
        assert request('/v1/tasks/'+idle+'/session/prediction', {'turn': 'turn-1'}) == {'text': None}
        assert not processes(idle)
        assert processes(approval)[0]['pid']!=tree[0]['pid']
        def restore(worker):
            return request('/v1/tasks/'+worker+'/session/restore',{})
        assert not restore(approval) and not restore(protected) and not restore(tid)
        assert pending(approval)[0]['id']==approval_id
        assert not restore(idle) and not processes(idle)
        assert wait(idle)['session']['active_turn_id'] is None
        with sqlite3.connect(data/'cala.sqlite') as c:
            assert c.execute("SELECT count(*) FROM events WHERE task_id=? AND kind='started'",(idle,)).fetchone()==(1,)
            assert c.execute("SELECT count(*) FROM events WHERE task_id=? AND kind='session.external'",(idle,)).fetchone()==(0,)
        answer(approval,approval_id,{'kind':'approval','action_id':'accept'})
        wait(approval)
        for worker in (tid,protected,idle):
            request('/v1/tasks/'+worker+'/reply',{'prompt':'continue'})
            wait(worker)
        assert wait(idle)['session']['native_session_id']==saved['native_session_id']
        with sqlite3.connect(data/'cala.sqlite') as c:
            texts=c.execute("SELECT payload->>'$.text' FROM events WHERE task_id=? AND kind='session.external' ORDER BY id",(idle,))
            assert [row[0] for row in texts]==['external-1','CLI reply','external-2','CLI reply']
            for worker in (tid,protected,approval,idle):
                count,=c.execute("SELECT count(*) FROM events WHERE task_id=? AND kind='session.ready'", (worker,)).fetchone()
                assert count==(2 if worker==idle else 1), (worker,count)
        with sqlite3.connect(data/'cala.sqlite') as c:
            order = c.execute("SELECT kind FROM events WHERE task_id=? AND kind IN ('started','session.external') ORDER BY id",(idle,)).fetchall()
            assert order==[('started',)]+[('session.external',)]*4+[('started',)],order
        racing = create('codex','fixture-retire')
        native = wait(racing)['session']['native_session_id']
        for _ in range(250):
            if marker.exists(): break
            time.sleep(.02)
        assert marker.exists(), 'fixture did not reach EOF'
        # The reply waits for the old process to flush its history. Release EOF
        # once Core has received the reply, before waiting for its response.
        key = str(uuid.uuid4())
        with ThreadPoolExecutor(1) as pool:
            reply = pool.submit(request, '/v1/tasks/'+racing+'/reply',
                                {'prompt':'accepted during retire'}, key=key)
            for _ in range(100):
                state = request('/v1/operations/'+key, status=(200,404)).get('state')
                if state is not None: break
                time.sleep(.01)
            marker.unlink()
            reply.result()
            assert state == 'pending', state
        assert wait(racing)['session']['native_session_id'] == native
        with sqlite3.connect(data/'cala.sqlite') as c:
            for kind in ('session.ready','turn.started','completed'):
                assert c.execute('SELECT count(*) FROM events WHERE task_id=? AND kind=?',(racing,kind)).fetchone()==(2,),kind
        print('PASS: idle release preserves queued replies, native history, live subprocesses, approvals and non-resumable sessions')
        stop(); start()
        request('/v1/tasks/'+tid+'/reply',{'prompt':'continue'})
        recovered=wait(tid,'failed')['session']
        assert recovered['id']==original['id'] and recovered['native_session_id']==original['native_session_id']
        print('PASS: unsupported ACP resume preserves identity and refuses new history')
        def compact_path(tid): return '/v1/tasks/'+tid+'/session/compact'
        def submit(tid,expected=200):
            return request(compact_path(tid),{},status=expected,key=str(uuid.uuid4()))
        def compact_done(tid):
            for _ in range(200):
                state=request(compact_path(tid))
                if state['operation']['status']!='running': return state['operation']
                time.sleep(.02)
            raise AssertionError('compaction hung')

        for agent in ('claude','agy'):
            tid=create(agent,'context sample')
            assert wait(tid)['session']['context_usage']
            assert request(compact_path(tid))['can_compact']
            time.sleep(1.5)  # The first command after idle can be manual compaction.
            submit(tid)
            assert compact_done(tid)['status']=='succeeded'
            assert wait(tid)['session']['context_usage'] is None
            request('/v1/tasks/'+tid+'/reply',{'prompt':'context sample'})
            assert wait(tid)['session']['context_usage']
        stop()
        del env['CALA_TEST_EXTERNAL_HISTORY']
        del env['CALA_SESSION_IDLE_SECS']
        start()
        # Session commands must never become regular turns, regardless of adapter.
        for agent in ('codex','claude','agy','opencode','pi','dsh'):
            tid=create(agent,'context sample')
            session=wait(tid)['session']
            reply='/v1/tasks/'+tid+'/reply'
            if agent in ('codex','claude','agy'):
                op=request(reply,{'prompt':' /compact '})['operation']
                assert compact_done(tid)==dict(op,status='succeeded'),agent
            else:
                assert request(reply,{'prompt':'/compact'},status=409)['error']=='unsupported',agent
            assert request(reply,{'prompt':'/clear','expected_idle':True})['status']=='cleared'
            cleared=wait(tid)['session']
            assert cleared['id']==session['id'] and not cleared['native_session_id'] and not cleared['context_usage'],agent
            assert not request('/v1/tasks/'+tid+'/skills').get('commands')
            request(reply,{'prompt':'hello','expected_idle':True})
            assert wait(tid)['session']['native_session_id'],agent
            with sqlite3.connect(data/'cala.sqlite') as c:
                starts=[json.loads(row[0]) for row in c.execute("SELECT payload FROM events WHERE task_id=? AND kind='started' ORDER BY id",(tid,))]
                assert [item['prompt'] for item in starts]==['context sample','hello'] and not starts[-1]['resumed'],agent
            print('PASS: session commands for',agent)
        tid=create('opencode','hello')
        wait(tid)
        assert submit(tid,409)['error']=='unsupported'
        tid=create('codex','question')
        wait(tid,'needs_input')
        before=pending(tid)
        assert submit(tid,409)['error']=='waiting_for_user' and pending(tid)==before
        tid=create('codex','hold')
        turn=active(tid)
        assert submit(tid,409)['error']=='running'
        for cmd in ('/clear','/compact'):
            assert request('/v1/tasks/'+tid+'/reply',{'prompt':cmd},status=409)['error']=='Task is still active'
            assert request('/v1/tasks/'+tid+'/steer',{'prompt':cmd,'expected_turn_id':turn},status=409)['error']=='Task is still active'
        request('/v1/tasks/'+tid+'/interrupt',{})
        tid=create('codex','context sample')
        wait(tid)
        path=compact_path(tid)
        assert request(path)['can_compact']
        key=str(uuid.uuid4())
        accepted=request(path,{},key=key)
        assert accepted['status']=='running' and request(path,{},key=key)==accepted
        assert submit(tid,409)['error']=='compacting'
        request('/v1/tasks/'+tid+'/reply',{'prompt':'busy'},status=409)
        op=compact_done(tid)
        assert op['id']==key and op['status']=='succeeded'
        assert request(path,{},key=key)==accepted and request(path)['operation']==op
        assert wait(tid)['session']['context_usage'] is None
        for agent in ('codex','claude','agy'):
            held=create(agent,'hold compact')
            original=wait(held)['session']['native_session_id']
            op=submit(held)
            cancel='/v1/tasks/'+held+'/interrupt?compact_id='
            request(cancel+str(uuid.uuid4()),{},status=409)
            assert request(compact_path(held))['operation']==op
            assert request(cancel+op['id'],{})['status']=='stopping'
            assert compact_done(held)==dict(op,status='cancelled')
            assert wait(held)['session']['native_session_id']==original
            request('/v1/tasks/'+held+'/reply',{'prompt':'hold'})
            active(held)
            request(cancel+op['id'],{},status=409)
            assert request('/v1/tasks/'+held)['status']=='running'
            request('/v1/tasks/'+held+'/interrupt',{})
            wait(held,'interrupted')
        late=create('codex','reject compact stop')
        wait(late)
        op=submit(late)
        request('/v1/tasks/'+late+'/interrupt?compact_id='+op['id'],{},status=(200,409))
        assert compact_done(late)==dict(op,status='succeeded')
        failed=create('codex','fail compact')
        wait(failed)
        submit(failed)
        assert compact_done(failed)['error']=='fixture failure'
        assert wait(failed)['status']=='completed'
        submit(tid)
        process.kill(); process.wait(timeout=5); start()
        state=request(path)
        assert state['operation']['status']=='failed' and state['reason']=='session_offline', state
        print('PASS: native compact, idempotency, busy and approval gates, session state and crash recovery')

    finally:
        if process and process.poll() is None:
            process.terminate()
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:process.kill();process.wait()
        log.close()
