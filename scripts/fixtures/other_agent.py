#!/usr/bin/env python3
"""Deterministic peers for Claude stream-json and ACP v1; no models invoked."""
import json
import os
import sys
import threading
import uuid
import time
from pathlib import Path

sys.dont_write_bytecode = True
from delegation import mcp, check_skill, cli, exercise, radar_decision
guide = ''
dsh_file = None
server=None
agent=os.path.basename(sys.argv[0])
agy=agent=='agy'
from acp_clients import CLIENTS, MODES, check_mode, launch_args
new_acp=agent in ('pi','dsh',*CLIENTS)
args=sys.argv[1:]
if args[:2]==['-p','/usage']:
    assert '--no-session-persistence' in args and '--verbose' in args and '--strict-mcp-config' in args
    usage=Path(os.environ.get('CLAUDE_CONFIG_DIR','/nonexistent'))/'fixture-usage.json'
    if not usage.is_file():sys.exit(1)
    print(usage.read_text());sys.exit()
if args==['auth','login']:
    folder=Path(os.environ['CLAUDE_CONFIG_DIR']);folder.mkdir(parents=True,exist_ok=True);(folder/'fixture-auth').write_text('signed in');sys.exit(0)
if args==['auth','status']:
    ready=not os.environ.get('CALA_TEST_ACCOUNT_ISOLATION') or (Path(os.environ.get('CLAUDE_CONFIG_DIR','/nonexistent'))/'fixture-auth').is_file()
    print(json.dumps({'loggedIn':ready,'authMethod':'claude.ai' if ready else 'none'}));sys.exit(0 if ready else 1)
model=None
if '--model' in args:
    i=args.index('--model')
    model=args[i+1]
    del args[i:i+2]
claude='--input-format' in args
if claude and args == ['--print','--input-format','stream-json','--output-format','stream-json','--verbose']:
    req=json.loads(input())
    assert req['request']['subtype']=='initialize'
    print(json.dumps({'type':'control_response','response':{'subtype':'success','request_id':req['request_id'],'response':{'models':[{'value':m,'displayName':m} for m in ['fixture-claude','fixture-lead','fixture-worker']]}}}),flush=True)
    sys.exit()
if claude:
    if model == 'fixture/router':
        assert os.environ['ANTHROPIC_BASE_URL'] == 'https://openrouter.ai/api'
        assert os.environ['ANTHROPIC_AUTH_TOKEN'] == 'fixture-router-secret'
        assert os.environ['ANTHROPIC_API_KEY'] == ''
    servers=json.loads(args[args.index("--mcp-config")+1])["mcpServers"] if "--mcp-config" in args else {}
    assert set(servers) <= {'cala','cala_ui'}
    assert all(s['type']=='http' and isinstance(s['headers'],dict) for s in servers.values())
    guide = args[args.index('--append-system-prompt')+1] if '--append-system-prompt' in args else ''
    if '--append-system-prompt-file' in args:
        guide = Path(args[args.index('--append-system-prompt-file')+1]).read_text()
    check_skill(guide)
    server=servers.get("cala")
    frontend=servers.get("cala_ui")
    if frontend:
        assert os.getenv('CALA_ROLE') == 'bot' and set(servers)=={'cala_ui'}
        assert 'mcp__cala_ui__*' in args and '--strict-mcp-config' in args
    assert args[args.index('--permission-mode')+1] in ('default','auto','bypassPermissions')
    assert '--permission-prompt-tool' in args and 'stdio' in args
    session=next(a.split('=',1)[1] for a in args if a.startswith(('--session-id=','--resume=')))
    names=[a.split('=',1)[1] for a in args if a.startswith('--name=')]
    if server and '--session-id='+session in args:
        assert len(names)==1 and ' · ' in names[0]
    else:
        assert not names
