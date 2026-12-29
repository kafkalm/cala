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
    # No node or Pi in the host PATH. Only the npm shim in Pi's prefix may handle the update.
    env.update(HOME=tmp, ZCODE_CJS=str(root/'missing.cjs'), NVM_DIR=str(root/'nvm home'))
    for key in ['PI_ACP_PI_PACKAGE_DIR','CALA_PI_BIN']:env.pop(key,None)
    prefix=Path(env['NVM_DIR'])/'versions/node/v24.2.0'
    sdk=prefix/'lib/node_modules/@earendil-works/pi-coding-agent'
    sdk.mkdir(parents=True);(prefix/'bin').mkdir()
    (prefix/'bin/node').symlink_to('/bin/sh')
    (sdk/'cli.js').write_text('#!/usr/bin/env node\necho 1.10.0\n')
    (sdk/'cli.js').chmod(0o755)
    (prefix/'bin/pi').symlink_to(sdk/'cli.js')
    updater=prefix/'bin/npm'
    updater.write_text('''#!/usr/bin/env node
set -e
test "$npm_config_prefix/bin/npm" = "$0"
test "$*" = "install -g @earendil-works/pi-coding-agent@^1"
echo "NVM prefix verified"
''')
    updater.chmod(0o755)
    adapter=bins/'openma-pi-acp'
    adapter.write_text('#!/bin/sh\nexit 0\n');adapter.chmod(0o755)
    (bins/'package.json').write_text(json.dumps({'name':'@openma/pi-acp','version':'0.1.9'}))
    local_agents=('codex','claude','dsh','opencode','pi')
    for kind in ['CODEX','CLAUDE','DSH','AGY']:env[f'CALA_{kind}_BIN']=str(bins/kind.lower())
    claude=bins/'claude'
    env.pop('CALA_OPENCODE_BIN',None)
    def agent_cli(*args):
        terminal={k:v for k,v in env.items() if not k.startswith('CALA_')}
        terminal.update(CALA_TOKEN=token,CALA_URL=base)
        return json.loads(subprocess.check_output([ROOT/'target/debug/cala','--json','agent',*args],env=terminal,timeout=15))
    def req(path,body=None,method=None,status=200):
        q=urllib.request.Request(base+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers={'Authorization':'Bearer '+token,'Content-Type':'application/json'})
        try:r=urllib.request.urlopen(q,timeout=15)
        except urllib.error.HTTPError as e:r=e
        with r:
            payload=r.read();assert r.status==status,(path,r.status,payload);return json.loads(payload)
    def wait_for_install(agent):
        for _ in range(100):
            row=next(a for a in req('/v1/agents/installations')['agents'] if a['id']==agent)
            if row['operation']['status']!='running':return row
            time.sleep(.1)
        raise AssertionError(row)
    log=open(root/'core.log','w');p=subprocess.Popen([str(ROOT/'target/debug/cala-core')],env=env,stdout=log,stderr=log)
    try:
        for _ in range(100):
            try:req('/health');break
            except Exception:time.sleep(.1)
        from fixtures.acp_clients import CLIENTS, AUTO
        first=agent_cli('installations')['agents'];assert len(first)==6+len(CLIENTS)
        by_id={row['id']:row for row in first}
        for agent in CLIENTS:
            modes=by_id[agent]['launch']['permission_modes']
            assert ('approve_for_me' in modes)==(agent in AUTO)
            saved=req('/v1/agents/'+agent+'/launch',dict(arguments='',environment={},permission_mode='full_access'),'PUT')
            assert saved['permission_mode']=='full_access'
        defaults={a['id']:a['defaults']['permission_mode'] for a in req('/v1/agents')['agents']}
        assert all(defaults[agent]=='full_access' for agent in CLIENTS)
        print('PASS: ACP preset launch permissions and saved defaults')
        assert 'hermes acp --check' in by_id['hermes']['install_command']
        assert '--no-gateway-service' in by_id['hermes']['install_command']
        assert not by_id['zcode']['installable'] and by_id['zcode']['requirement']=='ZCode Desktop' and not by_id['zcode'].get('error')
        native={p['id'] for p in req('/v1/providers')['providers'] if p.get('builtin') and 'login' in p['actions']}
        assert native=={'native-agy','native-pi','native-opencode','native-dsh',*('native-'+id for id in CLIENTS)},native
        assert {id for id,row in by_id.items() if row['native_quota']}=={'agy','opencode'}
        for agent in ('pi','dsh'):
            assert set(by_id[agent]['api_sources'])=={'openai','anthropic','openrouter','deepseek'}
        assert by_id['pi']['installed'] and by_id['pi']['version']=='1.10.0',by_id['pi']
        assert by_id['pi']['components']['openma-pi-acp']['version']=='0.1.9'
        assert agent_cli('update','pi','--component','pi')['status']=='running'
        row=wait_for_install('pi')
        assert row['operation']['status']=='complete',row
        assert 'NVM prefix verified' in agent_cli('install-log','pi')['log']
        print('PASS: Pi detection and component update with NVM missing from PATH')
        assert set(by_id['claude']['api_sources'])=={'anthropic','openrouter'}
        assert set(by_id['codex']['api_sources'])=={'openai','openrouter'}
        claude.write_text('''#!/bin/sh
case "$1" in
  update) test ! -f "$HOME/probing" || exit 1; touch "$HOME/updated" ;;
  --version)
    if mv "$HOME/updated" "$HOME/probing" 2>/dev/null; then exit 1; fi
    echo "2.1.358 (Claude Code)" ;;
  *) exit 1 ;;
esac
''')
        claude.chmod(0o755)
        assert agent_cli('update','claude')['status']=='running'
        # Let the installer's verification claim the failed probe before polling.
        for _ in range(100):
            if (root/'probing').exists():break
            time.sleep(.05)
        assert (root/'probing').exists()
        row=wait_for_install('claude')
        assert row['installed'] and row['version'].startswith('2.1.358'),row
        assert row['operation']['status']=='complete' and not row['operation'].get('error'),row
        assert agent_cli('update','claude')['status']=='running'
        row=wait_for_install('claude')
        assert row['installed'] and row['operation']['status']=='failed',row
        assert 'claude update failed' in row['operation']['error'],row
        print('PASS: recovered verification clears the alert, failed update stays visible')
        start=time.time();assert req('/v1/agents/opencode/install',{})['status']=='running';assert time.time()-start<2
        assert req('/v1/agents/opencode/install',{})['status']=='running'
        row=wait_for_install('opencode')
        assert row['installed'] and row['operation']['status']=='complete',row
        assert Path(row['path'])==bins/'opencode',row
        assert 'Installing fixture CLI' in req('/v1/agents/opencode/install/log')['log']
        req('/v1/agents/opencode/executable',{'path':'relative'},'PUT',400)
        assert agent_cli('executable','opencode',row['path'])['installed']
        launch=dict(arguments='--verbose',environment={},permission_mode=by_id['codex']['launch']['permission_mode'])
        agent_cli('launch','codex',json.dumps(launch))
        assert next(a for a in agent_cli('installations')['agents'] if a['id']=='codex')['launch']['arguments']=='--verbose'
        req('/v1/providers/chatgpt/policy',{'auto_switch':True},'PUT')
        assert req('/v1/providers/chatgpt/policy')['auto_switch']
        req('/v1/agents/pi/defaults',{'provider_id':'chatgpt-pool'},'PUT',400)
        req('/v1/agents/codex/defaults',{'provider_id':'chatgpt-pool'},'PUT')
        assert req('/v1/agents/codex/defaults')['selection']['provider_id']=='chatgpt-pool'
        project=req('/v1/projects',{'name':'Cala Test','workdir':str(root)})
        topic=req('/v1/topics',{'project_id':project['id'],'title':'defaults'})
        task=req('/v1/tasks',{'topic_id':topic['id'],'title':'snapshot','prompt':'test','agent':'codex'})
        assert task['session']['provider_id']=='chatgpt-pool',task
        assert task['session']['auto_switch'],task
        req('/v1/providers/chatgpt/policy',{'auto_switch':False},'PUT')
        assert req('/v1/tasks/'+task['id'])['session']['auto_switch']
        req('/v1/agents/codex/defaults',method='DELETE')
        assert req('/v1/agents/codex/defaults')['selection'] is None
        print('PASS: host installation, duplicate start, verification, logs, path override, policy and immutable task defaults')
        # Each CLI times out once on a normal refresh, including the Pi SDK.
        for agent in (*local_agents,'agy'):
            cli=bins/agent
            cli.write_text('''#!/bin/sh
test "$1" = --version || exit 1
if test ! -e "$0.started"; then : > "$0.started"; exec sleep 30; fi
case "$0" in */agy) exit 1 ;; esac
echo 1.10.1
''')
            cli.chmod(0o755)
        rows={a['id']:a for a in req('/v1/agents/installations?refresh=true')['agents']}
        for agent in local_agents:
            row=rows[agent]
            assert row['installed'] and row['version']=='1.10.1' and not row['error'],row
        # Deferred probes run only on demand. Fail the retry before any network lookup.
        assert not (bins/'agy.started').exists()
        assert req('/v1/agents/agy/versions',status=400)['error']=='Version check failed'
        print('PASS: local and deferred version probes retry once after timeout')
    finally:p.terminate();p.wait(timeout=10);log.close()
