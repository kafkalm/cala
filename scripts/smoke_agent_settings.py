#!/usr/bin/env python3
"""Isolated host: global installation, executable overrides and default snapshots."""
import json, os, socket, subprocess, tempfile, time, urllib.request, urllib.error
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory(prefix='cala-settings-') as tmp:
    root=Path(tmp); data=root/'data'; bins=root/'bin'; bins.mkdir()
    npm=bins/'npm'
    npm.write_text('''#!/usr/bin/env python3
import pathlib,sys,time
assert sys.argv[1:]==['install','-g','@opencode/cli']
bindir=pathlib.Path(__file__).parent
print('Installing fixture CLI',flush=True);time.sleep(.5)
p=bindir/'opencode';p.write_text('#!/bin/sh\\necho fixture-1.0\\n');p.chmod(0o755)
''');npm.chmod(0o755)
    with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
    token='isolated-settings-test-token-00000000';base=f'http://127.0.0.1:{port}'
    env={**os.environ,'CALA_DATA_DIR':str(data),'CALA_TOKEN':token,'CALA_LISTEN':f'127.0.0.1:{port}','PATH':str(bins)+':/usr/bin:/bin'}
    for kind in ['CODEX','CLAUDE','PI','DSH','AGY']:env[f'CALA_{kind}_BIN']=str(bins/'missing')
    env.pop('CALA_OPENCODE_BIN',None)
    def req(path,body=None,method=None,status=200):
        q=urllib.request.Request(base+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
        try:r=urllib.request.urlopen(q,timeout=15)
        except urllib.error.HTTPError as e:r=e
        with r:
            payload=r.read();assert r.status==status,(path,r.status,payload);return json.loads(payload)
    log=open(root/'core.log','w');p=subprocess.Popen([str(ROOT/'target/debug/cala-core')],env=env,stdout=log,stderr=log)
    try:
        for _ in range(100):
            try:req('/health');break
            except Exception:time.sleep(.1)
        first=req('/v1/agents/installations')['agents'];assert len(first)==6
        by_id={row['id']:row for row in first}
        native={p['id'] for p in req('/v1/providers')['providers'] if p.get('builtin') and 'login' in p['actions']}
        assert native=={'native-agy','native-pi','native-opencode','native-dsh'},native
        assert {id for id,row in by_id.items() if row['native_quota']}=={'agy','opencode'}
        assert by_id['pi']['api_sources']==[]
        assert set(by_id['claude']['api_sources'])=={'anthropic','openrouter'}
        assert set(by_id['codex']['api_sources'])=={'openai','openrouter'}
        start=time.time();assert req('/v1/agents/opencode/install',{})['status']=='running';assert time.time()-start<2
        assert req('/v1/agents/opencode/install',{})['status']=='running'
        for _ in range(40):
            row=next(a for a in req('/v1/agents/installations')['agents'] if a['id']=='opencode')
            if row.get('operation',{}).get('status')!='running':break
            time.sleep(.1)
        assert row['installed'] and row['operation']['status']=='complete',row
        assert Path(row['path'])==bins/'opencode',row
        assert 'Installing fixture CLI' in req('/v1/agents/opencode/install/log')['log']
        req('/v1/agents/opencode/executable',{'path':'relative'},'PUT',400)
        assert req('/v1/agents/opencode/executable',{'path':row['path']},'PUT')['installed']
        req('/v1/providers/chatgpt/policy',{'auto_switch':True},'PUT')
        assert req('/v1/providers/chatgpt/policy')['auto_switch']
        req('/v1/agents/pi/defaults',{'provider_id':'chatgpt-pool'},'PUT',400)
        req('/v1/agents/codex/defaults',{'provider_id':'chatgpt-pool'},'PUT')
        assert req('/v1/agents/codex/defaults')['selection']['provider_id']=='chatgpt-pool'
        project=req('/v1/projects',{'name':'settings-test','workdir':str(root)})
        topic=req('/v1/topics',{'project_id':project['id'],'title':'defaults'})
        task=req('/v1/tasks',{'topic_id':topic['id'],'title':'snapshot','prompt':'test','agent':'codex'})
        assert task['session']['provider_id']=='chatgpt-pool',task
        assert task['session']['auto_switch'],task
        req('/v1/providers/chatgpt/policy',{'auto_switch':False},'PUT')
        assert req('/v1/tasks/'+task['id'])['session']['auto_switch']
        req('/v1/agents/codex/defaults',method='DELETE')
        assert req('/v1/agents/codex/defaults')['selection'] is None
        print('PASS: host installation, duplicate start, verification, logs, path override, policy and immutable task defaults')
    finally:p.terminate();p.wait(timeout=10);log.close()