else:
    if agent == 'dsh' and '--patch' in args:
        assert args[2] == '--patch'
        dsh_file = Path(args[3]).with_name('instructions.txt')
        args = args[:2]
    if agent in CLIENTS:
        assert args==CLIENTS[agent] or any(args==launch_args(agent,m) for m in ('ask_for_approval','approve_for_me','full_access'))
    elif new_acp: assert args == ([] if agent=='pi' else ['--profile','acp'])
    elif agy and '--test-flag' in args:
        assert args==['acp','--test-flag','two words','$HOME'] and os.environ['TEST_LAUNCH_VALUE']=='test private value'
    elif agy: assert args in (['acp'],['acp','--dangerously-skip-permissions'])
    else:
        assert args==['acp']
        permission=json.loads(os.environ['OPENCODE_CONFIG_CONTENT'])['permission']
        if os.getenv('CALA_ROLE') == 'bot':
            assert permission['bash'] == {'*':'deny','cala':'allow','cala *':'allow'}
        else:assert permission in ('ask','allow')
    session=None
writer=threading.Lock()
active=None
waiting={}

def send(frame):
    if not claude:frame['jsonrpc']='2.0'
    with writer: print(json.dumps(frame),flush=True)

agy_mode='default'
def agy_config():
    return [{'category':'thought_level','type':'select','currentValue':'deep'}, {'id':'mode','category':'mode','type':'select','currentValue':agy_mode,
             'options':[{'value':name,'name':name} for name in ('default','auto')]}]

def acp_config():
    options = [{'id':'model','category':'model','type':'select','currentValue':model or 'fixture-a','options':[{'group':'fixture','name':'Fixture','options':[{'value':'fixture-a','name':'A'},{'value':'fixture-b','name':'B'}]}]},{'id':'reasoning','category':'thought_level','type':'select','currentValue':'deep','options':[{'value':'deep','name':'Deep'}]}]
    if agent=='traecli':
        options[1]['id']='reasoning_effort'
        options[1].pop('category')
    if agent in ('kimi','traecli','minimax'):
        options.append({'id':'permissionMode' if agent=='minimax' else 'mode','type':'select',
                        'currentValue':selected,'options':[{'value':v,'name':v} for v in MODES[agent]]})
    return options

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

hold_compact=False

def later(turn):
    time.sleep(.25)
    if active==turn:finish()

