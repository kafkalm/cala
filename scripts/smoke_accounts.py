"""Real Core and fixture Codex processes, with three independently signed-in homes."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep, time
from uuid import uuid4
import json
import sys
sys.dont_write_bytecode=True
import subprocess
from smoke_peers import Core, ROOT


def check(root):
    core = Core(root, 'host')
    # Keep the system CLI profile separate from real device credentials.
    system = root / 'system'
    system.mkdir()
    core.env['CALA_TEST_ACCOUNT_HANDOFF']='1'
    core.env['CODEX_HOME'] = str(system)
    core.env.pop('OPENCODE_AUTH_CONTENT', None)
    data = root/'native-data'
    (data/'opencode').mkdir(parents=True)
    (data/'opencode/auth.json').write_text('{"opencode-go":{"type":"api","key":"retired-fixture"}}')
    core.env['XDG_DATA_HOME'] = str(data)
    opencode = root/'opencode-v2'
    opencode.write_text('#!/bin/sh\n[ "$1" = models ] && { echo opencode/test-model; exit 0; }\n[ "$1" = "--version" ] && echo 2.0.0\n')
    opencode.chmod(0o755)
    core.env['CALA_OPENCODE_BIN'] = str(opencode)
    agy = root/'agy'
    calls = root/'agy-calls'
    sample = root/'agy-usage.json'
    agy.write_text('#!/bin/sh\nif [ "$1 $2" = "login --status" ]; then echo "Signed in as test@example.com (Google OAuth)"; exit 0; fi\n[ "$#" = 2 ] && [ "$1" = usage ] && [ "$2" = --json ] || exit 1\necho query >> "$0-calls"\ncat "$0-usage.json"\n')
    agy.chmod(0o755)
    core.env['CALA_AGY_BIN'] = str(agy)
    sample.write_text(json.dumps({'status':'SUCCESS','command':{'name':'usage','data':{'groups':[
        {'name':'Standard','buckets':[
            {'id':'daily','window':'5h','remaining_fraction':1,'reset_time':'2026-12-01T00:00:00Z'},
            {'id':'weekly','window':'weekly','remaining_fraction':0.25},
            {'id':'unmetered','disabled':True,'remaining_fraction':1},
            {'id':'missing'}]}]}}}))
    core.env['CLAUDE_CONFIG_DIR'] = str(system)
    usage = system/'fixture-usage.json'
    usage.write_text(json.dumps([{'type':'result','result':'Current session: 75% used'}]))
    core.env['CALA_CLAUDE_BIN'] = str(Path(__file__).resolve().parent/'fixtures/other_agent.py')
    core.start()
    try:
        api = core.request
        assert api('/v1/agents/opencode/models')['models']==[{'id':'opencode/test-model','name':'opencode/test-model'}]
        accounts = []
        for name in ('A', 'B', 'C'):
            profile = api('/v1/providers', {'name':name,'kind':'subscription','agent':'codex'})
            assert profile['actions']==['login'] and profile['kind']=='subscription' and not profile['builtin'] and 'source' not in profile
            account = profile['id'].removeprefix('account-')
            directory = root / 'host' / 'codex-accounts' / account
            directory.mkdir(parents=True)
            (directory / 'auth.json').write_text('{}')
            (directory / 'fixture-used-percent').write_text(str(len(accounts)+1))
            accounts.append(account)
            if name != 'C':
                (directory / 'fixture-limited').touch()
        (system / 'fixture-limited').touch()
        a,b,c = accounts
        with ThreadPoolExecutor(max_workers=4) as pool:
            reports=list(pool.map(lambda _: api('/v1/providers/usage'), range(4)))
        assert all(report==reports[0] for report in reports)
        assert api('/v1/providers/usage')==reports[0]
        quota={p['id']:p['quota'] for p in reports[0]['providers'] if p['kind']=='subscription'}
        for i,provider_id in enumerate(['native-codex',*('account-'+id for id in accounts)]):
            meter=quota[provider_id]
            assert meter['status']=='available' and meter['observed_at_ms']>0, meter
            assert len(meter['windows'])==1 and meter['windows'][0]['used_percent']==i
            assert meter['windows'][0]['resets_at_ms']==1800000000000
        agy_meter=quota['native-agy']
        assert agy_meter['email']=='test@example.com'
        assert api('/v1/providers/usage?source=native-agy')['providers']==[p for p in reports[0]['providers'] if p['id']=='native-agy']
        chatgpt=api('/v1/providers/usage?settings=true&source=chatgpt')['providers']
        assert {p['id'] for p in chatgpt}=={'native-codex',*('account-'+id for id in accounts)}
        assert not api('/v1/providers/usage?settings=true&source=native-agy')['providers']
        assert agy_meter['status']=='available' and agy_meter['observed_at_ms']>0
        assert [(w['id'],w['window_minutes'],w['used_percent'],w['resets_at_ms']) for w in agy_meter['windows']]==[
            ('daily',300,0,1796083200000),('weekly',10080,75,None)]
        assert calls.read_text().splitlines()==['query']
        sample.write_text('{}')
        assert 'native-gemini' not in quota and 'native-cursor' not in quota
        assert quota['native-opencode']['status']=='unsupported', quota['native-opencode']
        print('PASS: each Codex subscription reads its own independent quota; zero and missing remain distinct')
        providers=api('/v1/providers?agent=codex')['providers']
        assert {p['id'] for p in providers}=={'native-codex','chatgpt-pool',*('account-'+id for id in accounts)}
        assert all(p['actions']==['login'] for p in providers if p['id'].startswith('account-'))
        assert next(p for p in providers if p['id']=='chatgpt-pool')['source']=='chatgpt'
        project = api('/v1/projects', {'name':'Cala Test','default_model':'fixture-lead'})['id']
        topic = api('/v1/topics', {'title':'Limits','project_id':project})['id']
        policy = '/v1/projects/'+project+'/account'

        def task(auto):
            api(policy, {'account':a,'auto_switch':auto})
            return api('/v1/tasks', {'topic_id':topic,'title':'Check','prompt':'Check'})['id']

        def wait(task, status):
            until = monotonic()+12
            while monotonic()<until:
                value = api('/v1/tasks/'+task)
                if value['status']==status:
                    return value['session']
                sleep(.05)
            raise AssertionError(value)

        assert quota['native-claude']['windows'][0]['remaining_percent']==25
        named=api('/v1/subscriptions/claude/accounts',{'name':'Work'})['id']
        folder=root/'host'/'claude-accounts'/named
        folder.mkdir(parents=True)
        (folder/'fixture-usage.json').write_text(json.dumps([{'type':'result','result':'Current week (all models): 0% used'}]))
        def settings_usage():
            return {p['id']:p['quota'] for p in api('/v1/providers/usage?settings=true&refresh=true')['providers'] if p['kind']=='subscription'}
        usage.unlink()
        meters=settings_usage()
        assert meters['native-claude']['status']=='unavailable'
        assert meters['claude-account-'+named]['windows'][0]['remaining_percent']==100
        assert 'native-agy' not in meters and calls.read_text().splitlines()==['query']
        rows=api('/v1/subscriptions/claude/accounts')['accounts']
        assert [row['id'] for row in rows if row.get('preferred')]==['claude-default']
        api('/v1/subscriptions/claude/accounts/'+named,method='DELETE')
        unavailable=next(p['quota'] for p in api('/v1/providers/usage')['providers'] if p['id']=='native-agy')
        assert unavailable.pop('failed_at_ms')>0
        assert unavailable=={'status':'unavailable','observed_at_ms':None,'windows':[]}
        assert calls.read_text().splitlines()==['query','query']
        print('PASS: Claude /usage is independent per profile before any session, and failed refresh has a distinct timestamp')

        terminal={k:v for k,v in core.env.items() if not k.startswith('CALA_')}
        terminal.update(CALA_URL=f'http://127.0.0.1:{core.port}',CALA_TOKEN=core.token)
        def cli(*args):
            return json.loads(subprocess.check_output([ROOT/'target/debug/cala','--json',*args],env=terminal,timeout=12))
        listed=cli('provider','accounts','chatgpt')['accounts']
        assert any(row['id']==c and row['connection_id']=='account-'+c for row in listed)
        pinned=task(False)
        cli('task','account',pinned,c)
        assert cli('task','run',pinned,'--wait','--timeout','10')['status']=='completed'
        assert cli('task','get',pinned)['session']['provider_id']=='account-'+c

        cli('task','account',pinned,b)
        assert cli('task','config',pinned)['selected']['provider_id']=='account-'+b
        assert cli('task','config',pinned,'--effort','high')['selected']['provider_id']=='account-'+b
        cli('task','send',pinned,'Check again')
        assert wait(pinned,'interrupted')['provider_id']=='account-'+b

        fixed, automatic = task(False), task(True)
        for id in (fixed,automatic):
            api('/v1/tasks/'+id+'/run',{})
        assert wait(fixed,'interrupted')['provider_id']=='account-'+a
        assert wait(automatic,'completed')['provider_id']=='account-'+c
        switches = [e['payload']['to_account'] for e in api('/v1/events')['events']
                    if e['task_id']==automatic and e['kind']=='session.agent_switched']
        assert switches==['default',b,c], switches
        api('/v1/tasks/'+fixed+'/switch-agent',{'request_id':str(uuid4()),'agent':'codex','model':'fixture-lead','provider_id':'account-'+c})
        assert wait(fixed,'completed')['provider_id']=='account-'+c
        assert api('/v1/tasks/'+task(False))['session']['provider_id']=='account-'+a
        # C is limited too. Only B reports a reset. The scheduled continuation survives restart.
        profiles=root/'host'/'codex-accounts'
        (profiles/c/'fixture-limited').touch()
        (profiles/b/'fixture-reset').write_text(str(int(time())+4))
        queued=task(True)
        api('/v1/tasks/'+queued+'/run',{})
        wait(queued,'interrupted')
        core.stop()
        core.start()
        assert wait(queued,'completed')['provider_id']=='account-'+b
        print('PASS: known quota reset resumes on its account after host restart')
        print('PASS: independent profiles, project inheritance, manual switch and bounded quota fallback')
    finally:
        core.stop()


if __name__=='__main__':
    with TemporaryDirectory() as tmp:
        check(Path(tmp))
