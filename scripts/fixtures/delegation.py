"""Simulate an orchestrator invoking the configured stdio MCP tool."""
import json
import subprocess
import os

def check_driver(servers):
    expected = os.getenv('CALA_TEST_DRIVER')
    if not expected:
        return
    driver = servers['cua-driver']
    assert driver == {'command': expected, 'args': ['mcp']}
    request = {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list', 'params': {}}
    output = subprocess.check_output([driver['command'], *driver['args']],
                                     input=json.dumps(request) + '\n', text=True, timeout=5)
    assert json.loads(output)['result']['tools'][0]['name'] == 'list_apps'


def exercise(server, approval=False, preview_url=None, race=False):
    with subprocess.Popen([server['command'], *server['args']], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as peer:
        sequence = 0
        def rpc(method, params):
            nonlocal sequence
            sequence += 1
            peer.stdin.write(json.dumps(dict(jsonrpc='2.0', id=sequence, method=method, params=params))+'\n')
            peer.stdin.flush()
            response = json.loads(peer.stdout.readline())
            assert response['id'] == sequence, response
            return response['result']

        def assign(tool, key, text, **target):
            args = dict(request_id=key, instructions=text)
            args.update(target)
            result = rpc('tools/call', dict(name=tool, arguments=args))
            assert not result.get('isError'), result
            return json.loads(result['content'][0]['text'])

        try:
            assert 'tools' in rpc('initialize', dict(protocolVersion='2025-06-18'))['capabilities']
            schemas = {tool['name']: tool['inputSchema'] for tool in rpc('tools/list', {})['tools']}
            assert 'read_session_history' in schemas
            page=rpc('tools/call',{'name':'read_session_history','arguments':{'limit':1}})
            assert json.loads(page['content'][0]['text'])['entries'][0]['role']=='user'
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
            assert set(schemas) == {'create_task','rework_task','race_workers','choose_race','read_session_history','open_file','browser_open','browser_snapshot','browser_click','browser_fill','browser_screenshot'}
            assert 'task_id' not in schemas['create_task']['properties']
            assert 'task_id' in schemas['rework_task']['required']
            base = dict(request_id='invalid', instructions='Revise')
            for tool, args in [('rework_task', base), ('rework_task', dict(base, task_id=None)),
                               ('rework_task', dict(base, task_id='')), ('create_task', dict(base, task_id='child'))]:
                assert rpc('tools/call', dict(name=tool, arguments=args))['isError']
            if race:
                entries = assign('race_workers', 'race', 'Write fixture marker',
                                 agents=[{'agent':'codex', 'model':'fixture-worker'}] * 2)
                assert len(entries['entries']) == 2
                winner = entries['entries'][1]['id']
                selected = rpc('tools/call', dict(name='choose_race', arguments={
                    'race_id': entries['race_id'], 'task_id': winner}))
                assert json.loads(selected['content'][0]['text'])['decision'] == winner
                assert open('worker-marker').read() == 'initial'
                return
            if approval:
                assign('create_task', 'approval', 'approve')
                return
            first = assign('create_task', 'write', 'Write fixture marker')
            assert first['status'] == 'completed'
            assert 'Worker wrote marker' in first['result']['summary']
            assert assign('create_task', 'write', 'Write fixture marker') == first
            revised = assign('rework_task', 'revise', 'Revise fixture marker', task_id=first['task_id'])
            assert revised['task_id'] == first['task_id'] and revised['session_id'] == first['session_id']
            assert revised['result']['summary'] == 'Marker revised'
            assert assign('rework_task', 'revise', 'Revise fixture marker', task_id=first['task_id']) == revised
            other = assign('create_task', 'inspect', 'Inspect fixture marker')
            assert other['task_id'] != first['task_id'] and other['result']['summary'] == 'Verified marker'
        finally:
            peer.stdin.close()


def radar_decision(prompt, model, provider):
    assert model == 'radar-'+provider, (model, provider)
    context = json.loads(prompt.split('\n\n', 1)[1])
    text = context['report']
    if trace := os.getenv('CALA_TEST_RADAR_TRACE'):
        with open(trace, 'a') as calls:
            print(json.dumps({'report':text,'count':len(context['existing'])}), file=calls)
    title = 'Export as PDF' if 'PDF' in text else 'Login fails'
    if '闪退' in text:
        title = '保存草稿后闪退'
    match = next((f for f in context['existing'] if f['title'] == title), None)
    if text == 'Thanks!':
        return '{"action":"ignore"}'
    if match:
        return json.dumps({'action':'match','finding_id':match['id']})
    return json.dumps({'action':'new','kind':'request' if 'PDF' in text else 'issue',
                       'title':'Cannot log in again' if text=='Historical login regression' else text if '闪退' in text else title})
