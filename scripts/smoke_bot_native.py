"""Optional offline acceptance with installed Agent clients and a real Cala Core.

Run "python3 scripts/smoke_bot_native.py codex claude opencode pi dsh agy".
Each client gets an empty HOME, a local-only test key and scripted model responses.
No provider SDKs required. Codex request decompression may require zstd on PATH.
"""
import argparse
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]
AGENTS = ('codex', 'claude', 'opencode', 'pi', 'dsh', 'agy')


def call(agent, body, color):
    """Read the tools that actually reached the model, including deferred tools."""
    if not color:
        return None
    tools = [t.get('function', t).get('name') for t in body['tools']]
    for namespace in body['tools']:
        if namespace.get('name') == 'mcp__cala_ui':
            tools.extend(tool['name'] for tool in namespace['tools'])
    history = str(body)
    shell_id, ui_id = 'call_cli_' + color, 'call_ui_' + color
    if shell_id not in history:
        cmd = 'cala --json project list' if color == 'dark' else 'cala --json space list'
        cmd = 'git --version && ' + cmd
        if agent == 'codex':
            return 'exec_command', dict(cmd=cmd), shell_id
        if agent == 'agy':
            return 'run_command', dict(CommandLine=cmd, WaitMsBeforeAsync=5000, toolSummary='Cala workspace lookup'), shell_id
        name = 'Bash' if agent == 'claude' else 'bash'
        return name, dict(command=cmd, description='Cala workspace lookup'), shell_id
    if ui_id in history:
        return None
    args = dict(key='theme', value=color)
    if agent == 'agy' and 'client_settings' in str(body['systemInstruction']):
        return 'call_mcp_tool', dict(ServerName='cala_ui', ToolName='client_settings', Arguments=args), ui_id
    for name in tools:
        if name and name.endswith('client_settings'):
            return name, args, ui_id
    if 'tool_search' in tools and 'call_search_' + color not in history:
        return 'tool_search', dict(query='client_settings'), 'call_search_' + color
    return None


