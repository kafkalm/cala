#!/usr/bin/env python3
"""Deterministic peers for Claude stream-json and ACP v1; no models invoked."""
import json
import os
import sys
import threading
import uuid
import time

sys.dont_write_bytecode = True
from delegation import check_driver, exercise, radar_decision
server=None
agy=os.path.basename(sys.argv[0])=='agy'
args=sys.argv[1:]
model=None
if '--model' in args:
    i=args.index('--model')
    model=args[i+1]
    del args[i:i+2]
claude='--input-format' in args
def fixture_account():
    path=os.environ.get('CALA_TEST_CLAUDE_IDENTITY')
    if not path:return {}
    with open(path) as f:email=f.read().strip()
    return {'account':{'subscriptionType':'Claude Max','email':email,'organization':'test-team','apiProvider':'firstParty'}}

if claude and '--strict-mcp-config' in args and '--input-format' in args and os.environ.get('CALA_TEST_CLAUDE_IDENTITY'):
    req=json.loads(input())
    assert req['request']['subtype']=='initialize'
    print(json.dumps({'type':'control_response','response':{'subtype':'success','request_id':req['request_id'],'response':fixture_account()}}),flush=True)
    sys.exit()
if claude and args == ['--print','--input-format','stream-json','--output-format','stream-json','--verbose']:
    req=json.loads(input())
    assert req['request']['subtype']=='initialize'
    print(json.dumps({'type':'control_response','response':{'subtype':'success','request_id':req['request_id'],'response':{'models':[{'value':'fixture-claude','displayName':'Fixture Claude'}]}}}),flush=True)
    sys.exit()
if claude:
    if model == 'fixture/router':
        assert os.environ['ANTHROPIC_BASE_URL'] == 'https://openrouter.ai/api'
        assert os.environ['ANTHROPIC_AUTH_TOKEN'] == 'fixture-router-secret'
        assert os.environ['ANTHROPIC_API_KEY'] == ''
    servers=json.loads(args[args.index("--mcp-config")+1])["mcpServers"] if "--mcp-config" in args else {}
    check_driver(servers)
    server=servers.get("cala")
    assert args[args.index('--permission-mode')+1] in ('default','auto','bypassPermissions')
    assert '--permission-prompt-tool' in args and 'stdio' in args
    session=next(a.split('=',1)[1] for a in args if a.startswith(('--session-id=','--resume=')))
else:
    assert args in (['acp'],['acp','--dangerously-skip-permissions'],['--experimental-acp','--approval-mode','default'],['--experimental-acp','--approval-mode','yolo'])
    if agy: assert args in (['acp'],['acp','--dangerously-skip-permissions'])
    elif args==['acp']: assert json.loads(os.environ['OPENCODE_CONFIG_CONTENT'])['permission'] in ('ask','allow')
    session=None
writer=threading.Lock()
active=None
waiting={}

def send(frame):
    if not claude:frame['jsonrpc']='2.0'
    with writer: print(json.dumps(frame),flush=True)

def reply(req,result):
    if claude:send({'type':'control_response','response':{'subtype':'success','request_id':req['request_id'],'response':result}})
    else:send({'id':req['id'],'result':result})

def finish(failed=False,cancel=False,text='Completed fixture',context=False):
    global active
    turn=active
    if turn is None:return
    active=None
    waiting.clear()
    if claude:
        usage={'model':'context-model','usage':{'input_tokens':90,'cache_creation_input_tokens':30,'cache_read_input_tokens':110,'output_tokens':20}} if context else {}
        send({'type':'assistant','session_id':session,'parent_tool_use_id':None,'message':{'content':[{'type':'text','text':text}],**usage}})
        send({'type':'result','session_id':session,'subtype':'error_during_execution' if failed or cancel else 'success','is_error':failed or cancel,'result':text,**({'modelUsage':{'context-model':{'contextWindow':8192}},'usage':{'input_tokens':230,'output_tokens':20},'duration_ms':9000,'duration_api_ms':500} if context else {})})
    else:
        if context:time.sleep(.025)
        if context:send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'usage_update','used':230,'size':8192}}})
        send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':text}}}})
        if failed:send({'id':turn,'error':{'code':-32000,'message':'Fixture model failure'}})
        else:send({'id':turn,'result':{'stopReason':'cancelled' if cancel else 'end_turn',**({'usage':{'outputTokens':21,'inputTokens':230}} if context else {})}})

def later(turn):
    time.sleep(.25)
    if active==turn:finish()

