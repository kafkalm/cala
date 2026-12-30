#!/usr/bin/env python3
"""CLI contract and injection under all supported process protocols. No provider calls."""
import json
import os
import sqlite3
from pathlib import Path
import subprocess
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/debug'
AGENTS = ('codex','claude','opencode','agy','pi','dsh')


def run(*args, stdin='', fail=False, environ=None, cwd=None):
    p = subprocess.run([BIN/'cala', *args], env=environ or env, cwd=cwd or work,
                       input=stdin, capture_output=True, text=True, timeout=25)
    assert (p.returncode != 0) == fail, (args, p.returncode, p.stdout, p.stderr)
    assert 'panicked' not in p.stderr
    return p.stderr if fail else p.stdout


def cli(*args, **kwargs):
    return json.loads(run('--json', *args, **kwargs))


def failed_wait(*args):
    p=subprocess.run([BIN/'cala','--json',*args,'--timeout','6'],env=env,cwd=work,
                     text=True,capture_output=True,timeout=10)
    assert p.returncode==1 and 'error' in json.loads(p.stderr), (args,p.stdout,p.stderr)
    return json.loads(p.stdout)


def start():
    core = subprocess.Popen([BIN/'cala-core'], env=env, cwd=work, stderr=subprocess.PIPE, text=True)
    line = core.stderr.readline()
    assert 'Cala host listening on' in line, line
    env['CALA_URL'] = 'http://' + line.split()[4]
    return core


def wait(task):
    for _ in range(160):
        result = cli('task','get',task)
        if result['status'] == 'completed':
            return result
        assert result['status'] in ('running','queued'), (result,cli('task','read',task))
        time.sleep(.05)
    raise AssertionError('task did not complete')


def trace():
    return [json.loads(line) for line in Path(env['CALA_CLI_TEST_TRACE']).read_text().splitlines()]


