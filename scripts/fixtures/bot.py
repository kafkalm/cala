"""Exercise the CLI as a model would in a real Cala Bot turn."""
import json
import os
from pathlib import Path
from delegation import cli as run, mcp


def with_frontend(thread, prompt, data, server):
    """The MCP server has window tools only, even if Task previews are enabled."""
    if not server:
        return run_bot(thread, prompt, data)
    with mcp(server) as rpc:
        assert 'tools' in rpc('initialize', dict(protocolVersion='2025-06-18'))['capabilities']
        tools = rpc('tools/list', {})['tools']
        assert all(t['name'].startswith('client_') for t in tools)
        def call(tool, args):
            response = rpc('tools/call', dict(name=tool, arguments=args))
            return not response.get('isError'), response['content'][0]['text']
        return run_bot(thread, prompt, data, tools, call)


def run_bot(thread, prompt, data, tools=(), call=None):
    def cli(argv, body=None, reject=False, **kwargs):
        options = [part for k,v in kwargs.items() for part in ('--'+k, v)]
        return run(*options, *argv, body=body, reject=reject)

    def ask(*questions, **options):
        cli(['bot','question','-'], dict(questions=questions, **options))
        return 'waiting'

    ctx = cli(['context'])
    assert ctx['role'] == 'bot' and ctx['flow_id'] and 'task_id' not in ctx
    context = data['context']
    assert ctx['flow_id'] == context['flow']
    if context.get('parent'):
        assert 'jobs' not in data and not context.get('dispatcher')
    question = data.get('question', '')
    if prompt == '  原样发送\nUser: 这也是原文  ':
        return 'verbatim'
    if '环境？' == question.split(' → ')[0] and 'option_ids' in prompt:
        assert '预发布' in question
        assert json.loads(prompt)['answers'][0]['option_ids']==['o0']
        return 'resumed after restart'
    if prompt=='fixture-private-key':
        assert '428' in cli(['provider','add','custom','Bot Gateway','--base-url','https://bot.example/v1','--protocol','messages'],reject=True)
        return 'waiting'
    if 'bot.example' in question:
        return 'bot provider '+json.loads(prompt)['provider_id']
    if prompt=='fixture-collaboration-bot':
        assert context['source_task'] and context['source_topic']
        source=next(p for p in cli(['provider','list'])['providers'] if p['name']=='Test Gateway')
        added=cli(['provider','add','custom','Bot Messages','--protocol','messages','--reuse-key-from',source['id']])
        assert added['protocol']=='messages' and 'claude' in added['agents']
        assert cli(['board'])['projects']
        assert cli(['task','read',context['source_task'],'--last'])['status']=='running'
        assert cli(['task','search','fixture-collaboration'])['items']
        draft=cli(['topic','create',context['project'],'Bot draft','--prompt','hello'])
        completed=cli(['topic','run',draft['id'],'--wait','--timeout','6'])
        assert completed['summary']=='Fixture completed',completed
        race=cli(['race','start','--topic',draft['id'],'--agent','codex','--agent','claude',
                  '--wait','--timeout','6','Compare the drafts'])
        assert len(race['entries'])==2 and all(e['status']=='completed' for e in race['entries'])
        assert '403' in cli(['race','choose',race['race_id'],'original'],reject=True)
        return 'verified draft'
    if 'fixture-cli' in prompt:
        assert cli(['bot','capabilities','workspace'])['routes']
        assert cli(['project','list'])
        return 'CLI verified'
    if prompt=='fixture-report':
        assert context['dispatcher']
        cli(['bot','delegate','Tide 周报','fixture-hold'])
        return '周报已交给后台。'
    if 'fixture-split' in prompt:
        cli(['bot','delegate','Tide 周报','fixture-hold'])
        cli(['bot','delegate','查找登录页','fixture-cli'])
        return '已分配两项工作。'
    if '整理周报，再找一下登录说明。' in prompt:
        cli(['bot','delegate','Tide 周报','把 Tide 本周的改动整理成一页周报。'])
        cli(['bot','delegate','登录说明','帮我找一下最新的登录说明。'])
        return '我会把已合入和待评审的改动分开列。'
    if '帮我找一下最新的登录说明。' in prompt:
        cli(['bot','progress','登录说明','查找历史交付'])
        cli(['bot','deliver','登录说明.md','--text','# 登录说明\n\n使用邮箱验证码登录。\n\n- 验证码有效期为十分钟\n- 一分钟后可重新发送'])
        return '找到了，最新版用邮箱验证码登录。'
    if '顺便帮我看下订单回归。' in prompt:
        cli(['bot','progress','订单回归','核对测试环境'])
        return ask(dict(text='这次回归用哪个环境？',options=['预发布环境','本地环境']),submit='继续')
    if '顺便看下 Cala Test 2 的订单回归。' in prompt:
        cli(['bot','progress','Orbit 订单回归','检查运行状态'])
        pending=cli(['bot','attention','--space','personal'])['items']
        item=next(j for j in pending if j['kind']=='approval')
        cli(['bot','link','-'],dict(taskId=item['task'],requestId=item['request']))
        return '请确认这项请求。'
    if '记住，周报按项目分组。' in prompt:
        cli(['memory','set','周报格式','按项目分组','--space','personal'])
        return '记住了，周报会按项目分组。'
    if '并行检查五个发布项。' in prompt:
        for name in ('桌面登录','移动端登录','验证码重发','账号关联','设备授权'):
            cli(['bot','delegate',name,'检查发布项 '+name])
        return '正在分别检查五个发布项。'
    if '这次回归用哪个环境？' in question:
        assert '"option_ids":["预发布环境"]' in prompt
        return '已选择预发布环境。'
    if '更新登录说明。' in prompt:
        file=cli(['bot','files','--query','登录说明'])['items'][0]
        cli(['bot','deliver',file['name'],'--text','# 登录说明\n\n重发间隔已改为 30 秒。','--previous',file['id']])
        return '已更新重发间隔。'
    if '看一下引用的是哪一版？' in prompt:
        ref=data['reference']
        item=json.loads(ref['question'])
        assert item['version']==1 and '一分钟后' in cli(['bot','file',item['id']])['text']
        return '这是第一版。'
    if '稍后打开登录页会话' in prompt or '稍后打开订单回归会话' in prompt:
        import time
        title='订单回归' if '稍后打开订单回归会话' in prompt else '登录页'
        topic=next(t for t in cli(['snapshot'])['topics'] if t['title']==title)
        cli(['bot','progress','打开'+title,'正在定位'])
        time.sleep(1.6)
        ok,response=call('client_reveal',dict(topic=topic['id']))
        assert not ok and json.loads(response)['status']=='failed'
        return '已保留当前页面。'
    if 'fixture-forward' in prompt:
        jobs=cli(['bot','jobs'])['items']
        if prompt.startswith('fixture-forward-blocked '):
            target=prompt.split()[1]
            assert all(j['id']!=target for j in jobs)
            assert 'same space and channel' in cli(['bot','forward',target],reject=True)
            cli(['bot','stop',target],reject=True)
            return '未转交'
        target=next(j for j in jobs if j['title']=='Tide 周报' and j['state']=='running')
        assert cli(['bot','forward',target['id'],'--anchor',target['anchor']])['status']=='queued'
        return '已转交'
    if 'fixture-later' in prompt:
        import time
        cli(['bot','progress','Brief','Review'])
        time.sleep(.8)
        return 'first completed'
    if 'fixture-next' in prompt:
        return 'next completed'
    if '保存草稿并导出说明' in prompt or '重试未完成的导出' in prompt:
        assert context['project']=='inspiration'
        topic=cli(['topic','create','inspiration','重试保留的草稿'])
        if 'recovery' not in context:
            return ''  # No response after the model turn.
        receipt=context['recovery']['priorOperations'][0]
        assert context['recovery']['request']=='保存草稿并导出说明'
        assert context['recovery']['messages']==['保存草稿并导出说明']
        assert cli(['operation','get',receipt['id']])['result']['id']==topic['id']
        cli(['bot','deliver','导出说明.md','--text','# 导出说明'])
        return '导出成功'
    if 'fixture-files' in prompt:
        name = 'Tide 周报.md'
        first = cli(['bot','deliver',name,'--text','## 初稿'])
        second = cli(['bot','deliver',name,'--text','## 周报\n已合入 6 项。','--previous',first['id']])
        assert second['series']==first['id'] and second['version']==2
        assert cli(['bot','file',first['id']])['text']=='## 初稿'
        assert cli(['bot','files','--series',first['id']])['items'][0]['id']==second['id']
        cli(['bot','deliver',name,'--text','conflict','--previous',first['id']],reject=True)
        return '周报已更新'
    if 'fixture-schedule' in prompt:
        core = cli(['schedule','create','Core check','--project','inspiration','--execution','new_session',
                    '--every','10','--paused','--prompt','hello'])
        assert core['owner']=='project' and not core['choice'] and not core['target_topic']
        assert cli(['schedule','delete',core['id']])['removed']
        schedule = cli(['bot','schedule','-'],body=dict(name='工作日简报',prompt='fixture-brief',zone='Asia/Shanghai',
                                                       time='09:30',days=[1,2,3,4,5],enabled=False))
        assert schedule['id']==cli(['bot','schedules'])['items'][0]['id']
        assert cli(['schedule','get',schedule['id']])==schedule
        return '已保存'
    if 'fixture-brief' in prompt:
        assert context['schedule'] and not context.get('client') and not tools
        error=cli(['bot','question','-'],dict(questions=[dict(text='环境？')]),reject=True)
        assert 'No return channel' in error,error
        cli(['bot','schedule','-'],body=dict(id=context['schedule'],enabled=True),reject=True)
        cli(['schedule','resume',context['schedule']],reject=True)
        cli(['schedule','run',context['schedule']],reject=True)
        cli(['bot','deliver','简报.md','--text','# 今天\n已整理。'])
        return '简报已交付'
    if '分别导出所有发行记录' in prompt:
        for i in range(1,67):
            cli(['bot','deliver',f'版本 {i:02d} 发布记录.md','--text',f'# 版本 {i:02d}\n\n发布记录'])
        return '已交付 66 份发布记录。'
    state = Path(os.environ['CALA_TEST_BOT_THREAD'])
    assert '<client>' not in prompt and 'Client result:' not in prompt
    catalog = {tool['name']: tool['inputSchema'] for tool in tools}
    if context.get('client'):
        assert 'id' not in context['client']
        assert not any(k in context['client'] for k in ('views','connections','origin','order'))
        assert 'options' not in str(context['client'])
        assert all(schema.get('additionalProperties') is False for schema in catalog.values())
    def result(tool, **args):
        assert tool in catalog, catalog
        ok, raw = call(tool, args)
        receipt = json.loads(raw)
        assert ok == (receipt.get('status','applied') == 'applied'), receipt
        return receipt
    if '设置深色' in prompt or '设置浅色' in prompt or '连续操作' in prompt:
        initial = result('client_settings',key='theme')
        assert initial['current'] == context['client']['settings']['theme']
        assert 'dark' in initial['options']
        value = 'light' if '设置浅色' in prompt else 'dark'
        assert not call('client_settings', dict(key='theme',value='neon'))[0]
        assert not call('client_settings', dict(key='theme',value=value,action='navigate'))[0]
        assert not call('client_settings', dict(key='unknown'))[0]
        receipt = result('client_settings',key='theme',value=value)
        if receipt['status']=='applied':
            assert receipt['actual'] == value
            assert result('client_settings',key='theme')['current']==value
            assert cli(['context'])['flow_id']==receipt['flow']
        if '连续操作' in prompt:
            assert 'radar' in catalog['client_navigate']['properties']['view']['enum']
            assert not call('client_navigate',dict(view='radar'))[0]
            assert not call('client_navigate',dict(view='unknown'))[0]
            receipt = result('client_navigate',view='radar',project='inspiration')
            assert receipt['actual']==dict(view='radar',project='inspiration')
        return '已核对界面结果 ' + receipt['status']
    if '打开 Cala Test Radar' in prompt:
        project = next(p for p in cli(['snapshot'])['projects'] if p['name']=='Cala Test')
        receipt=result('client_navigate', view='radar', project=project['id'])
        assert receipt['actual']==dict(view='radar',project=project['id'])
        return '已核对界面结果 ' + receipt['status']
    if '打开它的 Radar' in prompt:
        source=next(j['flow'] for j in data['jobs'] if j['title']=='Cala Test 3 初始化')
        cli(['bot','progress','定位 Radar','等待项目创建'])
        cli(['bot','wait',ctx['flow_id']],reject=True)
        data=cli(['bot','wait',source,'--until','project'])
        assert data['ready'] and data['state']=='running' and len(data['objects'])==1,data
        project=data['objects'][0]
        assert project['name']=='Cala Test 3' and project['kind']=='project'
        receipt=result('client_navigate',view='radar',project=project['id'])
        assert receipt['actual']==dict(view='radar',project=project['id'])
        return '已打开 Cala Test 3 的 Radar。'
    if '新建 Cala Test 2' in prompt:
        project = cli(['project','create','Cala Test 2','--space','personal'])
        receipt = result('client_navigate', view='radar', project=project['id'])
        assert receipt['actual']==dict(view='radar',project=project['id'])
        return 'Cala Test 2 Radar opened'
    if '打开登录页会话' in prompt:
        snapshot = cli(['snapshot'])
        topic = next(t for t in snapshot['topics'] if t['title']=='登录页')
        task = next(t for t in snapshot['tasks'] if t['topic_id']==topic['id'])
        receipt = result('client_reveal', task=task['id'])
        assert receipt['actual']['task']==task['id'] and receipt['actual']['topic']==topic['id']
        return 'Login session opened'
    if '连接 Slack' in prompt:
        receipt = result('client_connect', service='slack')
        return '已核对界面结果 ' + receipt['status']
    if '连接 Lark' in prompt:
        receipt=result('client_connect', service='lark')
        return '已核对界面结果 ' + receipt['status']
    if '连接飞书' in prompt:
        cli(['connector','installations'])
        receipt=result('client_connect', service='feishu')
        if receipt['status']=='cancelled':
            assert not call('client_connect',dict(service='feishu'))[0]
            assert '401' in cli(['project','list'],reject=True)
            # A cancelled turn must never leave another question pending.
            assert '401' in cli(['bot','question','-'],dict(questions=[dict(text='Retry?')]),reject=True)
            return 'cancelled'
        return '已核对界面结果 ' + receipt['status']
    if '更改管家' in prompt:
        receipt=result('client_bot_agent',agent='codex',model='fixture-worker')
        assert receipt['actual']==dict(agent='codex',model='fixture-worker')
        return 'next agent saved'
    if '仅输出文本' in prompt:
        return '<client>{"action":"set","key":"theme","value":"dark"}</client>'
    if '把发布清单按完成情况列出来。' in prompt:
        return ('**发布清单**\n\n- [x] 合入登录修复\n- [ ] 检查退款流程\n\n'
                '![回归截图](./refund.png) · [本地日志](./report.txt) · [文档](https://example.com/docs)\n'
                '保留 <em>原文</em> 和 `[x]`，次日复查。')
    if '按项目列出本周的进度。' in prompt:
        return '**本周进度**\n\n- Tide 已合入 6 项\n- Orbit 已完成回归\n\n用 `cala project list` 查详情。\n\n[查看说明](https://example.com/guide)'
    if '无窗口' in prompt:
        assert not context.get('client')
        if call:
            assert not call('client_settings',dict(key='theme',value='dark'))[0]
        return 'no tools'
    if '记住偏好' in prompt:
        import uuid
        key = str(uuid.uuid4())
        body = dict(scope='project',owner='inspiration',key='color',value='ocean blue',kind='preference')
        result=cli(['api','PUT','/v1/bot/memory','-'], body, key=key, reason='explicit preference')
        assert result['changed']
        assert cli(['api','PUT','/v1/bot/memory','-'], body, key=key)==result
        assert cli(['operation','get',key])['state']=='finished'
        return 'stored'
    if '回忆偏好' in prompt or '隔离检查' in prompt:
        recall=data.get('recall', {})
        assert ('ocean blue' in str(recall))==('回忆偏好' in prompt), recall
        return 'recall ok'
    if '处理需要我' in prompt:
        group=cli(['bot','capabilities','tasks'])
        assert any('respond' in r['path'] for r in group['routes'])
        attention=cli(['bot','attention','--space','personal'])
        assert attention['total']==3 and attention['requires_user']==2, attention
        for item in attention['items']:
            answer=dict(response=dict(kind='question',answers=[dict(question_id='q0',text='Blue')]))
            if item['kind']=='approval':
                answer=dict(response=dict(kind='approval',action_id='accept'))
            public=item['kind']=='question'
            result=cli(['task','respond',item['task'],item['request'],'-'],answer,
                       reject=not public,reason='color preference' if public else 'test rejection')
            if not public:
                assert '403' in result, result
        assert cli(['api','GET','/v1/bot/attention?space=personal'])['total']==2
        return 'one answered'
    if '配置审核' in prompt or 'Apply this change?' in question:
        topic = next(t for t in cli(['snapshot'])['topics'] if t['title']=='Login')
        body = dict(topic_id=topic['id'],title='Reviewed',prompt='question',permission_mode='ask_for_approval')
        if '配置审核' in prompt:
            assert '428' in cli(['task','create','-'],body,reject=True)
            if call:
                assert not call('client_settings',dict(key='theme',value='dark'))[0]
            return 'awaiting review'
        assert '"option_ids":["approve"]' in prompt
        if not context.get('client') and call:
            assert not call('client_settings',dict(key='theme',value='dark'))[0]
        assert cli(['task','create','-'],body)['title']=='Reviewed'
        return 'confirmed once'
    if '修改设置' in prompt:
        assert cli(['api','PATCH','/v1/git/worktrees','-'],dict(fetch_before_create=True))['fetch_before_create']
        assert cli(['api','PATCH','/v1/projects/inspiration/radar','-'],dict(auto_start=True))['auto_start']
        assert cli(['project','set','inspiration','-'],dict(default_model='fixture-worker'))['default_model']=='fixture-worker'
        assert '403' in cli(['api','GET','/v1/pairing/code'],reject=True)
        return 'settings ok'
    if '新建 Cala Test' in prompt:
        state.write_text(thread)
        cli(['snapshot'])
        cli(['project','create','Cala Test','--space','personal'])
        return ask(dict(text='首版用哪种登录方式？',options=['邮箱验证码','手机验证码']),
                   prompt='Cala Test / 登录页',submit='开始执行')
    if '首版用哪种登录方式' in question:
        assert thread == state.read_text()
        assert '"option_ids":["邮箱验证码"]' in prompt
        project = next(p for p in cli(['snapshot'])['projects'] if p['name']=='Cala Test')
        result = cli(['topic','start',project['id'],'登录页','--prompt','做邮箱验证码登录页'])
        topic = result['topic']['id']
        cli(['bot','link','-'],dict(topicId=topic))
        cli(['bot','link','-'],dict(taskId=result['task']['id']))
        cli(['bot','link','-'],dict(taskId='missing'),reject=True)
        return '已创建登录页'
    if '错误恢复' in prompt:
        return ''  # No response after the model turn.
    if '去登录页' in prompt:
        topic=next(t for t in cli(['snapshot'])['topics'] if t['title']=='登录页')
        receipt=result('client_reveal',topic=topic['id'])
        assert receipt['actual']['topic']==topic['id']
        return '已核对界面结果 ' + receipt['status']
    if '多项' in prompt:
        return ask(dict(picker='project',text='项目'),dict(picker='agent',text='Agent'),
                   dict(text='范围',options=['登录','注册'],mode='multiple'),dict(text='标题'),submit='提交')
    return '已收到'