for line in sys.stdin:
    req=json.loads(line)
    method=req.get('method') if not claude else req.get('request',{}).get('subtype')
    if method=='initialize':
        if claude:reply(req,{'commands':[{'name':'compact'}],**fixture_account()})
        else:
            assert req['params']['protocolVersion']==1
            reply(req,{'protocolVersion':1,'agentCapabilities':{'promptCapabilities':{'image':args==['acp']},'sessionCapabilities':{'resume':{}} if agy else {},'loadSession':not agy and os.environ.get('CALA_TEST_NO_LOAD')!='1'},'authMethods':[]})
    elif method in ('session/new','session/load','session/resume'):
        if agy: assert method!='session/load'
        server=next(iter(req['params']['mcpServers']),None)
        session=req['params'].get('sessionId',str(uuid.uuid4()))
        if method=='session/load':
            for _ in range(300):
                send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'already in history'}}}})
        reply(req,{'sessionId':session,'configOptions':[{'category':'thought_level','type':'select','currentValue':'deep'}]})
        if agy:
            send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'available_commands_update','availableCommands':[{'name':'compact','description':'Compact context'}]}}})
    elif method=='session/set_model':
        assert req['params']['sessionId']==session
        model=req['params']['modelId']
        reply(req,{})
    elif (claude and req.get('type')=='user') or method=='session/prompt':
        prompt=req['message']['content'] if claude else req['params']['prompt'][0]['text']
        if claude and isinstance(prompt,list):
            blocks=prompt
            prompt=blocks[0]['text']
        else:
            blocks=[] if claude else req['params']['prompt']
        if claude and model=='fixture-claude':
            send({'type':'system','subtype':'init','session_id':session,'model':model,'effort':'high'})
            send({'type':'system','subtype':'init','session_id':session,'parent_tool_use_id':'child','effort':'low'})
        if prompt.startswith('fixture-media'):
            if claude:assert blocks[1]['source']=={'type':'base64','media_type':'image/png','data':'dGVzdA=='}
            elif args==['acp']:assert blocks[1]=={'type':'image','mimeType':'image/png','data':'dGVzdA=='}
            else:assert len(blocks)==1
            with open(prompt.split('Cala attachment: ')[1].strip(),'rb') as handle:assert handle.read()==b'test'
        active=str(uuid.uuid4()) if claude else req['id']
        if claude:assert req['session_id']==session
        else:assert req['params']['sessionId']==session
        if prompt=='/compact':
            assert claude or agy
            if claude:
                send({'type':'system','subtype':'compact_boundary','session_id':session,'compact_metadata':{'trigger':'manual'}})
            finish(text='Compacted')
            continue
        if prompt=='context sample':
            finish(context=True)
            continue
        if prompt.startswith('Triage product feedback'):
            assert not server
            finish(text=radar_decision(prompt,model,'claude' if claude else ('opencode' if args==['acp'] else 'gemini')))
            continue
        if 'fixture-delegation' in prompt and prompt.startswith('Act as commander'):
            assert model=='fixture-lead'
            exercise(server)
            finish(text='Verified by commander')
            continue
        if prompt.endswith('Current request:\nreview handoff fixture'):
            assert '"text":"approve"' in prompt and 'read_session_history' in prompt
            assert '--resume=' not in ' '.join(args)
        if claude and prompt=='quota-fixture':
            send({'type':'rate_limit_event','session_id':session,'rate_limit_info':{'status':'allowed_warning','rateLimitType':'five_hour','utilization':0.75,'resetsAt':int(time.time())+600}})
        if prompt=='crash':sys.exit(7)
        if prompt=='failed':finish(failed=True)
        elif prompt in ('approve','question'):
            rid='permission-1'
            waiting[rid]=prompt
            if claude:
                tool='AskUserQuestion' if prompt=='question' else 'Bash'
                inp={'questions':[{'question':'Which option?','header':'Choice','multiSelect':False,'options':[{'label':'A','description':'First'}]}]} if prompt=='question' else {'command':'echo test'}
                send({'type':'control_request','request_id':rid,'request':{'subtype':'can_use_tool','tool_name':tool,'input':inp,'tool_use_id':'call-1'}})
            else:
                send({'id':rid,'method':'session/request_permission','params':{'sessionId':session,'toolCall':{'toolCallId':'call-1','title':'Run command','kind':'execute'},'options':[{'optionId':'allow','kind':'allow_once','name':'Allow once'},{'optionId':'deny','kind':'reject_once','name':'Deny'},{'optionId':'always','kind':'allow_always','name':'Always'}]}})
        elif prompt not in ('hold','slow'):
            threading.Thread(target=later,args=(active,),daemon=True).start()
    elif method in ('interrupt','session/cancel'):
        if claude:reply(req,{})
        finish(cancel=True)
    elif claude and req.get('type')=='control_response':
        result=req['response']['response']
        prompt=waiting.pop(req['response']['request_id'])
        if result['behavior']=='allow':
            if prompt=='question':assert result['updatedInput']['answers']=={'Which option?':'A'}
            else:assert result['updatedInput']=={'command':'echo test'}
        else:assert result['behavior']=='deny'
        finish(cancel=result.get('interrupt',False))
    elif not claude and 'result' in req and req['id'] in waiting:
        waiting.pop(req['id']);outcome=req['result']['outcome']
        assert outcome['outcome']=='cancelled' or outcome['optionId'] in ('allow','deny')
        finish(cancel=outcome['outcome']=='cancelled')
    else:raise AssertionError(req)
