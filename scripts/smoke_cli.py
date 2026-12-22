#!/usr/bin/env python3
"""CLI contract and injection under all supported process protocols. No provider calls."""
import json
import os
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
    assert 'task dispatch' in run('help','api')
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
        assert cli('peer','list')==cli('peers')
        missing=cli('task','get','absent',fail=True)
        assert missing['status']==404 and missing['body']['error']
        op=str(uuid.uuid4())
        first=cli('task','create',draft['id'],'First','--key',op)
        assert first==cli('--key',op,'task','create',draft['id'],'First')
        rejected=cli('--key',op,'task','create',draft['id'],'Different',fail=True)
        assert rejected['status']==409 and rejected['operation_id']==op
        assert cli('operation','get',op)['state']=='finished'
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

        checked=cli('topic','start','inspiration','Cross-session','--prompt','fixture-collaboration','--wait','--timeout','22')
        assert checked.get('summary')=='collaboration verified', (checked,(work/'thread.error').read_text() if (work/'thread.error').exists() else '')
        print('PASS: session lookup, cross-task reads, search, turn-pinned waits, Bot handoff and Topic race')

        topic=next(t for t in cli('api','GET','/v1/snapshot')['topics'] if t['id']==checked['topic_id'])
        race=topic['races'][0]['id']
        assert cli('race','choose',race,'original')['decision']=='original'
        target=checked['task_id']
        timeout=cli('task','send',target,'--wait','--timeout','1','hold',fail=True)
        active=cli('task','read',target,'--last')
        assert active['status']=='running' and 'summary' not in active
        assert f"task wait {target} --start {active['start']}" in timeout['error'],timeout
        steered=cli('task','send',target,'More context','--wait','--timeout','5')
        assert steered['start']==active['start'] and steered['summary']=='Steered: More context'
        cli('task','send',target,'hold')
        for _ in range(100):
            if cli('task','get',target)['session']['active_turn_id']:
                break
            time.sleep(.05)
        cli('task','interrupt',target)
        assert cli('task','wait',target,'--timeout','5')['status']=='interrupted'
        assert cli('task','wait',target,'--start',str(checked['start']))==checked
        print('PASS: user race decision, wait timeout, steering and interruption without stale results')
    finally:
        if core.poll() is None:
            core.terminate()
            core.wait(timeout=8)
