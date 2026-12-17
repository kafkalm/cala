#!/usr/bin/env python3
"""Deterministic app-server peer; exercises both directions without calling a model."""
import json
import os
import sys
import threading
import time
import uuid
from pathlib import Path
sys.dont_write_bytecode = True
from delegation import exercise, radar_decision

if sys.argv[1:] == ['-c', 'cli_auth_credentials_store="file"', 'login']:
    (Path(os.environ['CODEX_HOME'])/'auth.json').write_text('{}')
    sys.exit(0)

if 'login' in sys.argv and 'status' in sys.argv:
    ready=not os.environ.get('CALA_TEST_ACCOUNT_ISOLATION') or (Path(os.environ.get('CODEX_HOME','/nonexistent'))/'auth.json').is_file()
    print('Logged in using ChatGPT' if ready else 'Not logged in',file=sys.stderr)
    sys.exit(0 if ready else 1)
args = ['app-server', '--listen', 'stdio://']
# Native subscription routing may override a user-configured API backend.
if 'model_provider="openai"' in sys.argv:
    at=sys.argv.index('model_provider="openai"');assert sys.argv[at-1]=='-c';del sys.argv[at-1:at+1]
if os.environ.get('CALA_TEST_ACCOUNT_ISOLATION'):
    assert not os.environ.get('CALA_CODEX_GATEWAY_URL') and not os.environ.get('CALA_MODEL_API_KEY')

if 'model_provider="cala_api"' in sys.argv:
    assert os.environ['CALA_MODEL_API_KEY'] == 'fixture-router-secret'
    assert 'model_providers.cala_api.base_url="https://openrouter.ai/api/v1"' in sys.argv
    assert 'model_providers.cala_api.env_key="CALA_MODEL_API_KEY"' in sys.argv
    assert 'model_providers.cala_api.wire_api="responses"' in sys.argv
    assert os.environ['CALA_MODEL_API_KEY'] not in str(sys.argv)
else:
    assert sys.argv[1:] in (args, args + ['-c', 'cli_auth_credentials_store="file"']), sys.argv
lock = threading.Lock()
model = None
thread = None
turn = None
prompt = ''
waiting = {}
turn_counter = 0

def send(value):
    with lock:
        print(json.dumps(value), flush=True)

def respond(req, result):
    send({'id': req['id'], 'result': result})

def event(method, params):
    send({'method': method, 'params': params})

def complete(turn_id, status='completed', text='Fixture completed'):
    global turn
    if turn != turn_id:
        return
    event('item/completed', {'threadId': thread, 'turnId': turn_id,
          'item': {'id': 'msg', 'type': 'agentMessage', 'text': text}})
    event('turn/completed', {'threadId': thread, 'turn': {'id':turn_id, 'status':status, 'items':[], 'error': None}})
    turn = None

def delayed(turn_id):
    time.sleep(.35)
    complete(turn_id)

