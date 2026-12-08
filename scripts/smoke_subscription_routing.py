#!/usr/bin/env python3
"""Real Core and native CLI fixtures. No subscription credentials or model billing used."""
import json, sqlite3, tempfile, time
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

with tempfile.TemporaryDirectory(prefix='cala-subscription-routing-') as tmp:
    root=Path(tmp); (root/'work').mkdir(); core=Core(root,'host')
    core.env.update(CALA_TEST_ACCOUNT_ISOLATION='1',CALA_TEST_ACCOUNT_HANDOFF='1',CALA_CLAUDE_BIN=str(ROOT/'scripts/fixtures/other_agent.py'),CODEX_HOME=str(root/'default-codex'),CLAUDE_CONFIG_DIR=str(root/'default-claude'),CALA_RUN_TIMEOUT_SECS='10')
    core.start()
    try:
        data=root/'host'; db=data/'cala.sqlite'
        project=core.request('/v1/projects',{'name':'route-test','workdir':str(root/'work')})
        topic=core.request('/v1/topics',{'project_id':project['id'],'title':'Native pairing'})
        all_ids={}
        for source,agent,model,folder,auth in [('chatgpt','codex','fixture-lead','codex-accounts','auth.json'),('claude','claude','fixture-claude','claude-accounts','fixture-auth')]:
            base='/v1/subscriptions/'+source
            ids=[core.request(base+'/accounts',{'name':name})['id'] for name in ['First','Backup']]
            all_ids[source]=ids
            default='default' if source=='chatgpt' else 'claude-default'
            for account in ids:
                core.request(base+'/accounts/'+account+'/login',{})
                for _ in range(100):
                    if (data/folder/account/auth).exists():break
                    time.sleep(.03)
                assert (data/folder/account/auth).exists()
            rows=core.request(base+'/accounts')['accounts']
            assert {a['id'] for a in rows}=={default,*ids},rows
            assert all(a['native']['ready'] and not a['gateway'].get('authorized') for a in rows if a['id'] in ids),rows
            core.request(base+'/accounts/order',{'ids':ids+[default]},method='PUT')
            core.request(base+'/policy',{'auto_switch':True},method='PUT')
            core.request('/v1/agents/'+agent+'/defaults',{'provider_id':source+'-pool','model':model},method='PUT')
            catalog=core.request('/v1/agents/'+agent+'/models?provider_id='+source+'-pool')
            assert any(m['id']==model for m in catalog['models']),catalog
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
            reset=int(time.time())+3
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
        # Cross-harness GPT requires Gateway authorization; native login alone is insufficient.
        core.request('/v1/agents/pi/models?provider_id=chatgpt-pool',expected=400)
        # A named cross-agent connection can be selected before CLI login.
        named=core.request('/v1/subscriptions/chatgpt/accounts',{'name':'Gateway only'})['id']
        choice={'topic_id':topic['id'],'title':'pinned gateway','prompt':'test','agent':'pi','provider_id':'account-'+named}
        assert core.request('/v1/tasks',choice)['session']['provider_id']==choice['provider_id']
        core.request('/v1/tasks',{**choice,'agent':'codex'},expected=400)
        legacy=core.request('/v1/providers',{'kind':'subscription','agent':'claude','name':'Legacy entry'})
        assert legacy['id'].startswith('claude-account-') and legacy['agents']==['claude'],legacy
        core.request('/v1/providers/'+legacy['id']+'/login',{})
        core.stop();core.start()
        assert core.request('/v1/subscriptions/claude/accounts')['accounts'][0]['id']==all_ids['claude'][0]
        print('PASS: source isolation, Gateway authorization boundary and restart persistence')
    finally:core.stop()
