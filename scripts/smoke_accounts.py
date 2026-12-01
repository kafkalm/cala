"""Real Core and fixture Codex processes, with three independently signed-in homes."""
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep, time
from uuid import uuid4
import sys
sys.dont_write_bytecode=True
from smoke_peers import Core


def check(root):
    core = Core(root, 'host')
    # Keep the system CLI profile separate from real device credentials.
    system = root / 'system'
    system.mkdir()
    core.env['CALA_TEST_ACCOUNT_HANDOFF']='1'
    core.env['CODEX_HOME'] = str(system)
    core.start()
    try:
        api = core.request
        accounts = []
        for name in ('A', 'B', 'C'):
            profile = api('/v1/providers', {'name':name,'kind':'subscription','agent':'codex'})
            assert profile['actions']==['login'] and profile['kind']=='subscription' and not profile['builtin'] and 'source' not in profile
            account = profile['id'].removeprefix('account-')
            directory = root / 'host' / 'codex-accounts' / account
            directory.mkdir(parents=True)
            (directory / 'auth.json').write_text('{}')
            accounts.append(account)
            if name != 'C':
                (directory / 'fixture-limited').touch()
        (system / 'fixture-limited').touch()
        a,b,c = accounts
        providers=api('/v1/providers?agent=codex')['providers']
        assert {p['id'] for p in providers}=={'native-codex',*('account-'+id for id in accounts)}
        assert all(p['actions']==['login'] for p in providers if not p['builtin'])
        project = api('/v1/projects', {'name':'Accounts','default_model':'fixture-lead'})['id']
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
