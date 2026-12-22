#!/usr/bin/env python3
"""Exercise account-specific ACP catalogs, launches, quota recovery and pinning."""
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time
import uuid

PROFILES = {'agy': 'HOME', 'pi': 'PI_CODING_AGENT_DIR', 'opencode': 'XDG_DATA_HOME', 'dsh': 'DSH_HOME'}


def cli(agent):
    directory = Path(os.environ[PROFILES[agent]])
    if agent == 'pi' and (directory / 'auth.json').is_file():
        directory = (directory / 'auth.json').resolve().parent
    if sys.argv[1:] == ['auth', 'list']:
        print('fixture oauth' if (directory / 'profile').exists() else '0 credentials')
        return
    if sys.argv[1:] == ['models']:
        print('fixture/test')
        return
    if agent == 'agy':
        assert sys.argv[1] == 'acp'
        assert os.environ.get('AGY_CLI_FORCE_FILE_TOKEN_STORAGE') == 'true' or directory.name == 'system'
    session = str(uuid.uuid4())
    model = 'fixture/test'
    options = [{'id':'model','category':'model','type':'select','currentValue':model,'options':[{'value':model,'name':'Test'}]},
               {'id':'mode','category':'mode','type':'select','currentValue':'default','options':[{'value':'default','name':'Default'}]}]
    for line in sys.stdin:
        req = json.loads(line)
        method = req['method']
        response = {'id':req.get('id'), 'jsonrpc':'2.0'}
        if method == 'initialize':
            result = {'protocolVersion':1,'agentCapabilities':{'_meta':{'antigravity':{'systemPrompt':{'append':True}}}}}
        elif method == 'session/new' and not (directory / 'profile').exists():
            response['error'] = {'code':-32000,'message':'Authentication required'}
        elif method in ('session/new','session/set_config_option','session/set_model'):
            result = {'sessionId':session,'configOptions':options}
        elif method == 'session/prompt':
            with open(os.environ['CALA_PROFILE_LOG'], 'a') as log:
                print(directory.name, file=log)
            status = (directory / 'profile').read_text()
            if status == 'ok':
                result = {'stopReason':'end_turn'}
            elif status == 'quota':
                response['error'] = {'code':-32603,'message':'Provider rejected','data':{'status':'RESOURCE_EXHAUSTED'}}
            else:
                response['error'] = {'code':-32603,'message':'Network failure'}
        elif 'id' not in req:
            continue
        else:
            result = {}
        if 'error' not in response:
            response['result'] = result
        print(json.dumps(response), flush=True)


def check():
    from smoke_peers import Core
    with tempfile.TemporaryDirectory(prefix='cala-profiles-') as tmp:
        root = Path(tmp)
        work = root/'work'
        work.mkdir()
        system = root/'system'
        system.mkdir()
        core = Core(root,'host')
        log = root/'launches'
        core.env['CALA_PROFILE_LOG'] = str(log)
        for agent,key in PROFILES.items():
            tool = root/agent
            tool.symlink_to(Path(__file__).resolve())
            core.env['CALA_'+agent.upper()+'_BIN'] = str(tool)
            core.env[key] = str(system)
        core.start()
        try:
            api = core.request
            project = api('/v1/projects',{'name':'Cala Test','workdir':str(work)})
            topic = api('/v1/topics',{'project_id':project['id'],'title':'Isolation'})
            for agent in PROFILES:
                base = '/v1/subscriptions/'+agent
                pool = agent+'-pool'
                ids = [api(base+'/accounts',{'name':n})['id'] for n in ('First','Backup')]
                folders = [root/'host'/(agent+'-accounts')/i for i in ids]
                for folder in folders:
                    folder.mkdir(parents=True)
                    (folder/'profile').write_text('ok')
                    (folder/'auth.json').write_text('{"test":{"type":"oauth","access":"fixture"}}')
                    (folder/'.credentials.yaml').write_text('test: yes')
                api(base+'/accounts/order',{'ids':ids+[agent+'-default']},method='PUT')
                rows = api(base+'/accounts?refresh=true')['accounts']
                assert [a['id'] for a in rows if a['native']['ready']]==ids, rows
                catalog = api('/v1/agents/'+agent+'/models?provider_id='+pool)
                assert [a['id'] for a in catalog['models'][0]['accounts']] == ids, catalog
                api(base+'/policy',{'auto_switch':True},method='PUT')

                def run(status, expected, launches, provider=None):
                    log.write_text('')
                    (folders[0]/'profile').write_text(status)
                    args = {'topic_id':topic['id'],'agent':agent,'title':'Quota','prompt':'test','model':'fixture/test'}
                    if provider:
                        args['provider_id'] = provider
                    task = api('/v1/tasks',args)['id']
                    api('/v1/tasks/'+task+'/run',{})
                    for _ in range(300):
                        state = api('/v1/tasks/'+task)['status']
                        if state in ('failed','interrupted','completed'):
                            break
                        time.sleep(.04)
                    with sqlite3.connect(root/'host/cala.sqlite') as conn:
                        saved = conn.execute('select account from task_accounts where task_id=?',(task,)).fetchone()[0]
                        events = conn.execute('select kind,substr(payload,1,180) from events where task_id=? order by id desc limit 3',(task,)).fetchall()
                    assert (state,log.read_text().splitlines(),saved)==(expected,launches,launches[-1]),(agent,state,log.read_text(),saved,events)
                run('quota','completed',ids,pool)
                run('error','failed',ids[:1],pool)
                run('quota','interrupted',ids[:1],rows[0]['connection_id'])
                api(base+'/accounts/order',{'ids':ids[::-1]+[agent+'-default']},method='PUT')
                run('ok','completed',ids[1:])
                print('PASS:',agent,'profile isolation, auto switch, error, pin, default priority',flush=True)
        finally:
            core.stop()


if __name__ == '__main__':
    name = Path(sys.argv[0]).name
    if name in PROFILES:
        cli(name)
    else:
        check()