for line in sys.stdin:
    req = json.loads(line)
    method = req.get('method')
    params = req.get('params', {})
    if method == 'initialize':
        assert params['clientInfo']['name'] == 'cala'
        respond(req, {'userAgent':'fixture-app-server'})
    elif method == 'account/read':
        respond(req,{'account':{'type':'chatgpt','planType':'plus'} if not os.environ.get('CALA_TEST_ACCOUNT_ISOLATION') or (Path(os.environ.get('CODEX_HOME','/nonexistent'))/'auth.json').is_file() else None})
    elif method == 'account/rateLimits/read':
        profile = Path(os.environ.get('CODEX_HOME','.'))/'fixture-used-percent'
        used = int(profile.read_text()) if profile.is_file() else 0
        snapshot={'limitId':'codex','limitName':'Codex','primary':{'usedPercent':used,'windowDurationMins':300,'resetsAt':1800000000}}
        respond(req,{'rateLimits':snapshot,'rateLimitsByLimitId':{'codex':snapshot}})
    elif method == 'model/list':
        more = not params.get('cursor')
        model = 'fixture-lead' if more else 'fixture-worker'
        item = {'model':model,'displayName':model}
        if more:
            if os.environ.get('CALA_TEST_CATALOG_LOG'):
                with open(os.environ['CALA_TEST_CATALOG_LOG'], 'a') as log:
                    print('model/list', file=log)
            item['supportedReasoningEfforts'] = [{'reasoningEffort':level} for level in ('low','medium','high','xhigh')]
        respond(req, {'data':[item], 'nextCursor':'second' if more else None})
    elif method == 'thread/sample':
        assert params['threadId'] == thread and params['disableMcp'] and params['expectedTurnId']
        respond(req, {'sourceTurnId':params['expectedTurnId'], 'text':'帮我检查这次提交的改动'})
    elif method == 'initialized':
        pass
    elif method in ('thread/start', 'thread/resume'):
        assert params['sandbox'] in ('read-only','workspace-write','danger-full-access')
        assert params['approvalPolicy'] == ('never' if params['sandbox']=='danger-full-access' else 'on-request')
        assert params['approvalsReviewer'] in ('user','auto_review')
        servers=params.get('config',{}).get('mcp_servers',{})
        assert set(servers) <= {'cala'}
        server=servers.get('cala')
        standalone = not server and params.get('ephemeral') and params['sandbox']=='read-only'
        model = params.get('model')
        thread = params.get('threadId', str(uuid.uuid4()))
        respond(req, {'thread': {'id': thread, 'turns':[]}, 'model':model, 'reasoningEffort':'xhigh', 'approvalPolicy':params['approvalPolicy'],
                      'approvalsReviewer':params['approvalsReviewer'], 'sandbox':{'type':{'read-only':'readOnly','workspace-write':'workspaceWrite','danger-full-access':'dangerFullAccess'}[params['sandbox']]}})
        event('fixture/runtime', {'pid':os.getpid(), 'resumed':method=='thread/resume'})
    elif method == 'thread/compact/start':
        assert params=={'threadId':thread} and turn is None
        compact_turn=str(uuid.uuid4())
        respond(req,{})
        event('turn/started',{'threadId':thread,'turn':{'id':compact_turn,'status':'inProgress'}})
        time.sleep(.5)
        failed=prompt=='fail compact'
        if not failed:
            event('item/completed',{'threadId':thread,'turnId':compact_turn,'item':{'id':'c','type':'contextCompaction'}})
        event('turn/completed',{'threadId':thread,'turn':{'id':compact_turn,'status':'failed' if failed else 'completed','error':{'message':'fixture failure'} if failed else None}})
    elif method == 'thread/inject_items':
        assert params['threadId']==thread
        if os.environ.get('CALA_TEST_ACCOUNT_HANDOFF'):
            assert any(item['role']=='user' and 'Check' in str(item) for item in params['items'])
        else:
            assert 'Completed fixture' in json.dumps(params['items'])
            assert any(item['role']=='assistant' for item in params['items'])
        respond(req,{})
        event('fixture/history_injected',{'threadId':thread})
    elif method == 'turn/start':
        assert params['threadId'] == thread
        prompt = params['input'][0]['text']
        turn_counter += 1
        turn = f'turn-{turn_counter}'
        respond(req, {'turn': {'id':turn, 'status':'inProgress', 'items':[]}})
        event('turn/started', {'threadId':thread, 'turn':{'id':turn,'status':'inProgress','items':[]}})
        if prompt == '检查断线重连后消息是否重复发送。':
            for item in [
                {'id':'progress','type':'agentMessage','text':'先检查重连逻辑，再运行相关测试。'},
                {'id':'read','type':'commandExecution','command':'rg reconnect src','aggregatedOutput':'src/session.ts:42: reconnect()','exitCode':0},
                {'id':'test','type':'commandExecution','command':'npm test -- reconnect','aggregatedOutput':'PASS reconnect','exitCode':0},
            ]:
                event('item/completed', {'threadId':thread,'turnId':turn,'item':item})
        if prompt.startswith('Cala host restarted.') and 'Original turn request:\nmulti' in prompt:
            assert 'Human response to item/commandExecution/requestApproval' in prompt
            assert 'Human response to item/fileChange/requestApproval' in prompt
            assert '"decision":"decline"' in prompt and '"decision":"accept"' in prompt
        if prompt.startswith('Cala host restarted.') and 'Original turn request:\nquestion' in prompt:
            assert 'Human response to item/tool/requestUserInput' in prompt and 'Blue' in prompt
        if prompt.startswith('Answer only the side question'):
            assert standalone
            data = json.loads(prompt.split('\n\n', 1)[1])
            assert data['main'][0]['role'] == 'user'
            if data['question'] == 'hold':
                continue
            if data['question'] == 'fail':
                complete(turn, 'failed')
            elif data['question'] == 'recall':
                assert data['main'][0]['text'] == 'hello'
                assert data['main'][-1]['text'] == 'hold'
                complete(turn, text=data['side'][-1][1])
            else:
                complete(turn, text='Side: '+data['question'])
            continue
        if prompt.startswith('Triage product feedback'):
            assert not server
            complete(turn,text=radar_decision(prompt,model,'codex'))
            continue
        if prompt=='fixture-reroute':
            event('model/rerouted',{'threadId':thread,'turnId':turn,'fromModel':model,'toModel':'fallback'})
            complete(turn)
            continue
        if prompt.startswith('fixture-attachment'):
            [_,image]=params['input']
            assert image['type']=='localImage'
            with open(image['path'],'rb') as handle:
                assert handle.read()==b'fixture-pixels'*15000
        if prompt.startswith('fixture-desktop-'):
            exercise(server, desktop=prompt)
            complete(turn, text='Desktop verified')
            continue
        if prompt.startswith('fixture-preview '):
            exercise(server, preview_url=prompt.split(' ',1)[1])
            complete(turn,text='Preview verified')
            continue
        if server and 'fixture-race-tool' in prompt:
            exercise(server, race=True)
            complete(turn,text='Race selected')
            continue
        if server and ('fixture-delegation' in prompt or 'fixture-managed-approval' in prompt):
            exercise(server, 'fixture-managed-approval' in prompt)
            complete(turn,text='Verified by commander')
            continue
        if prompt=='Write fixture marker':
            assert model=='fixture-worker' and server
            with open('worker-marker','w') as f:f.write('initial')
            complete(turn,text='Worker wrote marker')
            continue
        if prompt=='Revise fixture marker':
            assert turn_counter==2 and open('worker-marker').read()=='initial'
            with open('worker-marker','w') as f:f.write('done')
            complete(turn,text='Marker revised')
            continue
        if prompt=='Inspect fixture marker':
            assert turn_counter==1 and open('worker-marker').read()=='done'
            complete(turn,text='Verified marker')
            continue
        home = os.environ.get('CODEX_HOME')
        reset_file=os.path.join(home or '', 'fixture-reset')
        reset_time=int(open(reset_file).read()) if home and os.path.isfile(reset_file) else None
        if home and os.path.isfile(os.path.join(home,'fixture-limited')) and (reset_time is None or reset_time>time.time()):
            if reset_time:
                event('account/rateLimits/updated',{'rateLimits':{'limitId':'codex','primary':{'usedPercent':100,'resetsAt':reset_time}}})
            event('turn/completed',{'threadId':thread,'turn':{'id':turn,'status':'failed','items':[],'error':{'codexErrorInfo':'usageLimitExceeded','message':'fixture limit'}}})
            turn=None
            continue
        if prompt == 'context sample':
            time.sleep(.025)
            event('thread/tokenUsage/updated', {'threadId':thread,'turnId':turn,'tokenUsage':{'last':{'totalTokens':230,'outputTokens':21},'total':{'totalTokens':50000,'outputTokens':1042},'modelContextWindow':8192}})
        if prompt == 'crash':
            sys.exit(7)
        if prompt == 'malformed':
            print('not json', flush=True)
            continue
        if prompt in ('approve', 'file', 'question', 'secret', 'multi', 'permissions', 'resolved'):
            kinds = ['command','file'] if prompt == 'multi' else [prompt]
            for index,kind in enumerate(kinds):
                request_method = {'approve':'item/commandExecution/requestApproval','command':'item/commandExecution/requestApproval','file':'item/fileChange/requestApproval','secret':'item/tool/requestUserInput','question':'item/tool/requestUserInput','permissions':'item/permissions/requestApproval','resolved':'item/commandExecution/requestApproval'}[kind]
                rid = 901 if kind in ('approve','command') else 'request-'+kind
                details = {'threadId':thread,'turnId':turn,'itemId':'item-'+kind, 'startedAtMs':0}
                if kind in ('question','secret'):
                    details['questions'] = [{'id':'choice','header':'Choose','question':'Which option?','options':None,'isOther':True,'isSecret':kind=='secret'}]
                elif kind == 'permissions':
                    details.update(permissions={'network':{'enabled':True}},cwd=os.getcwd())
                elif kind == 'file':
                    details['reason']='Apply fixture patch'
                else:
                    details.update(command='echo fixture', cwd=os.getcwd(), reason='Fixture approval')
                waiting[rid] = (turn, kind)
                send({'id':rid,'method':request_method,'params':details})
                if kind=='resolved':
                    waiting.pop(rid)
                    event('serverRequest/resolved',{'threadId':thread,'requestId':rid})
        elif prompt == 'unsupported':
            waiting['unsupported'] = (turn,'unsupported')
            send({'id':'unsupported','method':'item/unsupported/request','params':{'threadId':thread,'turnId':turn}})
        elif prompt == 'wrong-thread':
            event('turn/completed', {'threadId':'child-thread','turn':{'id':turn,'status':'completed','items':[]}})
        elif prompt == 'failed':
            complete(turn,'failed')
        elif prompt not in ('hold','slow','reject-steer'):
            threading.Thread(target=delayed,args=(turn,),daemon=True).start()
    elif method == 'turn/steer':
        if not turn or params['expectedTurnId'] != turn or prompt == 'reject-steer':
            send({'id':req['id'],'error':{'code':-32602,'message':'Turn no longer accepts steering'}})
            continue
        assert params['threadId'] == thread
        respond(req, {'turnId':turn})
        complete(turn,text='Steered: '+params['input'][0]['text'])
    elif method == 'turn/interrupt':
        assert params['turnId'] == turn
        respond(req,{})
        waiting.clear()
        complete(turn,'interrupted')
    elif method is None and req.get('id') in waiting:
        turn_id, kind = waiting.pop(req['id'])
        if kind == 'unsupported':
            assert req['error']['code'] == -32601
        elif kind == 'permissions':
            assert req['result']['scope'] in ('turn','session')
            assert req['result']['permissions'] in ({},{'network':{'enabled':True}})
        elif kind in ('question','secret'):
            assert req['result']['answers']['choice']['answers']
        else:
            assert req['result']['decision'] in ('accept','acceptForSession','decline','cancel')
            if req['result']['decision'] == 'cancel':
                waiting.clear()
                complete(turn_id,'interrupted')
                continue
        if kind!='secret':event('fixture/response', {'threadId':thread,'turnId':turn_id,'response':req})
        if not waiting:
            complete(turn_id,text='Answered '+kind)
    else:
        raise AssertionError(req)
