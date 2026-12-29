"""Protocol fixtures call the real injected CLI. Preview actions use the supplied MCP transport."""
from contextlib import contextmanager, ExitStack
import json
import urllib.request
import subprocess
import shutil
import os



def cli(*args, body=None, reject=False):
    result = subprocess.run(['cala', '--json', *args], input=json.dumps(body) if body is not None else '',
                            text=True, capture_output=True, timeout=20)
    assert (result.returncode != 0) == reject, (args, result.stdout, result.stderr)
    if reject:
        return result.stderr
    return json.loads(result.stdout)


def verify_session():
    # Run from the native peer's cwd without passing any URL, key or executable.
    from concurrent.futures import ThreadPoolExecutor
    from pathlib import Path
    ctx = cli('context')
    assert ctx['role'] == 'task' and ctx['session_id']
    assert 'CALA_TOKEN' not in os.environ and 'CALA_URL' not in os.environ
    assert os.path.samefile(os.environ['CALA_CLI_TEST_BINARY'], shutil.which('cala'))
    assert cli('task','get')['id'] == ctx['task_id']
    assert cli('session','get',ctx['session_id'])['id'] == ctx['task_id']
    assert any(t['id']==ctx['task_id'] for t in cli('task','list'))
    assert 'requests' in cli('task','requests')
    assert cli('task','read','--last')['status']=='running'
    assert '403' in cli('task','respond',ctx['task_id'],'r','{}',reject=True)
    assert cli('connector','status','slack','default')['configured'] is False
    assert '403' in cli('api','PUT','/v1/connectors/slack/setup','{}',reject=True)
    assert '403' in cli('api','POST','/v1/tasks/'+ctx['task_id']+'/dispatches','{}',reject=True)
    assert '403' in cli('api','GET','/v1/snapshot',reject=True)
    assert '404' in cli('task','read','foreign-task',reject=True)
    with ThreadPoolExecutor(4) as threads:
        pages = list(threads.map(lambda _:cli('task','read','--limit','1'),range(4)))
        assert all(p['entries'][0]['text']=='fixture-cli-session' for p in pages)
    with Path(os.environ['CALA_CLI_TEST_TRACE']).open('a') as f:
        print(json.dumps(dict(**ctx, pid=os.getpid(), directory=str(Path(os.environ['CALA_CLI_DIR']).resolve()))), file=f)
    return 'CLI verified'


def check_skill(text):
    role = os.getenv('CALA_ROLE')
    if not role:
        assert 'Cala Skill' not in text
        return
    assert f'Cala Skill ({role})' in text and 'cala skill' in text, text
    if role == 'commander':
        assert 'cala task dispatch' in text and 'cala race choose' in text
    if role == 'bot':
        assert 'cala bot attention' in text
    else:
        assert 'cala task read' in text


@contextmanager
def mcp(server):
    with ExitStack() as stack:
        if 'url' in server:
            headers = server.get('http_headers') or server['headers']
            if isinstance(headers, list):
                headers = {h['name']: h['value'] for h in headers}
            assert server['url'].startswith('http://127.0.0.1:') and 'command' not in server
            def send(frame):
                req = urllib.request.Request(server['url'], json.dumps(frame).encode(), {
                    **headers, 'Content-Type': 'application/json', 'Accept': 'application/json, text/event-stream'})
                with urllib.request.urlopen(req, timeout=15) as response:
                    return json.load(response)
        else:
            assert os.path.basename(server['command']) == 'cala-mcp'
            peer = stack.enter_context(subprocess.Popen([server['command'], *server['args']],
                                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True))
            stack.callback(peer.stdin.close)
            def send(frame):
                print(json.dumps(frame), file=peer.stdin, flush=True)
                return json.loads(peer.stdout.readline())

        sequence = 0
        def rpc(method, params, error=False):
            nonlocal sequence
            sequence += 1
            response = send(dict(jsonrpc='2.0', id=sequence, method=method, params=params))
            assert response['id'] == sequence, response
            return response['error' if error else 'result']
        yield rpc


