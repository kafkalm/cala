#!/usr/bin/env python3
"""Deterministic app-server peer; exercises both directions without calling a model."""
import json
import os
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

# This app-server fixture uses only stdio. On macOS a concurrent Git command's
# pipe can otherwise stay open for the lifetime of the idle test agent.
if sys.platform == 'darwin':
    os.closerange(3, max(map(int, os.listdir('/dev/fd'))) + 1)

sys.dont_write_bytecode = True
from delegation import check_skill, cli, exercise, radar_decision

if sys.argv[1:] == ['--version']:
    print('codex-cli 0.177.4' if os.getenv('CALA_TEST_PROJECT_HISTORY') else 'codex-cli 0.0.0-test')
    sys.exit(0)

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
if os.environ.get('CALA_TEST_ACCOUNT_ISOLATION') and 'model_provider="cala_api"' not in sys.argv:
    assert not os.environ.get('CALA_CODEX_GATEWAY_URL') and not os.environ.get('CALA_MODEL_API_KEY')

if 'model_provider="cala_api"' in sys.argv:
    assert os.environ['CALA_MODEL_API_KEY'] == 'fixture-router-secret'
    base = os.environ.get('CALA_TEST_API_BASE','https://openrouter.ai/api/v1')
    assert f'model_providers.cala_api.base_url="{base}"' in sys.argv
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
listed_models = False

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
    if prompt == 'fixture-heartbeat':
        def heartbeat():
            for _ in range(120):
                time.sleep(.05)
                event('fixture/heartbeat', {'threadId':thread})
        threading.Thread(target=heartbeat, daemon=True).start()

def delayed(turn_id):
    time.sleep(.35)
    complete(turn_id)