class Model(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(json.dumps(dict(data=getattr(self.server, 'catalog', []), object='list', models=[])).encode())

    def event(self, event=None, **payload):
        header = ''
        if event:
            header = 'event: ' + event + '\n'
            payload['type'] = event
        self.wfile.write((header + 'data: ' + json.dumps(payload) + '\n\n').encode())

    def model_request(self, body):
        if not self.server.requests:
            self.server.first = time.monotonic()
            messages = body.get('input', body.get('messages', body.get('contents', [])))
            self.server.user = str([m for m in messages if m.get('role') == 'user'])
            self.server.instructions = str([
                body.get('system'), body.get('systemInstruction'), body.get('instructions'),
                *[m for m in messages if m.get('role') in ('system', 'developer')],
            ])
        self.server.requests.append(str(body))
        if len(self.server.requests) <= 5:
            return call(self.server.agent, body, self.server.color)

    def do_POST(self):
        data = self.rfile.read(int(self.headers['Content-Length']))
        if self.headers.get('Content-Encoding') == 'zstd':
            data = subprocess.check_output(['zstd', '-d', '-q'], input=data)
        body = json.loads(data)
        if body.get('model') == 'window-fixture' and getattr(self.server, 'reject', False):
            self.server.rejected.append(str(body))
            self.send_error(400, 'Compaction unavailable')
            return
        # The attention review runs separately from ordinary turns and titles.
        review = 'Classify a finished Cala task turn' in str(body)
        action, text = None, '{"state":"clear"}' if review else 'Title'
        if body.get('tools') and 'Cala Skill (' in str(body):
            action = self.model_request(body)
            text = 'FRONTEND_OK'
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        rid = 'resp_' + uuid.uuid4().hex
        if action:
            name, args, cid = action
        if self.server.agent == 'agy':
            part = dict(functionCall=dict(name=name, args=args, id=cid)) if action else dict(text=text)
            result = dict(candidates=[dict(index=0, content=dict(role='model', parts=[part]), finishReason='STOP')],
                          usageMetadata=dict(promptTokenCount=500, candidatesTokenCount=20, totalTokenCount=520),
                          responseId=rid)
            if 'streamGenerateContent' in self.path:
                self.event(**result)
            else:
                self.wfile.write(json.dumps(result).encode())
        elif '/responses' in self.path:
            self.event('response.created', response=dict(id=rid, status='in_progress'))
            if action:
                item = dict(id='fc_' + rid, type='function_call', name=name, arguments=json.dumps(args), call_id=cid)
                if name == 'client_settings' and any(t.get('name') == 'mcp__cala_ui' for t in body['tools']):
                    item['namespace'] = 'mcp__cala_ui'
            else:
                item = dict(id='msg_' + rid, type='message', role='assistant', content=[dict(type='output_text', text=text)])
            for kind in ('added', 'done'):
                self.event('response.output_item.' + kind, output_index=0, item=item)
            total = 520
            if body.get('model') == 'window-fixture':
                last = body['input'][-1]
                if last.get('role') == 'user' and last['content'][0].get('text') == 'Measure context':
                    total = self.server.used
            self.event('response.completed', response=dict(id=rid, status='completed', output=[item],
                       usage=dict(input_tokens=total-20, output_tokens=20, total_tokens=total)))
        elif '/messages' in self.path:
            self.event('message_start', message=dict(type='message', id='msg_' + rid, role='assistant', content=[],
                       model=body['model'], stop_reason=None, usage=dict(input_tokens=500, output_tokens=1)))
            block = dict(type='tool_use', id=cid, name=name, input={}) if action else dict(type='text', text='')
            delta = dict(type='input_json_delta', partial_json=json.dumps(args)) if action else dict(type='text_delta', text=text)
            self.event('content_block_start', index=0, content_block=block)
            self.event('content_block_delta', index=0, delta=delta)
            self.event('content_block_stop', index=0)
            self.event('message_delta', delta=dict(stop_reason='tool_use' if action else 'end_turn', stop_sequence=None),
                       usage=dict(output_tokens=20))
            self.event('message_stop')
        else:
            def chunk(delta, stop=None):
                self.event(id=rid, object='chat.completion.chunk', created=int(time.time()), model=body['model'],
                           choices=[dict(index=0, delta=delta, finish_reason=stop)])
            chunk(dict(role='assistant'))
            if action:
                chunk(dict(tool_calls=[dict(index=0, type='function', id=cid,
                                            function=dict(name=name, arguments=json.dumps(args)))]))
            else:
                chunk(dict(content=text))
            chunk({}, 'tool_calls' if action else 'stop')
            self.wfile.write(b'data: [DONE]\n\n')


def environment(agent, home, url):
    def save(path, data):
        file = home / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(data if isinstance(data, str) else json.dumps(data))

    key = 'CALA_' + agent.upper() + '_BIN'
    binary = shutil.which(os.environ.get(key, 'openma-pi-acp' if agent == 'pi' else agent))
    if not binary:
        raise SystemExit(f'Could not find {agent}. Set {key} to its executable.')
    env = {k: os.environ[k] for k in ('PATH', 'LANG', 'USER', 'SHELL', 'PI_ACP_PI_PACKAGE_DIR') if k in os.environ}
    env[key] = str(Path(binary).absolute())
    (home / 'temp').mkdir()
    env.update(HOME=str(home), TMPDIR=str(home / 'temp'), CALA_LISTEN='127.0.0.1:0', CALA_DATA_DIR=str(home / 'data'),
               CALA_TOKEN=str(uuid.uuid4()), NO_PROXY='localhost,127.0.0.1',
               HTTPS_PROXY='http://127.0.0.1:1', HTTP_PROXY='http://127.0.0.1:1',
               XDG_CONFIG_HOME=str(home / '.config'), XDG_CACHE_HOME=str(home / '.cache'),
               XDG_DATA_HOME=str(home / '.local/share'))
    if agent == 'codex':
        env.update(CODEX_HOME=str(home / 'codex'), CODEX_LOCAL_KEY='local-only')
        save('codex/config.toml', f'''model="gpt-5.4"
model_provider="localtest"
cli_auth_credentials_store="file"
[model_providers.localtest]
name="localtest"
base_url="{url}/v1"
wire_api="responses"
env_key="CODEX_LOCAL_KEY"
requires_openai_auth=false
''')
    elif agent == 'claude':
        env.update(CLAUDE_CONFIG_DIR=str(home / 'claude'), DISABLE_AUTOUPDATER='1',
                   CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC='1', ENABLE_TOOL_SEARCH='false',
                   ANTHROPIC_BASE_URL=url, ANTHROPIC_API_KEY='local-only')
    elif agent == 'opencode':
        env.update(OPENCODE_DISABLE_MODELS_FETCH='true', OPENCODE_DISABLE_AUTOUPDATE='true',
                   OPENCODE_DISABLE_DEFAULT_PLUGINS='true')
        local = dict(npm='@ai-sdk/openai-compatible', name='Local', options=dict(apiKey='local-only', baseURL=url+'/v1'),
                     models={'cala-test': {'name': 'Cala test'}})
        save('.config/opencode/AGENTS.md','Existing global instructions.')
        save('.config/opencode/opencode.json', dict(enabled_providers=['localtest'],
             model='localtest/cala-test', provider=dict(localtest=local)))
    elif agent == 'pi':
        env.update(PI_CODING_AGENT_DIR=str(home / 'pi'), PI_OFFLINE='1')
        local = dict(api='openai-completions', apiKey='local-only', baseUrl=url+'/v1',
                     models=[dict(id='cala-test', contextWindow=100000, maxTokens=1024)])
        save('pi/AGENTS.md','Existing global instructions.')
        save('pi/models.json', dict(providers=dict(localtest=local)))
        save('pi/settings.json', dict(defaultProvider='localtest', defaultModel='cala-test'))
    elif agent == 'dsh':
        env.update(DSH_HOME=str(home / 'dsh'), DEEPSEEK_BASE_URL=url+'/v1', DEEPSEEK_API_KEY='local-only')
        save('dsh/.env', 'DEEPSEEK_API_KEY=local-only\nDEEPSEEK_BASE_URL='+url+'/v1\n')
    elif agent == 'agy':
        save('.gemini/antigravity-cli/settings.json', dict(modelProvider='gemini'))
        env.update(GEMINI_API_KEY='local-only', GOOGLE_GEMINI_BASE_URL=url)
    return env


def codex_window(api, topic, model):
    # Exercise the installed app-server's effective window and automatic compact boundary.
    model.catalog = [dict(id='window-fixture', context_window=1050000, max_input_tokens=922000),
                     dict(id='window-small', context_window=128000), dict(id='window-unknown')]
    provider = api('providers', dict(kind='api', source='custom', protocol='openai-responses',
                   base_url=f'http://127.0.0.1:{model.server_port}/v1', api_key='local-only'))

    def run(path, action, body, expect='completed'):
        api(path + action, body)
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline:
            result = api(path)
            if result['status'] != 'running':
                break
            time.sleep(.05)
        if result['status'] != expect:
            events = api('events?task_id=' + result['id'] + '&tail=true')['events']
            raise AssertionError((result['status'], [e for e in events if e['kind'] != 'agent.frame'][-3:]))
        return result['session']

    for used, compact in [(829799, False), (829800, True), (300000, True)]:
        model.used = used
        spec = dict(topic_id=topic, title='Window', prompt='Measure context', agent='codex',
                    provider_id=provider['id'], model='window-fixture')
        task = api('tasks', spec)
        route = 'tasks/' + task['id']
        config = route + '/session/config'
        session = run(route, '/run', {})
        usage = session['context_usage']
        assert (usage['used_tokens'], usage['limit_tokens']) == (used, 922000), usage
        resize = used == 300000
        if resize:
            edit = api(config, dict(context_window=272000), 'PATCH')
            assert edit['pending'] and edit['selected']['context_window'] == 272000, edit
            assert not edit['effective'].get('context_window'), edit
        resumed = run(route, '/reply', dict(prompt='Continue'))
        assert session['native_session_id'] == resumed['native_session_id']
        events = api('events?task_id=' + task['id'] + '&tail=true')['events']
        frames = [e['payload'] for e in events if e['kind'] == 'agent.frame']
        compacted = any(f['method'] == 'thread/compacted' or
                        (f['method'] == 'item/completed' and f['params']['item']['type'] == 'contextCompaction')
                        for f in frames)
        assert compacted == compact, (used, compacted)
        if resize:
            assert resumed['context_usage']['limit_tokens'] == 258400, resumed
            assert api(config)['effective']['context_limit_tokens'] == 258400
            try:
                api(config, dict(model='window-unknown'), 'PATCH')
            except urllib.error.HTTPError as e:
                assert e.code == 400 and b'context window' in e.read()
            else:
                raise AssertionError('Manual window accepted without a model limit')
            api(config, dict(model='window-small'), 'PATCH')
            smaller = run(route, '/reply', dict(prompt='Switch model'))
            assert smaller['context_usage']['limit_tokens'] == 121600, smaller
            assert smaller['native_session_id'] == session['native_session_id']
            assert api(config)['selected']['context_window'] == 272000
            api(config, dict(model='window-fixture'), 'PATCH')
            assert run(route, '/reply', dict(prompt='Switch back'))['context_usage']['limit_tokens'] == 258400
            api(config, dict(context_window=None), 'PATCH')
            child = api('tasks', dict(spec, parent_task_id=task['id']))
            assert child['session']['context_window'] == 272000
            auto = api('tasks', dict(spec, parent_task_id=task['id'], context_window=None))
            assert not auto['session'].get('context_window')
            assert not api('tasks', spec)['session'].get('context_window')
            restored = run(route, '/reply', dict(prompt='Restore'))
            assert restored['context_usage']['limit_tokens'] == 922000, restored
            assert restored['native_session_id'] == session['native_session_id']
            assert api('tasks/' + child['id'])['session']['context_window'] == 272000
            print('PASS codex · shrink, compact, resume, inherit and restore Auto', flush=True)
    print('PASS codex · API input budget and automatic compaction', flush=True)

    # A rejected compaction must never send the pending prompt with the old profile.
    task = api('tasks', spec)
    route = 'tasks/' + task['id']
    session = run(route, '/run', {})
    config = route + '/session/config'
    api(config, dict(context_window=272000), 'PATCH')
    time.sleep(2.6)  # Also exercise a cold resize after the idle client retired.
    model.rejected = []
    model.reject = True
    try:
        failed = run(route, '/reply', dict(prompt='Do not send yet'), expect='failed')
    finally:
        model.reject = False
    assert failed['native_session_id'] == session['native_session_id']
    assert model.rejected and 'Do not send yet' not in str(model.rejected)
    api(config, dict(context_window=None), 'PATCH')
    retry = run(route, '/reply', dict(prompt='Retry with Auto'))
    assert retry['native_session_id'] == session['native_session_id']
    assert retry['context_usage']['limit_tokens'] == 922000
    print('PASS codex · failed compact preserves the native conversation', flush=True)

    # Use the installed client’s own catalog, without an account or external requests.
    catalog = api('agents/codex/models?provider_id=native-codex')['models']
    entry = next(m for m in catalog if m.get('context_options', {}).get('raw', 0) > 128000)
    native = api('tasks', dict(spec, provider_id='native-codex', model=entry['id'], context_window=128000))
    usage = run('tasks/' + native['id'], '/run', {})['context_usage']
    assert usage['limit_tokens'] == 128000 * entry['context_options']['percent'] // 100, usage
    print('PASS codex · native launch override', flush=True)


def exercise(agent, home, model):
    model.agent = agent
    threading.Thread(target=model.serve_forever, daemon=True).start()
    env = environment(agent, home, f'http://127.0.0.1:{model.server_port}')
    env['CALA_SESSION_IDLE_SECS'] = '2'
    core = subprocess.Popen([ROOT / 'target/debug/cala-core'], env=env, cwd=home, stderr=subprocess.PIPE, text=True)

    def api(path, body=None, method=None):
        req = urllib.request.Request(base + '/v1/' + path, method=method, data=json.dumps(body).encode() if body is not None else None,
                headers={'Authorization': 'Bearer ' + env['CALA_TOKEN'], 'Content-Type': 'application/json'})
        with urllib.request.urlopen(req, timeout=8) as response:
            return json.load(response)

    try:
        line = core.stderr.readline()
        assert 'listening on ' in line, line
        base = 'http://' + line.split('listening on ')[1].split()[0]
        # Exercise real provider serialization in a project, including a
        # second turn on the resident session. Never write project instructions.
        project = api('projects', dict(name='Cala Test'))
        root = Path(project['workdir'])
        (root/'AGENTS.md').write_text('Existing project instructions.')
        topic = api('topics', dict(project_id=project['id'],title='Native',worktree=False))
        def opens():
            cursor, count = 0, 0
            while True:
                page = api('events?task_id='+task_a+'&after='+str(cursor))
                if not page['events']:
                    return count
                count += sum(e['kind']=='session.ready' and e['task_id']==task_a for e in page['events'])
                cursor = page['next_cursor']

        timings=[]
        for index,prompt in enumerate(('First ordinary turn','Follow-up ordinary turn','Unrelated task','Back to original','After idle')):
            if index==4:
                before=opens()
                time.sleep(2.6)
            model.color,model.requests=None,[]
            start=time.monotonic()
            if index in (0,2):
                params = dict(topic_id=topic['id'], title='Plain', prompt=prompt, agent=agent,
                              provider_id='native-'+agent)
                if agent == 'agy':
                    # Auto approval is unavailable on hosts without the optional OS sandbox.
                    params['permission_mode'] = 'ask_for_approval'
                task = api('tasks', params)
                route = 'tasks/'+task['id']
                if index==0:
                    original=route
                    task_a=task['id']
                api(route+'/run', {})
            else:
                route=original
                api(route+'/reply', dict(prompt=prompt))
            deadline = time.monotonic()+45
            while time.monotonic()<deadline:
                result=api(route)
                if result['status']!='running':break
                time.sleep(.05)
            assert result['status']=='completed' and model.requests, (agent,result['status'])
            if agent in ('codex', 'claude', 'agy') and index in (0, 4):
                tree = api(route+'/session/processes')['processes']
                names = [row['name'] for row in tree]
                assert names and not {'cala-core', 'cala-mcp'}.intersection(names), (agent, names)
            assert 'Cala Skill (task)' in model.instructions and 'Cala Skill (' not in model.user and prompt in model.user, agent
            timings.append(round((model.first-start)*1000))
            if index==2:
                assert 'First ordinary turn' not in model.user, agent
            if index==0:
                thread_a=result['session']['native_session_id']
            if index==4:
                assert opens()==before+1, (agent,'idle process did not retire')
                assert result['session']['native_session_id']==thread_a
            if index in (3,4):
                assert 'Unrelated task' not in model.user and 'First ordinary turn' in model.user, (agent,model.user[-350:])
            if agent in ('opencode','pi'):
                assert 'Existing global instructions.' in model.instructions
            assert (root/'AGENTS.md').read_text()=='Existing project instructions.'
        print(f'PASS {agent} · ordinary A → A → B → A → idle resume, ms',timings,flush=True)
        flow = None
        # This local model has no auto-review service. Exercise the ordinary
        # interactive mode against an isolated Core and an exact test command.
        if agent in ('claude','agy'):
            api('agents/'+agent+'/launch',dict(arguments='',environment={},permission_mode='ask_for_approval'),'PUT')
        turns = ['dark', 'light']
        if agent == 'codex':
            # A thread started without dynamic tools can acquire its first
            # window via a namespaced MCP tool on resume.
            turns += [None, 'dark']
        client = dict(id=str(uuid.uuid4()), settings=dict(theme=dict(current='light', options=['light','dark','system'])),
                      views=['kanban','radar'], connections=['feishu'], agent_selection=True, reveal=True)
        for phase, count in [('independent', 4), ('continued', 3), ('home', 4)]:
            timings = []
            for index in range(count):
                model.color, model.requests = None, []
                prompt = f'Hello {phase} {index}'
                data = dict(id=str(uuid.uuid4()), text=prompt, agent=agent, client=client,
                            provider_id='native-'+agent, space='personal')
                if phase == 'continued':
                    data['flow'] = test
                if phase == 'home':
                    data['home'] = True
                start = time.monotonic()
                test = api('bot/send', data)['flow']
                if phase == 'home':
                    if index == 0:
                        foreground = test
                    assert test == foreground, (agent, test, foreground)
                while time.monotonic() < start+45:
                    latest = api('workspace/activity?flow=' + test)['items'][0]
                    if latest['state'] != 'running':
                        break
                    time.sleep(.02)
                assert latest['state']=='idle' and model.requests and prompt in model.user, (agent,latest)
                assert 'Cala Skill (bot)' in model.instructions and 'Cala Skill (' not in model.user
                timings.append(round((model.first-start)*1000))
            print(f'{agent} Bot {phase} → first local model request, ms',timings,flush=True)
        for color in turns:
            model.color, model.requests = color, []
            if color is None:
                flow = api('bot/send', dict(id=str(uuid.uuid4()), text='Hello', agent=agent,
                           provider_id='native-codex', space='personal'))['flow']
                deadline = time.monotonic() + 45
                while time.monotonic() < deadline:
                    latest = api('workspace/activity?flow=' + flow)['items'][0]
                    if latest['state'] != 'running':
                        break
                    time.sleep(0.1)
                assert latest['state'] == 'idle' and 'FRONTEND_OK' in latest['text']
                continue
            previous, cli_field = ('light', 'default_worktree') if color == 'dark' else ('dark', 'inspiration_id')
            client = dict(id=str(uuid.uuid4()), settings=dict(theme=dict(current=previous, options=['light','dark','system'])),
                          views=['kanban','radar'], connections=['feishu'], agent_selection=True, reveal=True)
            # Exercise real CLI calls on the resident Codex home across windows.
            resident = agent == 'codex' and flow is None
            result = api('bot/send', dict(id=str(uuid.uuid4()), flow=flow, home=resident, text=f'Switch Cala to {color} mode.',
                         agent=agent, provider_id='native-'+agent, client=client, space='personal'))
            if resident:
                assert result['flow'] == foreground
            assert not flow or result['flow'] == flow
            flow = result['flow']
            action_id = None
            deadline = time.monotonic() + 45
            while time.monotonic() < deadline:
                page = api('bot/client-actions?wait=true&client_id=' + client['id'])
                if not page['active']:
                    pending = api('workspace/activity?flow='+flow+'&tab=pending')['items']
                    if not pending: break
                    form = pending[0]['data']['interaction']
                    assert form['kind']=='approval'
                    detail = form['detail']
                    raw = detail.get('input') or detail.get('toolCall',{}).get('rawInput',{})
                    if raw.get('ServerName') == 'cala_ui':
                        assert raw['ToolName']=='client_settings' and raw['Arguments']==dict(key='theme',value=color)
                    else:
                        cmd = raw.get('command') or raw.get('CommandLine')
                        assert cmd == 'git --version && cala --json ' + ('project list' if color=='dark' else 'space list'), detail
                    once = 'accept' if agent == 'claude' else 'option:'+next(o['optionId'] for o in detail['options'] if o['kind']=='allow_once')
                    api('bot/actions', dict(id=pending[0]['id'],client=client,reply=dict(kind='approval',action_id=once)))
                    continue
                for item in page['items']:
                    assert not action_id and item['effect'] == dict(action='set', key='theme', value=color), item
                    action_id = item['id']
                    receipt = api('bot/client-actions/' + action_id, dict(client_id=client['id'], status='applied', actual=color))
                    assert receipt['status'] == 'applied'
            latest = api('workspace/activity?flow=' + flow)['items'][0]
            assert latest['state'] == 'idle' and 'FRONTEND_OK' in latest['text'] and action_id, (agent, latest['text'])
            assert f'Switch Cala to {color} mode.' in model.user, agent
            for marker in ('You are Cala Bot,', 'Cala Skill (bot)'):
                assert marker in model.instructions and marker not in model.user, (agent, marker)
            # Saved Codex threads retain their initial developer instructions.
            # On resume, the latest window state must still reach the model.
            assert f'"theme":"{previous}"' in model.requests[0], (agent, previous)
            assert any('Cala Skill (bot)' in r and 'call_cli_'+color in r and cli_field in r and 'git version ' in r for r in model.requests), agent
            assert any(action_id in r and 'applied' in r and color in r for r in model.requests), agent
        print(f'PASS {agent} · injected Skill and CLI, tool discovery, receipt, resume on another window', flush=True)
        if agent == 'codex':
            model.color = None
            codex_window(api, topic['id'], model)
    finally:
        core.terminate()
        core.wait(timeout=10)
        model.shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('agents', nargs='+', choices=AGENTS)
    for name in parser.parse_args().agents:
        with tempfile.TemporaryDirectory(prefix='cala-native-') as tmp, http.server.ThreadingHTTPServer(('127.0.0.1', 0), Model) as server:
            exercise(name, Path(tmp).resolve(), server)