for line in sys.stdin:
    req=json.loads(line)
    method=req.get('method') if not claude else req.get('request',{}).get('subtype')
    if method=='initialize':
        if claude:reply(req,{'commands':[{'name':'compact'}]})
        else:
            assert req['params']['protocolVersion']==1
            reply(req,{'protocolVersion':1,'agentCapabilities':{'mcpCapabilities':{'http':agy},'_meta':{'antigravity':{'systemPrompt':{'append':True}}},'promptCapabilities':{'image':args==['acp'] or new_acp},'sessionCapabilities':{'resume':{},'close':{}} if agy or new_acp else {},'loadSession':not (agy or new_acp) and os.environ.get('CALA_TEST_NO_LOAD')!='1'},'authMethods':[]})
    elif method=='session/close':
        assert req['params']['sessionId']==session and active is None
        reply(req,{})
    elif method in ('session/new','session/load','session/resume'):
        if agy or new_acp: assert method!='session/load'
        if agy:
            guide=req['params'].get('_meta',{}).get('antigravity',{}).get('systemPrompt',{}).get('append','')
        elif agent=='pi' and 'PI_CODING_AGENT_DIR' in os.environ:
            guide=(Path(os.environ['PI_CODING_AGENT_DIR'])/'AGENTS.override.md').read_text()
        elif not new_acp:
            if 'OPENCODE_CONFIG_DIR' in os.environ:
                guide=(Path(os.environ['OPENCODE_CONFIG_DIR'])/'AGENTS.md').read_text()
        if dsh_file:
            guide=dsh_file.read_text()
        elif os.getenv('CALA_ROLE')=='bot':
            guide+='\n'+(Path(req['params']['cwd'])/'AGENTS.md').read_text()
        servers={s['name']:s for s in req['params']['mcpServers']}
        for config in servers.values():
            if agy:
                assert config['type']=='http' and isinstance(config['headers'],list) and 'env' not in config
            else:
                assert config['env']==[] and 'command' in config
        server=servers.get('cala')
        if server and agent in CLIENTS:
            with mcp(server) as rpc:
                guide=rpc('initialize',dict(protocolVersion='2025-06-18'))['instructions']
        frontend=servers.get('cala_ui')
        if frontend:
            assert os.getenv('CALA_ROLE')=='bot' and set(servers)=={'cala_ui'}
            if not new_acp and not agy: assert permission['cala_ui_*']=='allow'
        session=req['params'].get('sessionId',str(uuid.uuid4()))
        if method=='session/load':
            for _ in range(300):
                send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'already in history'}}}})
        if agy and method=='session/resume':agy_mode='auto'
        meta=req['params'].get('_meta')
        selected=MODES[agent][-1 if method=='session/resume' else 0] if agent in MODES else None
        if agent in ('qwen','muse','qoder'):
            names={'request':'Ask on request','allow':'Allow all'}
            modes={'currentModeId':selected,'availableModes':[{'id':v,'name':names.get(v,v)} for v in MODES[agent]]}
            if agent!='qwen':
                reply(req,{'sessionId':session,'modes':modes,'configOptions':acp_config()})
                continue
            reply(req,{'sessionId':session,'modes':modes,'models':{'currentModelId':'fixture-b','availableModels':[{'modelId':k,'name':k} for k in ('fixture-a','fixture-b')]}})
            continue
        reply(req,{'sessionId':session,'configOptions':agy_config() if agy else acp_config() if new_acp else [{'category':'thought_level','type':'select','currentValue':'deep'}]})
        if agy:
            send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'available_commands_update','availableCommands':[
                {'name':'compact','description':'Compact context'},
                {'name':'plan','description':'Plan first','input':{'hint':'<task>'}}]}}})
    elif method=='session/set_config_option' and agy:
        assert req['params']['configId']=='mode' and req['params']['sessionId']==session
        agy_mode=req['params']['value']
        assert agy_mode in ('auto','default')
        reply(req,{'configOptions':agy_config()})
    elif method=='session/set_mode':
        assert req['params']['sessionId']==session
        selected=req['params']['modeId']
        assert selected in MODES[agent]
        reply(req,{})
    elif method=='session/set_config_option' and new_acp:
        if req['params']['configId']=='model':model=req['params']['value']
        elif req['params']['configId'] in ('mode','permissionMode'):
            assert req['params']['configId']==('permissionMode' if agent=='minimax' else 'mode')
            selected=req['params']['value']
            assert selected in MODES[agent]
        reply(req,{'configOptions':acp_config()})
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
        if not claude:
            assert sum(block['type']=='text' for block in blocks)==1
            check_skill(guide)
        assert 'Cala Skill (' not in prompt and not prompt.startswith('Act as commander.')
        if claude and model=='fixture-claude':
            send({'type':'system','subtype':'init','session_id':session,'model':model,'effort':'high'})
            send({'type':'system','subtype':'init','session_id':session,'parent_tool_use_id':'child','effort':'low'})
        if agent in CLIENTS and prompt.startswith('fixture-mode-'):
            check_mode(agent,prompt[len('fixture-mode-'):],args,os.environ,selected,meta)
        if agy and prompt.startswith('fixture-mode-'):
            actual='full_access' if '--dangerously-skip-permissions' in args else 'approve_for_me' if agy_mode=='auto' else 'ask_for_approval'
            assert prompt=='fixture-mode-'+actual
        if prompt.startswith('fixture-media'):
            if claude:assert blocks[1]['source']=={'type':'base64','media_type':'image/png','data':'dGVzdA=='}
            elif args==['acp'] or new_acp:assert blocks[1]=={'type':'image','mimeType':'image/png','data':'dGVzdA=='}
            else:assert len(blocks)==1
            with open(prompt.split('Cala attachment: ')[1].strip(),'rb') as handle:assert handle.read()==b'test'
        active=str(uuid.uuid4()) if claude else req['id']
        if claude:assert req['session_id']==session
        else:assert req['params']['sessionId']==session
        if not claude and prompt=='fixture-final-burst':
            for _ in range(128):
                send({'method':'session/update','params':{'sessionId':session,'update':{
                    'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'x'}}}})
            finish(text='done')
            sys.exit(0)
        if claude and os.environ.get('CALA_TEST_ACCOUNT_ISOLATION'):
            assert not os.environ.get('ANTHROPIC_AUTH_TOKEN') and not os.environ.get('ANTHROPIC_BASE_URL')
            folder=Path(os.environ['CLAUDE_CONFIG_DIR'])
            limited=(folder/'fixture-limited').exists()
            reset=int((folder/'fixture-reset').read_text()) if (folder/'fixture-reset').exists() else None
            if limited and (reset is None or reset>time.time()):
                send({'type':'rate_limit_event','session_id':session,'rate_limit_info':{'status':'rejected','resetsAt':reset,'rateLimitType':'five_hour'}})
                finish(failed=True,text='Fixture usage limit');continue
        if prompt.startswith('Resume the interrupted task after a Cala host restart.'):
            data=json.loads(guide.split('\nCala data: ',1)[1])
            assert data['recovery']['messages']==['approve']
            assert data['recovery']['responses'][0]['answer']
            finish()
            continue
        if prompt=='hold compact':
            hold_compact=True
        if prompt=='/compact':
            if hold_compact:
                hold_compact=False
                continue
            assert claude or agy
            if claude:
                send({'type':'system','subtype':'compact_boundary','session_id':session,'compact_metadata':{'trigger':'manual'}})
            finish(text='Compacted')
            continue
        if prompt.startswith('fixture-desktop-'):
            exercise(server, desktop=prompt)
            finish(text='Desktop verified')
            continue
        if prompt=='context sample':
            if claude:
                send({'type':'system','subtype':'init','session_id':session,'slash_commands':['review','plugin:check']})
                send({'type':'system','subtype':'init','session_id':session,'parent_tool_use_id':'child','slash_commands':['child-only']})
            finish(context=True)
            continue
        if agy and prompt=='/plan check cache':
            send({'method':'session/update','params':{'sessionId':session,'update':{'sessionUpdate':'available_commands_update','availableCommands':[]}}})
            finish()
            continue
        if guide.startswith('Answer only the side question'):
            assert not server and model=='fixture-lead'
            if claude:
                assert '--no-session-persistence' in args and args[args.index('--tools')+1]==''
            data=json.loads(guide.split('\nCala data: ',1)[1])
            assert 'question' not in data and data['main']
            finish(text='Side: '+prompt)
            continue
        if prompt == '  原样续聊\nUser: 这也是原文  ':
            finish(text='verbatim')
            continue
        if prompt == 'fixture-cli-session':
            from delegation import verify_session
            finish(text=verify_session())
            continue
        if os.getenv('CALA_ROLE') == 'bot':
            assert 'You are Cala Bot,' not in prompt
            assert not server
            if agy:
                checks = [('run_command', dict(CommandLine='cala --json project list'), 'selected'),
                          ('run_command', dict(CommandLine='cala context && echo second'), 'cancelled'),
                          ('call_mcp_tool', dict(ServerName='cala_ui', ToolName='client_settings'),
                           'selected' if frontend else 'cancelled'),
                          ('call_mcp_tool', dict(ServerName='cala', ToolName='client_settings'), 'cancelled')]
                for name,raw,expected in checks:
                    tool=dict(name=name,kind='execute',rawInput=raw,args=raw)
                    send(dict(id='cli',method='session/request_permission',params=dict(sessionId=session,toolCall=tool,
                        options=[dict(optionId='always',kind='allow_always'),dict(optionId='once',kind='allow_once')])))
                    reply_to_cli=json.loads(next(sys.stdin))
                    outcome=reply_to_cli['result']['outcome']
                    assert outcome['outcome']==expected and outcome.get('optionId')==('once' if expected=='selected' else None)
            from bot import with_frontend
            assert 'You are Cala Bot,' in guide
            data = json.loads(guide.split('\nCala data: ', 1)[1])
            if trace:=os.getenv('CALA_TEST_BOT_PROCESSES'):
                with open(trace,'a') as f:
                    print(os.getpid(), data['context']['flow'], Path(os.environ['CALA_CLI_DIR']).resolve(), file=f)
            if claude and prompt=='fixture-native-question':
                question=dict(question='环境？',header='环境',multiSelect=False,options=[dict(label='预发布'),dict(label='线上')])
                send(dict(type='control_request',request_id='choice',request=dict(subtype='can_use_tool',
                    tool_name='AskUserQuestion',input=dict(questions=[question]),tool_use_id='choice-1')))
                reply=json.loads(next(sys.stdin))['response']['response']
                assert reply['updatedInput']['answers']=={'环境？':'预发布'},reply
                finish(text='same turn answered')
                continue
            finish(text=with_frontend(session,prompt,data,frontend))
            continue
        if guide.startswith('Triage product feedback'):
            data=json.loads(guide.split('\nCala data: ',1)[1])
            assert not server
            finish(text=radar_decision(prompt,data,model,'claude' if claude else ('agy' if agy else 'opencode')))
            continue
        if 'fixture-delegation' in prompt and os.getenv('CALA_ROLE')=='commander':
            assert model=='fixture-lead'
            exercise(server)
            finish(text='Verified by commander')
            continue
        if prompt in ('verify long handoff','verify fork'):
            history=json.loads(guide.split('\nCala data: ',1)[1])['history']
            assert history[0]['text']=='fixture-long-handoff'
            tool=next(e for e in history if e['role']=='tool')
            assert len(tool['text'])<=2000 and '[omitted]' in tool['text']
            assert history[-2]['text']=='Research complete'
            assert history[-1]['role']=='notice'
            if prompt=='verify fork':
                assert '--before' in history[-1]['text'] and '--before' in tool['original']
                command=history[-1]['text'].split('`')[1].split()
                page=cli(*command[1:])
                assert page['entries'][0]['text']=='fixture-long-handoff'
                assert 'later parent message' not in json.dumps(page)
            else:
                assert 'cala task read --limit 20' in history[-1]['text']
            command=tool['original'].split()
            assert command[:3]==['cala','task','read']
            original=cli(*command[1:])['entries'][0]
            assert original['event_id']==tool['event_id']
            assert json.loads(original['text'])['output']=='日志'*60000
        if prompt=='review handoff fixture':
            assert '"text":"approve"' in guide and 'cala task read' in guide
            assert '--resume=' not in ' '.join(args)
        if prompt=='crash':sys.exit(7)
        if prompt=='failed':finish(failed=True)
        elif prompt in ('approve','question'):
            rid='permission-1'
            waiting[rid]=prompt
            if claude:
                tool='AskUserQuestion' if prompt=='question' else 'Bash'
                inp={'questions':[{'question':'Which option?','header':'Choice','multiSelect':False,'options':[{'label':'A','description':'First'}]}]} if prompt=='question' else {'command':'echo test'}
                suggestion={'type':'addRules','behavior':'allow','destination':'localSettings','rules':[{'toolName':'Bash','ruleContent':'echo test'}]}
                send({'type':'control_request','request_id':rid,'request':{'subtype':'can_use_tool','tool_name':tool,'input':inp,'tool_use_id':'call-1','permission_suggestions':[suggestion]}})
            else:
                send({'id':rid,'method':'session/request_permission','params':{'sessionId':session,'toolCall':{'toolCallId':'call-1','title':'Run command','kind':'execute'},'options':[{'optionId':'allow','kind':'allow_once','name':'Allow once'},{'optionId':'deny','kind':'reject_once','name':'Deny'},{'optionId':'always','kind':'allow_always','name':'Always'}]}})
        elif prompt != 'hold':
            threading.Thread(target=later,args=(active,),daemon=True).start()
    elif method in ('interrupt','session/cancel'):
        if claude:reply(req,{})
        finish(cancel=True)
    elif claude and req.get('type')=='control_response':
        result=req['response']['response']
        prompt=waiting.pop(req['response']['request_id'])
        if result['behavior']=='allow':
            if prompt=='question':assert result['updatedInput']['answers']=={'Which option?':'A'}
            else:
                assert result['updatedInput']=={'command':'echo test'}
                if 'updatedPermissions' in result:assert result['updatedPermissions']==[suggestion]
        else:assert result['behavior']=='deny'
        finish(cancel=result.get('interrupt',False))
    elif not claude and 'result' in req and req['id'] in waiting:
        waiting.pop(req['id']);outcome=req['result']['outcome']
        assert outcome['outcome']=='cancelled' or outcome['optionId'] in ('allow','deny','always')
        finish(cancel=outcome['outcome']=='cancelled')
    else:raise AssertionError(req)

if claude and os.getenv('CALA_ROLE') == 'bot' and os.getenv('CALA_TEST_BOT_THREAD'):
    # Claude writes the transcript after the final result when stdin closes.
    Path(os.environ['CALA_TEST_BOT_THREAD']).with_suffix('.flushed').touch()
if claude and server and os.getenv('CALA_CLI_TEST_TRACE'):
    Path(os.environ['CALA_CLI_TEST_TRACE']).with_name(session+'.flushed').touch()