def exercise(server, approval=False, preview_url=None, race=False, desktop=None):
    with mcp(server) as rpc:
        assert 'tools' in rpc('initialize', dict(protocolVersion='2025-06-18'))['capabilities']
        schemas = {tool['name']: tool['inputSchema'] for tool in rpc('tools/list', {})['tools']}
        if desktop:
            assert 'create_task' not in schemas and 'browser_open' in schemas
            names = {name for name in schemas if name.startswith('desktop_')}
            if desktop == 'fixture-desktop-absent':
                assert not names
                return
            assert names == {'desktop_list_apps', 'desktop_browser_open'}
            assert schemas['desktop_list_apps']['properties']['app']['type'] == 'string'

            def apps(app):
                return rpc('tools/call', {'name': 'desktop_list_apps', 'arguments': {'app': app}})

            unknown = rpc('tools/call', {'name': 'desktop_missing', 'arguments': {}})
            assert unknown['isError'] and 'Unknown desktop tool' in unknown['content'][0]['text']
            assert apps('denied')['isError']
            result = apps('Cala')
            assert result['structuredContent'] == {'app': 'Cala'}
            assert result['content'] == [{'type':'image', 'mimeType':'image/png', 'data':'dGVzdA=='}]
            assert apps('exit')['isError']
            assert 'browser_open' in {t['name'] for t in rpc('tools/list', {})['tools']}
            assert apps('retry')['structuredContent']['app'] == 'retry'
            assert 'desktop_list_apps' in {t['name'] for t in rpc('tools/list', {})['tools']}
            return
        preview={'open_file','browser_open','browser_snapshot','browser_click','browser_fill','browser_screenshot'}
        assert {k for k in schemas if not k.startswith('desktop_')}==preview
        for old in ('read_session_history','create_task','rework_task','race_workers','choose_race','cala'):
            assert rpc('tools/call', dict(name=old, arguments={}), error=True)['code'] == -32601
        ctx = cli('context')
        assert ctx['role'] == ('task' if preview_url else 'commander'), ctx
        assert ctx['task_id'] and ctx['topic_id'] and ctx['space_id'] and ctx['project_id']
        assert 'cala task dispatch' in cli('skill')['content']
        assert cli('task','read','--limit','1')['entries'][0]['role'] == 'user'
        assert '404' in cli('task','read','another-task',reject=True)
        if preview_url:
            assert 'create_task' not in schemas and 'rework_task' not in schemas
            def call(tool, **args):
                result=rpc('tools/call', dict(name=tool, arguments=args))
                assert not result.get('isError'), result
                return result['content'][0]
            call('open_file',path='docs/plan.md')
            call('browser_open',url=preview_url)
            call('browser_fill',role='textbox',name='Title',value='Cala')
            call('browser_click',role='button',name='Save')
            assert 'Saved Cala' in call('browser_snapshot')['text']
            assert call('browser_screenshot')['type']=='image'
            return
        assert '403' in cli('task','dispatch','--commander','another-task','No',reject=True)
        if race:
            assert '403' in cli('race','get','foreign-race',reject=True)
            command = ['race','start','--request','race','--agent','codex:fixture-worker',
                       '--agent','codex:fixture-worker','--wait','Write fixture marker']
            entries = cli(*command)
            assert len(entries['entries']) == 2
            race_id = entries['race_id']
            assert cli('race','get',race_id) == entries
            assert cli(*command) == entries
            assert 'already used' in cli(*command[:-1], 'Different prompt', reject=True)
            changed = command.copy()
            changed[5] = 'codex:different-model'
            assert 'already used' in cli(*changed, reject=True)
            changed[5] = 'codex'
            assert 'already used' in cli(*changed, reject=True)
            winner = entries['entries'][1]['id']
            assert cli('race','choose',race_id,winner)['decision'] == winner
            assert cli('race','get',race_id,'--wait')['decision'] == winner
            assert open('worker-marker').read() == 'initial'
            return
        if approval:
            cli('task','dispatch','--request','approval','--wait','approve')
            return
        command = ['task','dispatch','--request','write','Write fixture marker']
        receipt = cli(*command)
        first = cli('task','result','write','--wait')
        assert first['status'] == 'completed' and first['task_id'] == receipt['task_id']
        assert 'Worker wrote marker' in first['result']['summary']
        assert cli(*command,'--wait') == first
        assert 'already used' in cli(*command[:-1],'Different assignment',reject=True)
        rework = ['task','rework',first['task_id'],'--request','revise','--wait','Revise fixture marker']
        revised = cli(*rework)
        assert revised['task_id'] == first['task_id'] and revised['session_id'] == first['session_id']
        assert revised['result']['summary'] == 'Marker revised'
        assert cli(*rework) == revised
        other = cli('task','dispatch','--request','inspect','--wait','Inspect fixture marker')
        assert other['task_id'] != first['task_id'] and other['result']['summary'] == 'Verified marker'


def radar_decision(prompt, context, model, provider):
    from pathlib import Path
    import time
    assert model == 'radar-'+provider, (model, provider)
    assert 'report' not in context and 'reports' not in context
    reports = json.loads(prompt)
    assert reports
    assert [r['id'] for r in reports] == list(range(1, len(reports)+1))
    assert all(set(r)=={'id','text'} and len(r['text'])<=12000 for r in reports)
    texts = [r['text'] for r in reports]
    trace = os.getenv('CALA_TEST_RADAR_TRACE')
    if trace:
        with open(trace, 'a') as calls:
            print(json.dumps({'reports':texts,'count':len(context['existing']),'pid':os.getpid()}), file=calls)
    if 'broken output' in texts and len(texts) > 1:
        return '[truncated'
    if 'disconnect' in texts and len(texts) > 1:
        raise SystemExit(1)
    if texts[0].startswith(('Distinct issue ', 'Freeze ', 'Unresponsive ')):
        time.sleep(1.8)  # Cross a queue tick.
    groups = {}
    for report in reports:
        text = report['text']
        if text == 'hold analysis':
            while not Path(trace + '.release').exists():
                time.sleep(.05)
            text = 'Thanks!'
        if text == 'incomplete' and not Path(trace + '.retry').exists():
            continue
        title = 'Export as PDF' if 'PDF' in text else 'Login fails'
        if '闪退' in text:
            title = '保存草稿后闪退'
        if text.startswith(('Distinct issue ', 'Freeze ', 'Unresponsive ')):
            title = text
        equivalent = title.replace('Unresponsive ', 'Freeze ')
        if equivalent in texts:
            title = equivalent
        match = next((f for f in context['existing'] if f['title'] == equivalent), None)
        if text.startswith('Thanks!'):
            decision = {'action':'ignore'}
        elif match:
            decision = {'action':'match','finding_id':match['id']}
        else:
            decision = {'action':'new','kind':'request' if 'PDF' in text else 'issue',
                        'title':'Cannot log in again' if text=='Historical login regression' else text if '闪退' in text else title}
        group = groups.setdefault(json.dumps(decision), dict(decision, ids=[]))
        group['ids'].append(report['id'])
    return json.dumps(list(reversed(groups.values())))
