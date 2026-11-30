"""Simulate an orchestrator invoking the configured stdio MCP tool."""
import json
import subprocess

def exercise(server, approval=False):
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
            assert not result['isError'], result
            return json.loads(result['content'][0]['text'])

        try:
            assert 'tools' in rpc('initialize', dict(protocolVersion='2025-06-18'))['capabilities']
            schemas = {tool['name']: tool['inputSchema'] for tool in rpc('tools/list', {})['tools']}
            assert set(schemas) == {'create_task', 'rework_task'}
            assert 'task_id' not in schemas['create_task']['properties']
            assert 'task_id' in schemas['rework_task']['required']
            base = dict(request_id='invalid', instructions='Revise')
            for tool, args in [('rework_task', base), ('rework_task', dict(base, task_id=None)),
                               ('rework_task', dict(base, task_id='')), ('create_task', dict(base, task_id='child'))]:
                assert rpc('tools/call', dict(name=tool, arguments=args))['isError']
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
    title = 'Export as PDF' if 'PDF' in text else 'Login fails'
    match = next((f for f in context['existing'] if f['title'] == title), None)
    if text == 'Thanks!':
        return '{"action":"ignore"}'
    if match:
        return json.dumps({'action':'match','finding_id':match['id']})
    return json.dumps({'action':'new','kind':'request' if 'PDF' in text else 'issue','title':title})
