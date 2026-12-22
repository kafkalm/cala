#!/usr/bin/env python3
"""Real Core and native CLI fixtures. No subscription credentials or model billing used."""
import json, sqlite3, tempfile, time, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from smoke_peers import Core, ROOT

def wait(core, task, state='completed'):
    for _ in range(200):
        result=core.request('/v1/tasks/'+task)
        if result['status']==state:return result
        if result['status'] in ('failed','interrupted'):
            with sqlite3.connect(Path(core.env['CALA_DATA_DIR'])/'cala.sqlite') as c:print(c.execute("SELECT kind,payload FROM events WHERE task_id=? ORDER BY id DESC LIMIT 4",(task,)).fetchall())
            raise AssertionError(result)
        time.sleep(.05)
    raise AssertionError(result)

class Models(BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.path=='/v1/models' and self.headers['Authorization']=='Bearer fixture-router-secret'
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps({'data':[{'id':'fixture-lead','reasoning_efforts':['high']}]}).encode())

def exercise_model_routing(core,topic,base,accounts,profiles):
    (profiles/accounts[0]/'fixture-basic').touch()
    core.request(base+'/accounts/order',{'ids':accounts+['default']},method='PUT')
    catalog=core.request('/v1/agents/codex/models?provider_id=chatgpt-pool')
    models={m['id']:m for m in catalog['models']}
    assert set(models)=={'fixture-lead','fixture-worker','basic-only'}
    assert [a['id'] for a in models['fixture-worker']['accounts']]==[accounts[1]]
    assert 'high' in models['fixture-lead']['reasoning_efforts']
    assert models['fixture-lead']['accounts'][0]['reasoning_efforts']==['low']
    def run(effort,expected='completed'):
        task=core.request('/v1/tasks',{'topic_id':topic,'title':'By effort','prompt':'test','agent':'codex',
            'provider_id':'chatgpt-pool','model':'fixture-lead','reasoning_effort':effort})
        core.request('/v1/tasks/'+task['id']+'/run',{})
        session=wait(core,task['id'],expected)['session']
        with sqlite3.connect(profiles.parent/'cala.sqlite') as conn:
            session['account']=conn.execute('SELECT account FROM task_accounts WHERE task_id=?',(task['id'],)).fetchone()[0]
        assert session['reasoning_effort']==effort,session
        return session
    assert run('high')['account']==accounts[1]
    provider=core.request('/v1/providers',{'kind':'api','source':'custom','protocol':'openai-responses',
        'base_url':core.env['CALA_TEST_API_BASE'],'api_key':'fixture-router-secret'})['id']
    (profiles/accounts[1]/'fixture-limited').touch()
    # Even with quota on the first account, high cannot use it or an unapproved API.
    run('high','interrupted')
    policy={'auto_switch':True,'api_fallbacks':[provider]}
    assert core.request(base+'/policy',policy,method='PUT')==policy
    switched=run('high')
    assert switched['provider_id']==provider and switched['model']=='fixture-lead',switched
    (profiles/accounts[0]/'fixture-limited').touch()
    run('low','interrupted')
    core.request(base+'/policy',{'auto_switch':True,'api_fallbacks':[]},method='PUT')
    for account in accounts:(profiles/account/'fixture-limited').unlink()
    print('PASS: merged catalog, effort-aware account filtering, opt-in API fallback, no downgrade')