initialized=False
for line in sys.stdin:
    req = json.loads(line)
    method = req.get('method')
    params = req.get('params', {})
    if method == 'initialize':
        assert not initialized
        initialized=True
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
        listed_models = True
        more = not params.get('cursor')
        model = 'fixture-lead' if more else 'fixture-worker'
        item = {'model':model,'displayName':model,'isDefault':more}
        if more and os.environ.get('CALA_TEST_RADAR_TRACE'):
            item.update(model='radar-codex', contextWindow=4096)
        if more:
            if os.environ.get('CALA_TEST_CATALOG_LOG'):
                with open(os.environ['CALA_TEST_CATALOG_LOG'], 'a') as log:
                    print('model/list', file=log)
        if more or os.getenv('CALA_TEST_CODEX_ROOT') or os.getenv('CALA_TEST_DESKTOP_TIERS'):
            item['supportedReasoningEfforts'] = [{'reasoningEffort':level} for level in ('low','medium','high','xhigh')]
        if more and os.getenv('CALA_CLI_TEST_BINARY'):
            item['serviceTiers']=[{'id':'priority','name':'Fast'}]
        if not more and (os.getenv('CALA_TEST_CODEX_ROOT') or os.getenv('CALA_TEST_DESKTOP_TIERS')):
            item['defaultReasoningEffort']='xhigh'
            item['serviceTiers']=[{'id':'priority','name':'Fast'},{'id':'ultrafast','name':'Ultrafast'}]
            if os.getenv('CALA_TEST_DESKTOP_TIERS') == 'extended':
                item['serviceTiers'].append({'id':'flex','name':'Flex'})
        if (Path(os.environ.get('CODEX_HOME','/nonexistent'))/'fixture-basic').exists():
            if more: item['supportedReasoningEfforts']=[{'reasoningEffort':'low'}]
            else: item={'model':'basic-only','displayName':'Basic only'}
        respond(req, {'data':[item], 'nextCursor':'second' if more else None})
    elif method == 'thread/sample':
        assert params['threadId'] == thread and params['disableMcp'] and params['expectedTurnId']
        respond(req, {'sourceTurnId':params['expectedTurnId'], 'text':'帮我检查这次提交的改动'})
    elif method == 'initialized':
        pass
    elif method == 'project/list':
        assert os.getenv('CALA_TASK_ID')
        if not os.getenv('CALA_TEST_CODEX_ROOT'):
            send({'id':req['id'],'error':{'code':-32601,'message':'Unsupported method'}})
        elif thread:
            # A legacy thread on resume, with no matching project yet.
            respond(req, {'data':[]})
        elif not params.get('cursor'):
            respond(req, {'data':[{'id':'other','name':'Cala Test','roots':[{'path':str(Path.cwd())}]}], 'nextCursor':'more'})
        else:
            assert params['cursor']=='more'
            respond(req, {'data':[{'id':'original','name':'Renamed','roots':[{'path':os.environ['CALA_TEST_CODEX_ROOT']}]}]})
    elif method == 'project/create':
        root = str(Path(os.environ['CALA_TEST_CODEX_ROOT']).resolve())
        assert params['name']=='Cala Test' and params['roots']==[{'path':root}] and params['idempotencyKey']
        respond(req, {'project':{'id':'original', 'roots':params['roots']}})
    elif method == 'thread/name/set':
        assert os.getenv('CALA_TASK_ID') and params['threadId']==thread and params['name']
        respond(req,{})
        event('fixture/name',params)
    elif method == 'thread/metadata/update':
        assert params=={'threadId':thread,'projectId':'original'}
        respond(req,{})
        event('fixture/assigned',params)
    elif method=='thread/unsubscribe':
        assert params['threadId']==thread and not turn
        for key in shell:
            os.environ.pop(key,None)
        thread=None
        turn_counter=0
        listed_models=False
        respond(req, {'status':'unsubscribed'})
    elif method in ('thread/start', 'thread/resume', 'thread/fork'):
        if method == 'thread/resume':
            assert params.get('excludeTurns') is True
        shell = {k.removeprefix('shell_environment_policy.set.'):v for k,v in params.get('config',{}).items() if k.startswith('shell_environment_policy.set.')}
        if shell:
            assert not os.getenv('CALA_ROLE') and thread is None
            os.environ.update(shell)
            if shell['CALA_ROLE']=='bot' and (trace:=os.getenv('CALA_TEST_BOT_PROCESSES')):
                with open(trace,'a') as f:
                    print(os.getpid(),shell['CALA_FLOW_ID'],shell['CALA_CLI_DIR'],file=f)
                if method == 'thread/resume':
                    while Path(trace+'.hold').exists():
                        time.sleep(.02)
        assert params['sandbox'] in ('read-only','workspace-write','danger-full-access')
        assert params['approvalPolicy'] == ('never' if params['sandbox']=='danger-full-access' else 'on-request')
        assert params['approvalsReviewer'] in ('user','auto_review')
        servers=params.get('config',{}).get('mcp_servers',{})
        assert set(servers) <= {'cala','cala_ui'}
        assert all(s['url'] and s['http_headers'] and 'command' not in s for s in servers.values())
        guide = params.get('developerInstructions','')
        check_skill(guide)
        server=servers.get('cala')
        standalone = not server and params.get('ephemeral') and params['sandbox']=='read-only'
        if server and os.getenv('CALA_TEST_CODEX_ROOT'):
            assert params['config']['features.skill_catalog_deltas'] is True
        if server and method == 'thread/start' and os.getenv('CALA_TEST_CODEX_ROOT'):
            assert params['projectId']=='original' and not params.get('ephemeral')
        else:
            assert 'projectId' not in params
        model = params.get('model')
        thread = params.get('threadId', str(uuid.uuid4()))
        if method == 'thread/fork':
            assert params['threadId'] and params['lastTurnId'] and params['excludeTurns']
            thread = str(uuid.uuid4())
            event('fixture/fork', {'parent':params['threadId'],'turn':params['lastTurnId']})
        if os.getenv('CALA_ROLE') == 'bot':
            assert not server and 'cua-driver' not in servers
            assert params['config']['features.skill_catalog_deltas'] is True
            assert 'Only run the installed cala CLI' not in guide
            if params.get('config', {}).get('model_reasoning_effort'):
                assert not listed_models
            saved_tools = Path(os.environ['CALA_TEST_BOT_THREAD']).with_name(thread+'.tools')
            if method == 'thread/start':
                dynamic = params.get('dynamicTools', [])
                assert all(t['type']=='function' and t['name'].startswith('client_') for t in dynamic)
                saved_tools.write_text(json.dumps(dynamic))
            else:
                assert 'dynamicTools' not in params
                dynamic = json.loads(saved_tools.read_text())
                if 'cala_ui' in servers:
                    assert not dynamic and servers['cala_ui']['default_tools_approval_mode'] == 'approve'
        else:
            assert 'dynamicTools' not in params and 'cala_ui' not in servers
        props = {'projectId':None, 'name':'Edited in Codex'} if method=='thread/resume' else {}
        respond(req, {'thread': {'id': thread, 'turns':[], **props}, 'model':model, 'reasoningEffort':'xhigh', 'approvalPolicy':params['approvalPolicy'],
                      'approvalsReviewer':params['approvalsReviewer'], 'sandbox':{'type':{'read-only':'readOnly','workspace-write':'workspaceWrite','danger-full-access':'dangerFullAccess'}[params['sandbox']]}})
        event('fixture/runtime', {'pid':os.getpid(), 'resumed':method=='thread/resume'})
    elif method == 'thread/list' and os.getenv('CALA_TEST_PROJECT_HISTORY'):
        assert thread is None and params['currentAccountOnly'] and params['limit'] == 20
        assert 'sourceKinds' not in params
        path = params['cwd'][0]
        row = dict(id='external-session', name='导出报告的中文字体', updatedAt=1798350000, cwd=path)
        rows = [row, dict(row, id='other', cwd='/other')]
        if params.get('searchTerm') and params['searchTerm'] not in row['name']:
            rows = []
        respond(req,dict(data=rows))
    elif method == 'thread/turns/list' and params['threadId']=='external-session':
        assert os.getenv('CALA_TEST_PROJECT_HISTORY') and thread is None and params['limit']==20
        respond(req,dict(data=[dict(id='live',status='inProgress',items=[dict(type='agentMessage',text='正在生成报告…')]),
            dict(id='ready',status='completed',items=[dict(type='userMessage',content=[dict(text='中文为什么没显示？')]),
            dict(type='agentMessage',text='缺少中文字体，可以在导出时嵌入字体。')])]))
    elif method == 'thread/turns/list':
        assert params['threadId']==thread and params['sortDirection']=='desc'
        if os.getenv('CALA_TEST_EXTERNAL_HISTORY'):
            assert params['itemsView'] in ('notLoaded','summary')
            older = params.get('cursor')=='older'
            rows = [{'id':'external-1' if older else 'external-2'}]
            if params['itemsView']=='summary':
                rows[0]['items']=[{'type':'userMessage','content':[{'type':'text','text':rows[0]['id']}]},
                                  {'type':'agentMessage','text':'CLI reply'}]
            if older and params['itemsView']=='notLoaded': rows.append({'id':'turn-1'})
            if params['itemsView']=='summary': assert params['limit']==1
            respond(req, {'data':rows,'nextCursor':None if older else 'older'})
        else:
            respond(req, {'data':[], 'nextCursor':None})
    elif method == 'thread/compact/start':
        assert params=={'threadId':thread} and turn is None
        compact_turn=str(uuid.uuid4())
        respond(req,{})
        event('turn/started',{'threadId':thread,'turn':{'id':compact_turn,'status':'inProgress'}})
        if prompt in ('hold compact','reject compact stop'):
            turn=compact_turn
            continue
        time.sleep(.5)
        failed=prompt=='fail compact'
        if not failed:
            event('item/completed',{'threadId':thread,'turnId':compact_turn,'item':{'id':'c','type':'contextCompaction'}})
        event('turn/completed',{'threadId':thread,'turn':{'id':compact_turn,'status':'failed' if failed else 'completed','error':{'message':'fixture failure'} if failed else None}})
    elif method == 'thread/inject_items':
        assert params['threadId']==thread
        if os.environ.get('CALA_TEST_ACCOUNT_HANDOFF'):
            assert any(item['role']=='user' for item in params['items'])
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
        if os.getenv('CALA_TEST_README'):
            from readme_board import board_turn
            if board_turn(prompt, model, thread, turn, complete, event, send, waiting):
                continue
        if prompt == 'fixture-long-handoff':
            event('item/completed', {'threadId':thread,'turnId':turn,'item':{
                'id':'log','type':'commandExecution','aggregatedOutput':'日志'*60000}})
            complete(turn, text='Research complete')
            continue
        if prompt == 'fixture-speed':
            event('fixture/speed', {'pid':os.getpid(), 'tier':params.get('serviceTierForTurn')})
            complete(turn)
            continue
        if prompt == 'fixture-effort':
            event('fixture/effort', {'pid':os.getpid(), 'effort':params.get('effort')})
            complete(turn)
            continue
        if guide.startswith('Discuss race acceptance'):
            assert standalone and not servers and not os.getenv('CALA_ROLE')
            if prompt == 'hold':
                continue
            history = json.loads(params['additionalContext']['cala_discussion']['value'])
            if not history:
                reply = dict(message='列表有分页。只导出当前页，还是全部符合筛选条件的订单？', criteria=[])
            else:
                assert '分页' in history[0]['message']
                criteria = [dict(title='筛选范围',description='导出全部匹配订单，跨页不遗漏、不重复。'),
                            dict(title='空列表',description='没有匹配订单时，CSV 只包含表头。')]
                message = '已把跨页导出和空列表写进标准。'
                if len(history) > 1:
                    assert history[-1]['user'] and history[-1]['criteria'][:2] == criteria
                    criteria.append(dict(title='中文兼容',description='在 Excel 中直接打开，中文无乱码。'))
                    message = '加上了，按 Excel 直接打开文件的结果验收。'
                reply = dict(message=message, criteria=criteria)
            complete(turn, text=json.dumps(reply, ensure_ascii=False))
            continue
        if guide.startswith('Assess race acceptance'):
            assert standalone and not servers and not os.getenv('CALA_ROLE')
            assert not Path('.git').exists()
            items = json.loads(params['additionalContext']['cala_criteria']['value'])
            results = []
            for i, item in enumerate(items, 1):
                state = 'passed'
                evidence = {
                    '筛选范围': '导出数量与筛选结果一致，订单号没有重复。',
                    '空列表': '无匹配订单时文件只有一行表头。',
                    '中文兼容': '文件为带 BOM 的 UTF-8 编码，中文列名可读。',
                }.get(item['title'], '')
                if item['title'] == 'unknown':
                    state, evidence = 'review', '没有可核对的导出文件。'
                elif i == 1 and Path('broken').exists():
                    state, evidence = 'failed', '导出范围只包含当前页。'
                results.append(dict(index=i, state=state, evidence=evidence))
            complete(turn, text=json.dumps(results, ensure_ascii=False))
            continue
        if prompt.startswith('Review the following Worker race results') and '"criteria":' in prompt:
            result = json.loads(prompt.split('Results: ', 1)[1])
            entry, = result['entries']
            assert entry['status']=='completed'
            choice = cli('race', 'choose', result['race_id'], entry['id'])
            assert choice['decision'] == entry['id']
            complete(turn, text='Adopted verified result')
            continue
        if prompt in ('fixture-acceptance', '为订单列表增加 CSV 导出，保留筛选条件。'):
            items = json.loads(params['additionalContext']['cala_acceptance']['value'])
            assert items[0]['title'] in ('筛选范围', 'unknown')
            if model == 'fixture-worker':
                Path('broken').touch()
            complete(turn, text='已实现订单列表的 CSV 导出。')
            continue
        if guide.startswith('Classify a finished Cala task turn'):
            assert standalone and not servers and not os.getenv('CALA_ROLE')
            dialog = json.loads(prompt)
            if trace := os.getenv('CALA_TEST_REVIEW_LOG'):
                with open(trace, 'a') as log:
                    print(json.dumps([model, params.get('effort'), dialog]), file=log)
            if dialog['final'] == '按仓库的前端设计 SOP，等你确认设计稿后再实现。':
                if dialog['goal'] == 'slow-review':
                    time.sleep(2)
                complete(turn, text=json.dumps(dict(state='reply', title='确认设计稿', quote='等你确认设计稿')))
            elif dialog['goal'] == 'invalid-review':
                complete(turn, text='invalid')
            else:
                complete(turn, text='{"state":"clear"}')
            continue
        if prompt == '优化新建项目弹窗的按钮配色和间距。':
            if model == 'fixture-lead':
                complete(turn, text='已调整按钮样式。\n\n- 主按钮沿用蓝灰色。\n- 字号统一为 13px。')
            else:
                text = '正在检查深色模式下的对比度。' if model == 'fixture-worker' else '已找到共用的主按钮样式，正在对齐间距。'
                event('item/agentMessage/delta', dict(threadId=thread, turnId=turn, itemId='msg', delta=text))
            continue
        if prompt == 'fixture-race-images':
            name = 'cala-light.png' if model == 'fixture-lead' else 'cala.png'
            image = Path('proposal.png').resolve()
            image.write_bytes((Path(__file__).resolve().parents[2] / 'assets/desktop' / name).read_bytes())
            complete(turn, text=f'![Proposal]({image})\n\n' + ('\n\n'.join(str(i) for i in range(100))))
            continue
        if prompt == '设置页的模型连接怎么分组？先给我看设计稿。':
            proposals = {
                'fixture-lead': '### 按 Agent 分组\n\n先选 Agent，再展开它能用的连接。\n\n- Codex 和 Claude 各自一组\n- 同一地址可能会重复出现',
                'fixture-worker': '### 按连接分组\n\n每个地址只出现一次，费用和用量放在一起。\n\n- 显示支持的 Agent\n- 切换模型时仍能看到整条连接的费用',
            }
            complete(turn, text=proposals.get(model, '### 按用途分组\n\n日常开发和代码评审可以分别选模型。\n\n适合经常切换项目的团队。'))
            continue
        if prompt in ('先出设计稿，确认后再开发', 'slow-review'):
            complete(turn, text='按仓库的前端设计 SOP，等你确认设计稿后再实现。')
            continue
        if prompt == '切换网络，看看任务怎么发送':
            html = Path(__file__).with_name('visualize.html').read_text()
            complete(turn, text='手机优先直连 **Mac mini**，连不上时尝试中转。\n\n```visualize 任务路径\n'+html+'```\n\n两条线路都不可用时，草稿留在手机上。')
            continue
        if prompt == 'fixture-visual-reference':
            root = Path(os.environ['CALA_TEST_VISUAL_DIR']) / thread
            root.mkdir(parents=True, exist_ok=True)
            file = root / 'network.html'
            file.write_text(Path(__file__).with_name('visualize.html').read_text())
            complete(turn, text='路径\n\uE200visualize\uE202'+json.dumps(dict(path=str(file),mode='wide'))+'\uE201\n结束')
            continue
        if prompt == '检查断线重连后消息是否重复发送。':
            for item in [
                {'id':'progress','type':'agentMessage','text':'先检查重连逻辑，再运行相关测试。'},
                {'id':'read','type':'commandExecution','command':'rg reconnect src','aggregatedOutput':'src/session.ts:42: reconnect()','exitCode':0},
                {'id':'test','type':'commandExecution','command':'npm test -- reconnect','aggregatedOutput':'PASS reconnect','exitCode':0},
            ]:
                event('item/completed', {'threadId':thread,'turnId':turn,'item':item})
        assert 'Cala Skill (' not in prompt and not prompt.startswith(('Act as commander.', 'Cala host restarted.'))
        entries=params['additionalContext']
        assert all(k.startswith('cala_') and v['kind']=='untrusted' and v['name']==k for k,v in entries.items())
        data={k.removeprefix('cala_'):json.loads(v['value']) for k,v in entries.items()}
        if 'recovery' in data:
            recovery = data['recovery']
            messages, responses = recovery['messages'], recovery['responses']
            assert recovery['hostRestarted'] and prompt not in messages
            assert 'Later corrections take precedence' in prompt and 'Do not repeat completed actions' in prompt
            if messages[0] == 'multi':
                assert {r['method'] for r in responses} == {'item/commandExecution/requestApproval','item/fileChange/requestApproval'}
                assert {r['answer']['decision'] for r in responses} == {'decline','accept'}
            if messages[0] == 'question':
                assert responses[0]['method']=='item/tool/requestUserInput' and 'Blue' in str(responses)
            if messages[0] == 'fixture-recovery':
                assert all(message not in prompt for message in messages)
                complete(turn, text=json.dumps(messages))
                continue
            complete(turn)
            continue
        if prompt == 'fixture-recovery':
            continue
        if guide.startswith('Answer only the side question'):
            assert standalone and 'question' not in data
            assert data['main'][0]['role'] == 'user'
            if prompt == 'hold':
                continue
            if prompt == 'fail':
                complete(turn, 'failed')
            elif prompt == 'recall':
                assert data['main'][0]['text'] == 'hello'
                assert data['main'][-1]['text'] == 'hold'
                complete(turn, text=data['side'][-1][1])
            else:
                complete(turn, text='Side: '+prompt)
            continue
        if prompt == '  原样续聊\nUser: 这也是原文  ':
            complete(turn,text='verbatim')
            continue
        if prompt == 'fixture-background':
            # A live process in the agent's process group must survive idle checks.
            subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])
            complete(turn, text='Still working')
            continue
        if prompt=='fixture-session-schedule':
            ctx=cli('context')
            schedule=cli('schedule','create','Session brief','--time','09:00','--zone','Asia/Shanghai',
                         '--days','weekdays','--prompt','fixture-brief','--paused','--independent')
            key=schedule['id']
            assert not schedule['enabled'] and schedule['days']==[1,2,3,4,5]
            assert schedule['project']==ctx['project_id'] and schedule['space']==ctx['space_id']
            assert cli('schedule','list','--all','--query','Session brief')['items']==[schedule]
            assert cli('schedule','get',key)==schedule
            changed=cli('schedule','update',key,'--time','10:30','--updated',str(schedule['updated']))
            assert changed['time']=='10:30' and changed['prompt']==schedule['prompt']
            assert 'changed' in cli('schedule','pause',key,'--updated',str(schedule['updated']),reject=True)
            assert cli('schedule','resume',key)['enabled']
            assert not cli('schedule','pause',key)['enabled']
            run=cli('schedule','run',key,'--wait','--timeout','12')
            assert run['state']=='idle' and run['file']
            assert cli('schedule','delete',key)['removed']
            assert cli('schedule','runs',key)['items'][0]['id']==run['flow']
            bound=cli('schedule','create','Release','--time','09:30','--prompt','fixture-scheduled-turn','--paused')
            assert bound['task']==ctx['task_id'] and not bound['busy'] and bound['blockedReason']=='session'
            assert cli('schedule','list')['items']==[bound]
            cli('schedule','run',bound['id'],reject=True)
            complete(turn,text='session schedule verified')
            continue
        if prompt=='fixture-scheduled-chat':
            bound=cli('schedule','list')['items'][0]
            assert bound['busy'] and not bound['blocked']
            assert '403' in cli('schedule','update',bound['id'],'--every','1',reject=True)
            continue
        if prompt=='把巡查改成每 10 分钟':
            bound=cli('schedule','list')['items'][0]
            assert not bound['busy'] and bound['blockedReason']=='session'
            assert cli('schedule','update',bound['id'],'--every','10')['rule']=={'every':10}
            complete(turn,text='巡查已改为每 10 分钟')
            continue
        if prompt=='fixture-scheduled-turn':
            bound=cli('schedule','list')['items'][0]
            assert bound['busy'] and not bound['blocked']
            assert bound['task']==cli('context')['task_id']
            cli('schedule','resume',bound['id'],reject=True)
            complete(turn,text='scheduled turn completed')
            continue
        if prompt=='fixture-provider-key':
            added=cli('provider','add','custom','Session Gateway','--protocol','messages','--base-url','https://session.example/v1')
            assert added['protocol']=='messages' and 'api_key' not in added
            complete(turn,text='session provider '+added['id'])
            continue
        if prompt=='fixture-collaboration':
            ctx=cli('context')
            assert cli('project','list') and cli('topic','list') and cli('board')['projects']
            assert 'dispatch' not in subprocess.check_output(['cala','task','--help'],text=True)
            sibling=cli('task','create',ctx['topic_id'],'Other','--prompt','hello')
            sid=sibling['session']['id']
            result=cli('task','run',sid,'--wait','--timeout','6')
            assert result['status']=='completed' and result['summary']=='Fixture completed',result
            assert cli('task','read',sid,'--last')==result
            assert cli('task','search','Fixture completed')['items'][0]['task_id']==sibling['id']
            assert cli('task','read',sid)['entries'][0]['text']=='hello'
            assert len(cli('task','list'))==2
            assert 'entries' in cli('task','files',sid)
            assert 'entries' in cli('task','changes',sid)
            assert '403' in cli('bot','wait',str(uuid.uuid4()),reject=True)
            assert '404' in cli('task','list','missing',reject=True)
            original=cli('task','config',sid)
            cli('task','config',sid,'--model','fixture-lead')
            changed=cli('session','config',sibling['id'],'--effort','high')
            assert changed['pending'] and changed['effective']==original['effective']
            assert changed['selected']==dict(original['selected'],model='fixture-lead',reasoning_effort='high')
            assert '400' in cli('task','config',sid,'--effort','unsupported',reject=True)
            assert '422' in cli('api','PATCH',f'/v1/tasks/{sid}/session/config','-',body={'permission_mode':'full_access'},reject=True)
            assert cli('task','config',sid)==changed
            second=cli('task','send',sid,'--if-idle','--wait','--timeout','6','next')
            assert second['start']>result['start'] and second['prompt']=='next'
            assert cli('task','wait',sid,'--start',str(result['start']))==result
            page=cli('task','search','Fixture completed','--topic',ctx['topic_id'],'--limit','1')
            assert page['next']==second['event_id']
            earlier=cli('task','search','Fixture completed','--topic',ctx['topic_id'],'--before',str(page['next']))
            assert earlier['items'][0]['event_id']==result['event_id']
            assert cli('task','get',sid)['session']['reasoning_effort']=='high'
            assert cli('task','config',sid)['effective']['model']=='fixture-lead'
            assert cli('task','config',sid,'--model','fixture-worker')['selected']['reasoning_effort'] is None
            assert '409' in cli('task','delete',ctx['task_id'],reject=True)
            child=cli('task','create','--child',ctx['topic_id'],'Temporary','--prompt','cleanup-test')
            cid=child['session']['id']
            assert cli('task','run',cid,'--wait','--timeout','6')['status']=='completed'
            assert cli('task','delete',cid)=={'deleted':True,'task_id':child['id']}
            assert '404' in cli('task','get',child['id'],reject=True)
            assert len(cli('task','list'))==2
            assert not cli('task','search','cleanup-test')['items']
            key=str(uuid.uuid4())
            source=next(p for p in cli('provider','list')['providers'] if p['name']=='Test Gateway')
            added=cli('provider','add','custom','Agent Messages','--protocol','messages','--reuse-key-from',source['id'])
            assert added['protocol']=='messages' and 'claude' in added['agents']
            job=cli('bot','ask','--key',key,'--wait','--timeout','15','fixture-collaboration-bot')
            assert job['ready'] and job['reply']=='verified draft',job
            assert cli('bot','ask','--key',key,'fixture-collaboration-bot')['flow']==job['flow']
            receipt=cli('bot','wait',job['flow'],'--until','task')
            assert receipt['ready'] and any(o['kind']=='task' for o in receipt['objects']),receipt
        if prompt=='fixture-fork-race':
            ctx=cli('context')
            command=['race','start','--fork-from',ctx['task_id'],'--agent','claude','--agent','pi',
                     '--branch','A','--branch','B','--request','fork','--wait','--timeout','10','Compare']
            race=cli(*command)
            assert race==cli(*command)==cli('race','get',race['race_id'])
            for index,entry in enumerate(race['entries']):
                child=cli('task','get',entry['id'])
                assert child['fork_from']==ctx['task_id'] and child['prompt']=='AB'[index]+'\n\nCompare'
                assert entry['status']=='completed'
            complete(turn,text='Compared both forks')
            continue
        if prompt in ('fixture-collaboration','fixture-topic-race'):
            ctx=cli('context')
            assert ctx['role']=='task' and 'start' in subprocess.check_output(['cala','race','--help'],text=True)
            command=['race','start','--agent','codex','--agent','claude','--request','variants',
                     '--wait','--timeout','10','Draft two alternatives']
            race=cli(*command)
            assert race==cli(*command)==cli('race','get',race['race_id'])
            assert [e['summary'] for e in race['entries']]==['Fixture completed','Completed fixture'],race
            assert len({cli('task','get',e['id'])['worktree'] for e in race['entries']})==2
            assert '403' in cli('race','choose',race['race_id'],'original',reject=True)
            topic=next(t for t in cli('board')['topics'] if t['id']==ctx['topic_id'])
            assert len(topic['races'])==1
            entry=topic['races'][0]
            assert entry['id']==race['race_id'] and entry['needs_decision'] and not entry['automatic']
            assert entry['roots']==[e['id'] for e in race['entries']]
            assert next(t for t in cli('topic','list') if t['id']==ctx['topic_id'])['races']==topic['races']
            assert all('usage' in t and 'timing' in t for t in cli('task','list'))
            complete(turn,text='collaboration verified')
            continue
        if prompt == 'fixture-cli-session':
            from delegation import verify_session
            complete(turn,text=verify_session())
            continue
        if os.getenv('CALA_ROLE') == 'bot':
            assert len(params['input']) == 1 and 'You are Cala Bot,' not in prompt
            assert 'You are Cala Bot,' in guide and 'Cala data: ' not in guide
            assert server is None
            if data['context'].get('dispatcher'):
                assert 'You are the home dispatcher' in guide
            elif data['context'].get('parent') or (data['context'].get('channel') or {}).get('routing')=='session':
                assert 'You are the home dispatcher' not in guide
            from bot import run_bot, with_frontend
            if '统计本周的回归次数。' in prompt:
                continue
            if prompt in ('fixture-stream', 'fixture-stream-stop', '手机发起'):
                if prompt == 'fixture-stream':
                    event('item/agentMessage/delta', dict(threadId=thread, turnId=turn, delta='我'))
                    time.sleep(.12)
                    event('item/completed', dict(threadId=thread, turnId=turn,
                          item=dict(id='progress', type='agentMessage', text='我查一下。')))
                    cli('task', 'search', 'fork')
                    cli('project', 'list')
                    cli('task', 'search', 'parent')
                    time.sleep(1.2)
                for part in ['正在整理', '结果。']:
                    event('item/agentMessage/delta',dict(threadId=thread,turnId=turn,delta=part))
                    time.sleep(.12)
                if prompt != 'fixture-stream-stop':
                    time.sleep(1.4)
                    complete(turn, text='正在整理结果。完成')
                continue
            if prompt == 'fixture-text-chat':
                assert 'plain text' in guide and not dynamic
                for method,extra in [
                    ('item/tool/requestUserInput',dict(questions=[dict(id='env',question='环境？')])),
                    ('item/commandExecution/requestApproval',dict(command='git --version')),
                ]:
                    send(dict(id=method,method=method,params=dict(threadId=thread,turnId=turn,**extra)))
                    reply=json.loads(next(sys.stdin))
                    assert reply['id']==method and 'plain text' in reply['error']['message'],reply
                error=cli('bot','question','-',body=dict(questions=[dict(text='环境？')]),reject=True)
                assert 'plain text' in error,error
                complete(turn,text='环境？')
                continue
            if prompt == 'fixture-card-form':
                meta = dict(threadId=thread, turnId=turn)
                event('turn/plan/updated', dict(**meta, plan=[dict(step='核对发布范围', status='inProgress')]))
                tool = dict(id='lookup', type='mcpToolCall', tool='list_projects', arguments={'raw':'private-args'})
                event('item/started', dict(**meta, item=tool))
                event('item/completed', dict(**meta, item=dict(**tool, status='completed', result={'content':[{'text':'private-output'}]})))
                event('item/completed', dict(**meta, item=dict(type='commandExecution',id='check',
                      command='/bin/zsh -lc "git status --short"', exitCode=1, aggregatedOutput='private-error')))
                choices = [dict(label='桌面端'),dict(label='iOS'),dict(label='网站')]
                send(dict(id='scope',method='item/tool/requestUserInput',params=dict(**meta,questions=[
                    dict(id='clients',question='客户端',multiSelect=True,options=choices),
                    dict(id='env',question='环境',options=[dict(label='预发布'),dict(label='生产')]),
                    dict(id='note',question='补充要求')])))
                reply=json.loads(next(sys.stdin))
                assert reply['id']=='scope' and reply['result']['answers']=={
                    'clients':{'answers':['桌面端','iOS']},'env':{'answers':['预发布']},'note':{'answers':['验证登录\n回归搜索']}},reply
                cli('bot','progress','发布','核对完成')
                complete(turn,text='已核对两端预发布环境')
                continue
            if prompt == 'fixture-native-approval':
                for rid in ['expired','first','second']:
                    send(dict(id=rid,method='item/commandExecution/requestApproval',params=dict(threadId=thread,
                        turnId=turn,command='git --version',reason=rid, availableDecisions=['accept','decline'])))
                event('serverRequest/resolved',dict(threadId=thread,requestId='expired'))
                decisions={'second':'decline','first':'accept'}
                while decisions:
                    line=next(sys.stdin,None)
                    if not line: raise SystemExit(0)
                    result=json.loads(line)
                    rid=result['id']
                    assert result['result']==dict(decision=decisions.pop(rid)),result
                    event('serverRequest/resolved',dict(threadId=thread,requestId=rid))
                complete(turn,text='approved')
                continue
            if prompt == 'fixture-native-question':
                send(dict(id='choice',method='item/tool/requestUserInput',params=dict(threadId=thread,turnId=turn,
                    questions=[dict(id='env',question='环境？',options=[dict(label='预发布'),dict(label='线上')])])))
                line=next(sys.stdin,None)
                if not line:
                    raise SystemExit(0)
                result=json.loads(line)
                assert result['id']=='choice' and '预发布' in str(result['result']),result
                complete(turn,text='same turn answered')
                continue
            if prompt == 'fixture-chat-history':
                page=cli('bot','context')
                earlier=cli('bot','context','--cursor',page['next'])
                ambient=cli('bot','context','--scope','ambient')
                attachment=ambient['items'][0]['attachments'][0]['id']
                log=cli('bot','context','--attachment',attachment)
                assert open(log['path']).read()==log['text']=='failure 42',log
                complete(turn,text=json.dumps(page['items']+earlier['items']+ambient['items']))
                continue
            if prompt == 'fixture-context':
                complete(turn,text=json.dumps(dict(thread=thread,chat=data['context'].get('chat'),channel=data['context'].get('channel'),
                    dispatcher=data['context'].get('dispatcher',False),history=data.get('jobs',[]))))
                continue
            if prompt in ('fixture-home', 'fixture-home-follow'):
                assert data['context']['home']
                assert cli('context').get('project_id') == data['context'].get('project')
                if prompt == 'fixture-home-follow':
                    assert 'recent' not in data and 'background' not in data
                    assert all('text' not in item for item in data.get('jobs',[]))
                    reports=[j for j in data.get('jobs',[]) if j['title']=='Tide 周报']
                    assert bool(reports)==bool(data['context'].get('project'))
                complete(turn,text=thread)
                continue
            if 'fixture-hold' in prompt:
                cli('bot','progress','Tide 周报','核对合入状态','--completed','6','--total','9','--next','导出 PDF')
                continue
            if '把 Tide 本周的改动整理成一页周报。' in prompt:
                cli('bot','progress','Tide 周报','已找到本周的 9 项改动')
                cli('bot','progress','Tide 周报','核对合入状态','--completed','6','--total','9','--next','整理周报')
                continue
            if '检查发布项 ' in prompt:
                text=prompt.splitlines()[0]
                cli('bot','progress',text,'核对依赖','--completed','3','--total','13')
                continue
            if '创建 Cala Test 3 项目并准备初始化' in prompt:
                cli('bot','progress','Cala Test 3 初始化','创建项目')
                for _ in range(80):
                    if any(j['title']=='定位 Radar' for j in cli('bot','jobs')['items']):
                        break
                    time.sleep(.08)
                else:
                    raise AssertionError('Expected a concurrent request')
                time.sleep(.2)
                cli('project','create','Cala Test 3','--space','personal')
                cli('bot','progress','Cala Test 3 初始化','初始化工作区')
                continue
            def frontend_call(tool, arguments):
                call_id=str(uuid.uuid4())
                request=dict(threadId=thread,turnId=turn,callId=call_id,tool=tool,arguments=arguments)
                send(dict(id=call_id,method='item/tool/call',params=request))
                line=next(sys.stdin,None)
                if line is None:  # Core was killed with this tool still pending.
                    raise SystemExit(0)
                reply=json.loads(line)
                assert reply['id']==call_id and 'result' in reply,reply
                item=reply['result']['contentItems'][0]
                assert item['type']=='inputText'
                return reply['result']['success'],item['text']
            try:
                if servers.get('cala_ui'):
                    complete(turn, text=with_frontend(thread,prompt,data,servers['cala_ui']))
                else:
                    complete(turn, text=run_bot(thread,prompt,data,dynamic,frontend_call if dynamic else None))
            except Exception:
                import traceback
                Path(os.environ['CALA_TEST_BOT_THREAD']+'.error').write_text(traceback.format_exc())
                raise
            continue
        if guide.startswith('Triage product feedback'):
            assert not server
            complete(turn,text=radar_decision(prompt,data,model,'codex'))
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
            url,_,images=prompt.split(' ',1)[1].partition('\n')
            exercise(server, preview_url=url)
            complete(turn,text='Preview verified\n'+images)
            continue
        if os.getenv('CALA_ROLE')=='commander' and prompt=='fixture-cli-hold':
            # A terminal will dispatch work through the paired executor.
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
            if os.getenv('CALA_ROLE') == 'worker':
                ctx = cli('context')
                assert ctx['role'] == 'worker'
                assert '403' in cli('task','dispatch','--commander',ctx['task_id'],'No',reject=True)
                assert cli('task','read')['entries']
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
        if prompt in ('approve', 'file', 'question', 'secret', 'multi', 'permissions', 'resolved','订单回归'):
            kinds = ['command','file'] if prompt == 'multi' else ['approve'] if prompt=='订单回归' else [prompt]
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
                elif prompt=='订单回归':
                    details.update(command='cala task read',cwd=os.getcwd(),reason='允许回归脚本读取测试数据吗？')
                else:
                    details.update(command='echo fixture', cwd=os.getcwd(), reason='Fixture approval')
                waiting[rid] = (turn, kind)
                send({'id':rid,'method':request_method,'params':details})
                if kind=='resolved':
                    waiting.pop(rid)
                    event('serverRequest/resolved',{'threadId':thread,'requestId':rid})
        elif prompt == 'computer-use':
            waiting['computer-use'] = (turn, prompt)
            send({'id':prompt, 'method':'mcpServer/elicitation/request', 'params':{
                'threadId':thread, 'turnId':turn, 'serverName':'cua_repl', 'mode':'form',
                'message':'Allow Computer Use to use "Electron"?',
                'requestedSchema':{'type':'object','properties':{}},
                '_meta':{'codex_approval_kind':'mcp_tool_call','tool_name':'get_app_state',
                         'tool_params':{'app':'com.github.Electron'},
                         'tool_params_display':[{'name':'app','display_name':'App','value':'Electron'}],
                         'persist':['session','always']}}})
        elif prompt == 'unsupported':
            waiting['unsupported'] = (turn,'unsupported')
            send({'id':'unsupported','method':'item/unsupported/request','params':{'threadId':thread,'turnId':turn}})
        elif prompt == 'wrong-thread':
            event('turn/completed', {'threadId':'child-thread','turn':{'id':turn,'status':'completed','items':[]}})
        elif prompt == 'failed':
            complete(turn,'failed')
        elif prompt not in ('hold','reject-steer'):
            threading.Thread(target=delayed,args=(turn,),daemon=True).start()
    elif method == 'turn/steer':
        if not turn or params['expectedTurnId'] != turn or prompt == 'reject-steer':
            send({'id':req['id'],'error':{'code':-32602,'message':'Turn no longer accepts steering'}})
            continue
        assert params['threadId'] == thread
        if params['input'][0]['text'] == 'fixture-burst':
            for i in range(1536):
                if i == 512:
                    respond(req, {'turnId':turn})
                event('item/agentMessage/delta', dict(threadId=thread, turnId=turn, itemId='msg', delta=str(i)))
            complete(turn, text='Burst complete')
            continue
        respond(req, {'turnId':turn})
        if prompt == 'fixture-scheduled-chat':
            assert params['input'][0]['text']=='report progress'
            bound=cli('schedule','list')['items'][0]
            assert '403' in cli('schedule','pause',bound['id'],reject=True)
            complete(turn,text='自动巡查完成')
            continue
        if prompt == 'fixture-recovery':
            # Only the first accepted steer reached the native transcript.
            if params['input'][0]['text'] == 'frontend allowed':
                event('item/started', {'threadId':thread,'turnId':turn,'item':{
                    'id':'echo','type':'userMessage','content':params['input']}})
            continue
        if '把 Tide 本周的改动整理成一页周报。' in prompt:
            assert '单独列出来' in params['input'][0]['text']
            cli('bot','progress','Tide 周报','已整理改动','--completed','9','--total','9')
            cli('bot','deliver','Tide 周报.md','--text','# Tide 周报\n本周合入 6 项，另有 3 项待评审。\n\n## 待评审\n- 验证码重发\n- 登录动效\n- 深色模式')
            complete(turn,text='本周共 9 项改动，6 项已合入，3 项待评审。待评审的三项已经单独列出。')
            continue
        complete(turn,text='Steered: '+params['input'][0]['text'])
    elif method == 'turn/interrupt':
        assert params['turnId'] == turn
        if prompt == 'reject compact stop':
            send({'id':req['id'],'error':{'code':-32000,'message':'already completed'}})
            event('item/completed',{'threadId':thread,'turnId':turn,'item':{'id':'c','type':'contextCompaction'}})
            complete(turn)
            continue
        respond(req,{})
        waiting.clear()
        complete(turn,'interrupted')
    elif method is None and req.get('id') in waiting:
        turn_id, kind = waiting.pop(req['id'])
        if kind == 'unsupported':
            assert req['error']['code'] == -32601
        elif kind == 'computer-use':
            assert req['result'] == {'action':'accept','content':None,'_meta':{'persist':'session'}}
            event('serverRequest/resolved',{'threadId':thread,'requestId':req['id']})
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

# Hold EOF until a reply is accepted during native history flush.
if prompt == 'fixture-retire' and os.environ.get('CALA_TEST_RETIRE_MARKER'):
    marker = Path(os.environ['CALA_TEST_RETIRE_MARKER'])
    marker.touch()
    for _ in range(int(os.environ.get('CALA_TEST_RETIRE_TICKS', 200))):
        if not marker.exists():
            break
        time.sleep(.01)