with tempfile.TemporaryDirectory(prefix='cala-cli-') as tmp:
    work = Path(tmp)
    env = {k:v for k,v in os.environ.items() if not k.startswith('CALA_')}
    env.update(CALA_DATA_DIR=str(work/'data'),CALA_LISTEN='127.0.0.1:0',
               CALA_TOKEN=str(uuid.uuid4()),CALA_CLI_TEST_BINARY=str(BIN/'cala'),
               CALA_CLI_TEST_TRACE=str(work/'trace'),CALA_TEST_BOT_THREAD=str(work/'thread'),OPENCODE_AUTH_CONTENT='{}')
    # A stale binary on the system PATH must never win over the Core's sibling.
    shadow = work/'cala'
    shadow.write_text('#!/bin/sh\nexit 99\n')
    shadow.chmod(0o755)
    env['PATH']=tmp+os.pathsep+env['PATH']
    for agent in AGENTS:
        link=work/agent
        link.symlink_to(ROOT/'scripts/fixtures'/('codex.py' if agent=='codex' else 'other_agent.py'))
        env['CALA_'+agent.upper()+'_BIN']=str(link)

    assert 'dispatch' in run('task','--help')
    bot_help=run('bot','--help')
    assert all(verb not in bot_help for verb in ('delegate','deliver ','forward','progress'))
    assert 'task dispatch' in run('help','api')
    bot_env=dict(env,CALA_ROLE='bot')
    bot_routes=run('help','api',environ=bot_env)
    assert 'bot deliver' in bot_routes and 'agent install' in bot_routes
    assert not any(cmd in bot_routes for cmd in ('peer ssh','cloud connect','task dispatch'))
    assert 'peer' not in run('--help',environ=bot_env)
    task_routes=run('help','api',environ=dict(env,CALA_ROLE='task'))
    assert 'task config' in task_routes and 'bot ask' in task_routes and 'task dispatch' not in task_routes
    for routes in (bot_routes,task_routes):
        assert 'provider list' in routes and 'provider add' in routes
        assert 'schedule create' in routes and 'schedule runs' in routes
    assert 'agent models' in run('help','api')
    assert cli('context') == {}
    assert cli('skill')['content'] == (ROOT/'skills/cala/SKILL.md').read_text()
    assert 'error' in cli('task','read','--limit','0',fail=True)
    assert 'task ID' in cli('task','read',fail=True)['error']
    assert 'Commander' in cli('task','dispatch','text',fail=True)['error']
    assert 'error' in cli('race','start','--agent','codex','text',fail=True)
    assert 'error' in cli('memory','list','--space','one','--project','two',fail=True)
    assert 'error' in cli('--host',str(uuid.uuid4()),'task','read',fail=True,
                          environ=dict(env,CALA_TASK_ID='not-a-remote-id'))
    print('PASS: offline help, skill and invalid arguments')

    core=start()
    try:
        project=cli('project','create','Cala Test','--space','personal')['id']
        assert any(p['id']==project for p in cli('project','list','--space','personal'))
        draft=cli('topic','create',project,'Login','--prompt','-',stdin='line 1\nline 2')
        assert draft['prompt']=='line 1\nline 2' and not draft.get('entry_task_id')
        assert draft['id'] in run('topic','list',project)
        task=cli('task','create',draft['id'],'Code review','--prompt','check code')
        assert task['status']=='queued' and task['id'] in run('task','list',draft['id'])
        for path,flags in (('/v1/snapshot',()),('/v1/spaces/personal/snapshot',('--space','personal'))):
            expected = cli('api','GET',path)['projects']
            assert cli('api','GET',path+'?projects_only=true') == {'projects':expected}
            assert cli('project','list',*flags) == expected
        assert cli('api','GET','/v1/tasks/'+task['id'])==cli('task','get',task['id'])
        assert cli('agent','models','codex')==cli('models','codex')
        sid=task['session']['id']
        topic=draft['id']
        assert cli('task','search','check code')['items'][0]['task_id']==task['id']
        assert '--parent' in cli('task','create','--child',topic,'Child',fail=True)['error']
        child=cli('task','create',topic,'Child','--parent',sid)
        assert child['parent_task_id']==task['id']
        assert cli('task','delete',child['session']['id'])['deleted']
        assert cli('task','get',child['id'],fail=True)['status']==404
        assert not cli('task','search','Child','--topic',topic)['items']
        deleted,=cli('task','list',topic,'--deleted')
        assert deleted['session_id']==child['session']['id'] and deleted['purge_at']-deleted['deleted_at']==30*86400
        assert cli('task','restore',deleted['session_id'])['task_id']==child['id']
        assert cli('task','list',topic,'--deleted')==[]
        assert cli('task','get',child['id'])['parent_task_id']==task['id']
        nested=cli('task','create',topic,'Nested','--parent',child['id'])
        assert cli('task','delete',sid,fail=True)['status']==409
        preview=cli('task','delete',sid,'--dry-run')
        assert [s['id'] for s in preview['sessions']]==[task['id'],child['id'],nested['id']]
        assert cli('task','list',topic,'--deleted')==[]
        peer=cli('task','create',topic,'Continuation')
        cascade=cli('task','delete',sid,'--cascade','--expected',preview['revision'])
        assert cascade['deleted'] and cascade['sessions']==preview['sessions']
        assert [t['id'] for t in cli('task','list',topic)]==[peer['id']]
        assert cli('task','restore',nested['id'],fail=True)['status']==409
        for t in (task,child,nested):
            assert cli('task','restore',t['session']['id'])['task_id']==t['id']
        assert cli('task','delete',peer['id'])['deleted']
        assert cli('task','delete',nested['id'])['deleted']
        print('PASS: preview, explicit cascade, sibling and parent-first restore')
        assert cli('task','delete',child['id'])['deleted']
        assert cli('task','config',sid,'--model','nonexistent-model',fail=True)['status']==400
        assert cli('task','config',sid,'--provider','native-codex')['selected']['provider_id']=='native-codex'
        assert cli('task','mark-read',sid)['read']
        assert cli('task','processes',sid)['processes']==[]
        assert cli('task','context',sid) is None
        cli('task','account',sid,'--auto-switch','false')
        assert not cli('task','get',sid)['session']['auto_switch']
        assert cli('topic','rename',topic,'New title')['title']=='New title'
        assert cli('topic','add-source',topic,'https://example.com/manual','Manual')['ok']
        link=cli('topic','sources',topic)['items'][0]['manual_id']
        assert cli('topic','remove-source',topic,link)['ok']
        cli('topic','archive',topic)
        assert 'archived' in cli('task','run',sid,fail=True)['error']
        cli('topic','restore',topic)
        saved=cli('agent','set-defaults','codex','native-codex','--model','fixture-lead','--effort','high')
        assert saved==cli('agent','defaults','codex')
        assert cli('agent','reset-defaults','codex')['selection'] is None
        assert cli('bot','progress','Title','Step',fail=True)['status']==403
        selection=cli('task','config',sid,'--effort','high')['selected']
        assert selection['model']=='fixture-lead' and selection['reasoning_effort']=='high'
        assert 'effort high' in run('session','config',sid)
        assert cli('task','config',sid,'--service-tier','unknown',fail=True)['status']==400
        fast=cli('task','config',sid,'--service-tier','priority')['selected']
        assert fast['service_tier']=='priority' and fast['reasoning_effort']=='high'
        assert not cli('task','config',sid,'--service-tier','auto')['selected'].get('service_tier')
        cli('task','config',sid,'--service-tier','priority')
        changed=cli('task','config',sid,'--model','fixture-worker')['selected']
        assert not changed.get('service_tier') and not changed.get('reasoning_effort')
        assert cli('task','config',sid,'--effort','auto')['selected']['reasoning_effort'] is None
        assert cli('task','config',sid,'--model','auto')['selected']['model'] is None
        assert cli('peer','list')==cli('peers')
        missing=cli('task','get','absent',fail=True)
        assert missing['status']==404 and missing['body']['error']
        op=str(uuid.uuid4())
        first=cli('task','create',draft['id'],'First','--key',op)
        assert first==cli('--key',op,'task','create',draft['id'],'First')
        rejected=cli('--key',op,'task','create',draft['id'],'Different',fail=True)
        assert rejected['status']==409 and rejected['operation_id']==op
        assert cli('operation','get',op)['state']=='finished'
        op=str(uuid.uuid4())
        memory=('--key',op,'memory','set','receipt','same')
        written=cli(*memory)
        assert cli(*memory)==written==cli('operation','get',op)['result']
        assert cli(*memory[:-1],'changed',fail=True)['status']==409
        groups=cli('bot','capabilities')['groups']
        group_help=run('bot','capabilities','--help')
        assert 'tasks' in groups and all(group in group_help for group in groups)
        assert 'total' in cli('bot','attention')
        assert cli('bot','activity','--limit','3').get('items') is not None
        original=cli('memory','set','theme','deep blue','--project',project)
        rev=str(original['revision'])
        assert 'deep blue' in run('memory','list','--project',project,'--query','theme')
        assert 'error' in cli('memory','set','theme','green','--project',project,fail=True)
        new=cli('memory','set','theme','green','--project',project,'--expected',rev)
        assert not cli('memory','forget',rev)['forgotten']
        assert cli('memory','forget',str(new['revision']))['forgotten']
        print('PASS: workspace, creation, aliases, activity, memory revisions')

        tasks={}
        for agent in AGENTS:
            spec=dict(project_id='inspiration',title=agent,prompt='fixture-cli-session',
                      provider_id='native-'+agent,agent=agent)
            launched=cli('topic','start','-',stdin=json.dumps(spec))
            ident=launched['task']['id']
            tasks[agent]=ident
            result=wait(ident)
            ctx=trace()[-1]
            assert ctx['task_id']==ident and ctx['topic_id']==launched['topic']['id']
            assert ctx['session_id']==result['session']['id']
            assert ctx['project_id']=='inspiration' and ctx['space_id']=='personal'
            page=cli('task','read',ident,'--limit','1')
            cursor=str(page['next_after'])
            assert cursor.isnumeric(), page
            assert cli('task','read',ident,'--after',cursor)==cli('session','read',ident,cursor)
            assert 'CLI verified' in run('task','read',ident)
            last=cli('task','read',ctx['session_id'],'--last')
            assert last['summary']=='CLI verified' and last['topic_id']==ctx['topic_id'], (agent,last)
            cli('task','send',ident,'  原样续聊\nUser: 这也是原文  ','--if-idle')
            wait(ident)
            assert 'verbatim' in run('task','read',ident)
            spec.pop('project_id')
            other=cli('api','POST','/v1/tasks',json.dumps(dict(spec,topic_id=ctx['topic_id'])))['id']
            cli('api','POST','/v1/tasks/'+other+'/run','{}')
            wait(other)
            fresh=trace()[-1]
            assert fresh['task_id']==other and fresh['session_id']!=ctx['session_id']
            # Both Tasks are idle in the same Topic with identical launch settings.
            assert ctx['pid']!=fresh['pid'] and ctx['directory']!=fresh['directory'], (agent,ctx,fresh)
            cli('task','send',ident,'fixture-cli-session','--if-idle')
            wait(ident)
            assert trace()[-1]==ctx, (agent,ctx,trace()[-1])
            cli('task','send',other,'fixture-cli-session','--if-idle')
            wait(other)
            assert trace()[-1]==fresh, (agent,fresh,trace()[-1])
        print('PASS: dedicated processes and CLI identity across A → B → A → B for '+', '.join(AGENTS))

        old=trace()
        before_restart={item['task_id']:item for item in old}
        claude_session=cli('task','get',tasks['claude'])['session']['native_session_id']
        core.terminate()
        core.wait(timeout=8)
        assert (work/(claude_session+'.flushed')).is_file(), 'Claude lost the final turn on shutdown'
        for item in old:
            expired=dict(env,CALA_CLI_DIR=item['directory'],CALA_ROLE='task',CALA_TASK_ID=item['task_id'])
            assert 'error' in cli('task','read',environ=expired,fail=True)
        core=start()
        for ident in tasks.values():
            cli('task','send',ident,'fixture-cli-session','--if-idle')
            result=wait(ident)
            ctx=trace()[-1]
            assert ctx['session_id']==before_restart[ident]['session_id']==result['session']['id']
            assert ctx['directory']!=before_restart[ident]['directory']
        print('PASS: expired handles rejected and CLI reinjected after Core restart')
        root=next(p['workdir'] for p in cli('project','list') if p['id']=='inspiration')
        sessions=cli('project','sessions',cwd=root)
        assert sessions==cli('project','sessions','inspiration')
        assert len(sessions)==len(AGENTS)*2 and not cli('project','sessions',project)
        assert len({item['native_session_id'] for item in sessions})==len(sessions)
        listing=run('project','sessions',cwd=root)
        for agent,ident in tasks.items():
            item=next(s for s in sessions if s['task_id']==ident)
            assert item['agent']==item['title']==agent
            assert item['native_session_id'] in listing and item['cwd'] in listing
            assert Path(item['cwd']).is_dir()
        print('PASS: project lookup by folder or ID lists each native session once')

        source=cli('provider','add','custom','Test Gateway','--protocol','openai-responses',
                   '--base-url','https://gateway.example/v1',stdin=str(uuid.uuid4()))
        checked=cli('topic','start','inspiration','Cross-session','--prompt','fixture-collaboration','--wait','--timeout','22')
        assert checked.get('summary')=='collaboration verified', (checked,(work/'thread.error').read_text() if (work/'thread.error').exists() else '')
        chat=cli('api','GET','/v1/workspace/activity?tab=chat')
        job=next(j for j in chat['jobs'] if j.get('task')==checked['task_id'])
        assert job['topic']==checked['topic_id'] and job['space']=='personal'
        assert job['anchor']==job['id'] and not any(e['id']==job['anchor'] for e in chat['items'])
        providers={p['name']:p for p in cli('provider','list')['providers']}
        assert providers['Test Gateway']==source
        for name in ['Agent Messages','Bot Messages']:
            added=providers[name]
            assert added['id']!=source['id'] and added['protocol']=='messages' and 'claude' in added['agents']
            assert added['base_url']=='https://gateway.example' and 'api_key' not in added
        print('PASS: session and Bot gateway reuse, assignment source, cross-task reads, search, waits and Topic race')

        topic=next(t for t in cli('api','GET','/v1/snapshot')['topics'] if t['id']==checked['topic_id'])
        race=topic['races'][0]['id']
        assert cli('race','choose',race,'original')['decision']=='original'
        inactive=cli('race','get',race)['entries'][0]['id']
        assert cli('task','delete',inactive,fail=True)['status']==409
        assert not cli('task','config',inactive)['can_update']
        assert cli('task','config',inactive,'--effort','auto',fail=True)['status']==409
        target=checked['task_id']
        timeout=cli('task','send',target,'--wait','--timeout','1','hold',fail=True)
        active=cli('task','read',target,'--last')
        assert active['status']=='running' and 'summary' not in active
        assert f"task wait {target} --start {active['start']}" in timeout['error'],timeout
        changed=cli('task','config',target,'--model','fixture-lead','--effort','low')
        assert changed['pending'] and changed['selected']['reasoning_effort']=='low'
        assert cli('task','read',target,'--last')['start']==active['start']
        steered=cli('task','send',target,'More context','--wait','--timeout','5')
        assert steered['start']==active['start'] and steered['summary']=='Steered: More context'
        cli('task','send',target,'hold')
        for _ in range(100):
            if cli('task','get',target)['session']['active_turn_id']:
                break
            time.sleep(.05)
        assert cli('task','get',target)['session']['reasoning_effort']=='low'
        cli('task','interrupt',target)
        assert failed_wait('task','wait',target)['status']=='interrupted'
        assert cli('task','wait',target,'--start',str(checked['start']))==checked
        print('PASS: user race decision, wait timeout, steering and interruption without stale results')

        failed=failed_wait('topic','start','inspiration','Review title','--prompt','failed','--wait')
        assert failed['status']=='failed'
        sid=failed['session_id']
        assert cli('task','handled',sid)['dismissed']
        assert not cli('task','handled',sid,'--undo')['dismissed']
        cli('task','send',sid,'question','--wait','--timeout','6')
        q=cli('task','requests',sid)['requests'][0]
        answer={'response':{'kind':'question','answers':[{'question_id':'q0','text':'fixture'}]}}
        cli('task','respond',sid,q['id'],json.dumps(answer))
        assert cli('task','wait',sid,'--timeout','6')['summary']=='Answered question'
        assert cli('task','compact',sid,'--wait','--timeout','6')['status']=='succeeded'
        cli('task','send',sid,'fail compact','--wait','--timeout','6')
        assert failed_wait('task','send',sid,'/compact','--wait')['status']=='failed'
        cli('task','send',sid,'hold compact','--wait','--timeout','6')
        with subprocess.Popen([BIN/'cala','--json','task','compact',sid,'--wait','--timeout','6'],
                              env=env,cwd=work,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as compact:
            for _ in range(100):
                if cli('task','compact-status',sid)['operation']['status']=='running':
                    break
                time.sleep(.03)
            assert cli('task','interrupt',sid)['status']=='stopping'
            out,err=compact.communicate(timeout=8)
            assert compact.returncode==1 and json.loads(out)['status']=='cancelled',(out,err)
        assert len(cli('task','search','Review title')['items'])==1
        print('PASS: failed exits, handled reminders, Session ID replies, compaction and search')

        topic=failed['topic_id']
        team=json.dumps(dict(agent='codex',model='fixture-lead',provider_id='native-codex',
                             reasoning_effort='high',worker=dict(agent='claude')))
        args=('race','start','--topic',topic,'--agent',team,'--agent',team,'--request','teams','--wait','--timeout','8','Compare')
        teams=cli(*args)
        assert teams==cli(*args)
        root=cli('task','get',teams['entries'][0]['id'])
        assert root['worker_config']['agent']=='claude' and root['session']['reasoning_effort']=='high'
        cli('race','choose',teams['race_id'],'original')
        race=cli('race','start','--topic',topic,'--agent','codex','--agent','codex','--wait','--timeout','8','question')
        assert [e['status'] for e in race['entries']]==['needs_input','needs_input']
        print('PASS: team entries, request replay and waiting for user input')
        checkout=Path(cli('task','files',sid)['root']['path'])
        (checkout/'file name.txt').write_text('CLI content')
        assert cli('task','file',sid,'file name.txt')=={'text':'CLI content'}
        assert run('task','file',sid,'file name.txt')=='CLI content'
        hits=cli('task','files',sid,'--content','CLI content')
        while not hits['entries'] and hits.get('cursor'):
            hits=cli('task','files',sid,'--cursor',hits['cursor'])
        assert hits['entries'][0]['path']=='file name.txt'
        assert any(e['path']=='file name.txt' for e in cli('topic','changes',topic)['entries'])
        assert cli('task','account',sid,'default')['selected']['provider_id']=='native-codex'
        schedule=cli('bot','schedule',json.dumps(dict(name='test',time='06:30',zone='UTC',prompt='hello',agent='codex')))
        assert cli('bot','run-schedule',schedule['id'])['flow']
        assert cli('bot','delete-schedule',schedule['id'])['removed']
        scheduled=cli('topic','start','inspiration','Schedule','--prompt','fixture-session-schedule','--wait','--timeout','20')
        assert scheduled['summary']=='session schedule verified'
        st,topic_id=scheduled['task_id'],scheduled['topic_id']
        bound=cli('schedule','list','--topic',topic_id)['items'][0]
        assert bound['task']==st and not bound['enabled']
        key=bound['id']
        r=cli('schedule','run',key,'--wait','--timeout','15')
        assert r['state']=='idle' and r['task']==st and r['start']
        assert cli('task','get',st)['status']=='completed'
        second=cli('schedule','create','Daily','--session',st,'--prompt','hello','--time','09:30')['id']
        assert len(cli('schedule','list','--topic',topic_id)['items'])==2
        assert next(t for t in cli('snapshot')['tasks'] if t['id']==st)['schedule_count']==2
        def make_due():
            with sqlite3.connect(work/'data'/'cala.sqlite') as conn:
                assert conn.execute('UPDATE schedules SET next_at=1 WHERE id=?',(second,)).rowcount==1
        for archive_first in [True,False]:
            cli('topic','archive',topic_id)
            make_due()
            assert cli('schedule','get',second)['archived']
            run('schedule','run',key,fail=True)
            cli('task','delete',st)
            assert not cli('schedule','list','--topic',topic_id)['items']
            if archive_first:
                cli('topic','restore',topic_id)
                run('schedule','run',key,fail=True)
                cli('task','restore',st)
            else:
                cli('task','restore',st)
                assert cli('schedule','get',key)['archived']
                cli('topic','restore',topic_id)
            assert not cli('schedule','get',key)['enabled']
            live=cli('schedule','get',second)
            assert live['enabled'] and not live['archived'] and live['next']>time.time()*1000
        assert not cli('schedule','runs',second)['items']
        make_due()
        for _ in range(80):
            runs=cli('schedule','runs',second)['items']
            if runs and runs[0]['state']=='idle': break
            time.sleep(.15)
        assert len(runs)==1 and runs[0]['state']=='idle' and runs[0]['task']==st
        assert cli('schedule','get',second)['next']>time.time()*1000
        assert cli('schedule','update',key,'--independent')['task'] is None
        assert cli('schedule','runs',key)['items'][0]['start']==r['start']
        for i in (key,second): cli('schedule','delete',i)
        print('PASS: session schedules, turn results, topic archive, trash, both restore orders')
        create=('schedule','create','CLI brief','--time','10:00','--prompt','-','--paused')
        brief=cli(*create,stdin='Daily\nnotes')
        assert brief['zone'] and brief['days']==list(range(1,8)) and brief['prompt']=='Daily\nnotes'
        assert brief in cli('bot','schedules')['items']
        key=brief['id']
        changed=cli('schedule','update',key,'--project','inspiration','--days','7,2,2','--zone','UTC')
        assert changed['days']==[2,7] and changed['project']=='inspiration'
        assert cli('schedule','update',key,'--global')['project'] is None
        assert 'paused' in run('schedule','get',key)
        run('schedule','update',key,fail=True)
        run('schedule','update',key,'--days','0,5',fail=True)
        fixed=cli('schedule','update',key,'--every','7')
        assert fixed['rule']=={'every':7} and 'every 7 min' in run('schedule','get',key)
        assert cli('schedule','resume',key)['enabled']
        assert cli('schedule','update',key,'--name','Renamed')['rule']=={'every':7}
        run('schedule','update',key,'--days','weekdays',fail=True)
        run('schedule','update',key,'--at','2000-01-01T09:00',fail=True)
        run('schedule','update',key,'--cron','invalid',fail=True)
        assert cli('schedule','update',key,'--cron','0 9,18 * * MON-FRI')['rule']=={'cron':'0 9,18 * * MON-FRI'}
        daily=cli('schedule','update',key,'--time','16:30')
        assert daily['rule'] is None and daily['days']==list(range(1,8))
        assert cli('schedule','delete',key)['removed']
        print('PASS: file contents, Topic changes, account pinning and scheduled jobs')
        for mode in ('new_session','continue_session'):
            plan=cli('schedule','create','Core check','--project','inspiration','--execution',mode,
                     '--every','10','--paused','--prompt','hello','--agent','codex')
            key=plan['id']
            assert plan['owner']=='project' and not plan['target_task'] and not plan['target_topic']
            first_run=cli('schedule','run',key,'--wait','--timeout','15')
            saved=cli('bot','schedule',json.dumps(dict(id=key,name='Renamed',task=None)))
            assert saved['execution']==mode and saved['owner']=='project' and not saved['enabled']
            cli('schedule','resume',key)
            planned=int(time.time()*1000)-601_000
            with sqlite3.connect(work/'data'/'cala.sqlite') as conn:
                conn.execute('UPDATE schedules SET next_at=? WHERE id=?',(planned,key))
            for _ in range(80):
                second_run=cli('schedule','runs',key,'--limit','1')['items'][0]
                if second_run['trigger']=='automatic' and second_run['state']=='idle': break
                time.sleep(.15)
            assert second_run['planned_at']==planned and second_run['merged']==2
            assert first_run['topic']==second_run['topic'] and first_run['id']!=second_run['id']
            assert (first_run['task']==second_run['task'])==(mode=='continue_session')
            assert first_run['state']==second_run['state']=='idle'
            assert key in [s['id'] for s in cli('schedule','list','--project','inspiration')['items']]
            assert len(cli('schedule','runs',key,'--state','idle')['items'])==2
            assert cli('schedule','delete',key)['removed']
            history=cli('schedule','history','--project','inspiration','--limit','2')['items']
            assert [r['name'] for r in history]==['Renamed','Core check']
            detail=cli('schedule','result',first_run['id'])
            assert detail['summary'] and detail['prompt']=='hello' and detail['trigger']=='manual'
        print('PASS: project schedules bind once, survive old editors and retain runs after deletion')
        first=cli('topic','start','inspiration','Keep Topic','--prompt','hello','--wait','--timeout','8')
        keep=first['topic_id']
        other=cli('task','create',keep,'Other')
        assert cli('task','delete',first['session_id'])['deleted']
        assert [t['id'] for t in cli('task','list',keep)]==[other['id']]
        assert cli('task','delete',other['id'])['deleted']
        assert cli('task','list',keep)==[]
        again=cli('topic','run',keep,'--wait','--timeout','8')
        assert again['topic_id']==keep and again['task_id']!=first['task_id']
        assert cli('task','restore',first['task_id'])['restored']
        assert cli('task','get',first['session_id'])['status']=='completed'
        assert [t['id'] for t in cli('task','list',keep,'--deleted')]==[other['id']]
        assert cli('task','retention')['trash_days']==30
        assert cli('task','retention','--days','7')['trash_days']==7
        row=cli('task','list',keep,'--deleted')[0]
        assert row['purge_at']-row['deleted_at']==7*86400
        run('task','retention','--days','0',fail=True)
        run('task','purge',other['id'],fail=True)
        run('task','purge',first['task_id'],'--yes',fail=True)
        assert cli('task','purge',other['session']['id'],'--yes')['queued']==1
        run('task','restore',other['id'],fail=True)
        assert cli('task','delete',first['task_id'])['deleted']
        assert cli('task','purge','--all','--yes')['queued']>=1
        assert cli('task','list',keep,'--deleted')==[]
        assert cli('task','get',again['task_id'])['status']=='completed'
        print('PASS: configurable retention, permanent removal and empty trash')
        print('PASS: deleting the entry and last session preserves a runnable Topic')
        task=cli('topic','start','inspiration','User input','--prompt','fixture-provider-key')['task']['id']
        for _ in range(100):
            requests=cli('task','requests',task)['requests']
            if requests: break
            time.sleep(.05)
        req=requests[0]
        assert 'session.example' in str(req) and req['interaction']['questions'][0]['secret']
        secret=str(uuid.uuid4())
        reply=dict(kind='question',answers=[dict(question_id='q0',text=secret)])
        result=cli('task','respond',task,req['id'],'-',stdin=json.dumps(dict(response=reply)))
        provider=result['provider_id']
        assert cli('task','wait',task,'--timeout','8')['summary']=='session provider '+provider
        assert (work/'data'/'model-keys'/provider).read_text()==secret
        assert not any(secret.encode() in f.read_bytes() for f in (work/'data').glob('cala.sqlite*'))
        print('PASS: user enters a private key in the Session, Agent receives metadata only')
    finally:
        if core.poll() is None:
            core.terminate()
            core.wait(timeout=8)