with tempfile.TemporaryDirectory(prefix='cala-subscription-routing-') as tmp:
    root=Path(tmp); (root/'work').mkdir(); core=Core(root,'host')
    core.env.update(CALA_TEST_ACCOUNT_ISOLATION='1',CALA_TEST_ACCOUNT_HANDOFF='1',CALA_CLAUDE_BIN=str(ROOT/'scripts/fixtures/other_agent.py'),CODEX_HOME=str(root/'default-codex'),CLAUDE_CONFIG_DIR=str(root/'default-claude'),CALA_RUN_TIMEOUT_SECS='10')
    server=ThreadingHTTPServer(('127.0.0.1',0),Models)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    core.env['CALA_TEST_API_BASE']=f'http://127.0.0.1:{server.server_port}/v1'
    core.start()
    try:
        data=root/'host'; db=data/'cala.sqlite'
        project=core.request('/v1/projects',{'name':'route-test','workdir':str(root/'work')})
        topic=core.request('/v1/topics',{'project_id':project['id'],'title':'Native pairing'})
        all_ids={}
        for source,agent,model,folder,auth in [('chatgpt','codex','fixture-lead','codex-accounts','auth.json'),('claude','claude','fixture-claude','claude-accounts','fixture-auth')]:
            base='/v1/subscriptions/'+source
            def authorize():
                login=core.request(base+'/accounts/new/login',{})['login_id']
                for _ in range(50):
                    status=core.request(base+'/accounts/'+login+'/login')
                    if status['native']['ready']:break
                    assert not status['failed'],status
                    time.sleep(.05)
                assert status['native']['ready'],status
                assert all(a['id']!=login for a in core.request(base+'/accounts')['accounts'])
                return login
            cancelled=authorize()
            core.request(base+'/accounts/'+cancelled+'/login',method='DELETE')
            assert not (data/folder/cancelled).exists()
            core.request(base+'/accounts',{'name':'Cancelled','login_id':cancelled},expected=404)
            first=authorize()
            assert core.request(base+'/accounts',{'name':'First','login_id':first})['id']==first
            core.request(base+'/accounts',{'name':'Duplicate','login_id':first},expected=404)
            ids=[first,core.request(base+'/accounts',{'name':'Backup'})['id']]
            print('PASS:',source,'authorize before save, discard and prevent duplicate save')
            all_ids[source]=ids
            default='default' if source=='chatgpt' else 'claude-default'
            for account in ids[1:]:
                core.request(base+'/accounts/'+account+'/login',{})
                for _ in range(100):
                    if (data/folder/account/auth).exists():break
                    time.sleep(.03)
                assert (data/folder/account/auth).exists()
            rows=core.request(base+'/accounts')['accounts']
            assert {a['id'] for a in rows}=={default,*ids},rows
            assert all(a['native']['ready'] and 'gateway' not in a for a in rows if a['id'] in ids),rows
            core.request(base+'/accounts/order',{'ids':ids+[default]},method='PUT')
            core.request(base+'/policy',{'auto_switch':True},method='PUT')
            core.request('/v1/agents/'+agent+'/defaults',{'provider_id':source+'-pool','model':model},method='PUT')
            catalog=core.request('/v1/agents/'+agent+'/models?provider_id='+source+'-pool')
            assert any(m['id']==model for m in catalog['models']),catalog
            if agent=='codex':exercise_model_routing(core,topic['id'],base,ids,data/folder)
            (data/folder/ids[0]/'fixture-limited').write_text('yes')
            task=core.request('/v1/tasks',{'topic_id':topic['id'],'title':source,'prompt':'continue work','agent':agent})
            assert task['session']['provider_id']==source+'-pool' and task['session']['auto_switch'],task
            core.request('/v1/tasks/'+task['id']+'/run',{})
            done=wait(core,task['id']);assert done['session']['provider_id']==source+'-pool',done
            with sqlite3.connect(db) as c:
                assert c.execute('SELECT account FROM task_accounts WHERE task_id=?',(task['id'],)).fetchone()[0]==ids[1]
                events=[json.loads(r[0]) for r in c.execute("SELECT payload FROM events WHERE task_id=? AND kind='session.agent_switched'",(task['id'],))]
                assert len(events)==1 and events[0]['to_account']==ids[1],events
            # Disabling the policy means interruption, never an implicit backup.
            core.request(base+'/policy',{'auto_switch':False},method='PUT')
            fixed=core.request('/v1/tasks',{'topic_id':topic['id'],'title':'No fallback','prompt':'test','agent':agent})
            core.request('/v1/tasks/'+fixed['id']+'/run',{})
            wait(core,fixed['id'],'interrupted')
            with sqlite3.connect(db) as c:assert c.execute('SELECT account FROM task_accounts WHERE task_id=?',(fixed['id'],)).fetchone()[0]==ids[0]
            # Per-task policy works on a pooled source without selecting a CLI login provider.
            core.request('/v1/tasks/'+fixed['id']+'/account',{'account':None,'auto_switch':True})
            assert core.request('/v1/tasks/'+fixed['id'])['session']['auto_switch']
            core.request(base+'/policy',{'auto_switch':True},method='PUT')
            pinned=core.request('/v1/tasks',{'topic_id':topic['id'],'title':'Pin','prompt':'test','agent':agent,'provider_id':('account-' if source=='chatgpt' else 'claude-account-')+ids[1],'model':model})
            assert not pinned['session']['auto_switch']
            # All accounts are exhausted: persist a retry, restart Host, resume with the same source.
            reset=int(time.time())+6
            for account in ids:
                (data/folder/account/'fixture-limited').write_text('yes')
                (data/folder/account/'fixture-reset').write_text(str(reset))
            paused=core.request('/v1/tasks',{'topic_id':topic['id'],'title':'Wait and recover','prompt':'test','agent':agent})
            core.request('/v1/tasks/'+paused['id']+'/run',{})
            wait(core,paused['id'],'interrupted')
            core.stop();core.start()
            for _ in range(200):
                recovered=core.request('/v1/tasks/'+paused['id'])
                if recovered['status']=='completed':break
                assert recovered['status']!='failed',recovered
                time.sleep(.05)
            assert recovered['status']=='completed' and recovered['session']['provider_id']==source+'-pool',recovered
            print('PASS:',source,'native routing, login isolation, model catalog, handoff, policy off, pinning, per-task policy and durable quota recovery')
        # Cross-source reordering cannot mix credentials.
        core.request('/v1/subscriptions/claude/accounts/order',{'ids':all_ids['chatgpt']+['claude-default']},method='PUT',expected=400)
        core.request('/v1/providers/native-codex/subscription',expected=404)
        core.request('/v1/providers/native-codex/subscription',{},expected=404)
        assert {p['id'] for p in core.request('/v1/provider-presets')}=={'openrouter','openai','anthropic','deepseek','custom'}
        for provider in ['chatgpt-pool','native-codex','account-'+all_ids['chatgpt'][0]]:
            core.request('/v1/agents/pi/models?provider_id='+provider,expected=400)
            core.request('/v1/tasks',{'topic_id':topic['id'],'title':'Invalid pairing','prompt':'test','agent':'pi','provider_id':provider},expected=400)
        legacy=core.request('/v1/providers',{'kind':'subscription','agent':'claude','name':'Legacy entry'})
        assert legacy['id'].startswith('claude-account-') and legacy['agents']==['claude'],legacy
        core.request('/v1/providers/'+legacy['id']+'/login',{})
        core.stop();core.start()
        assert core.request('/v1/subscriptions/claude/accounts')['accounts'][0]['id']==all_ids['claude'][0]
        print('PASS: source isolation, native-only subscriptions and restart persistence')
    finally:core.stop();server.shutdown();server.server_close()
