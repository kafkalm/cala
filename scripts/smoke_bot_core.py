"""Bot integration via a real local Core and CLI. Only the model is a fixture."""
import json
import base64
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]


def wait(read):
    for _ in range(160):
        result = read()
        if result:
            return result
        time.sleep(.05)
    raise AssertionError('timeout waiting for ' + repr(read))


with tempfile.TemporaryDirectory(prefix='cala-steward-') as tmp:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    base = f'http://127.0.0.1:{port}'
    env = dict(os.environ, CALA_DATA_DIR=tmp, CALA_TOKEN=str(uuid.uuid4()),
               CALA_LISTEN=f'127.0.0.1:{port}', CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'),
               CALA_RUN_TIMEOUT_SECS='2',  # Legacy setting must not cut off Bot turns.
               CALA_TEST_BOT_THREAD=str(Path(tmp)/'thread'),
               CALA_TEST_BOT_PROCESSES=str(Path(tmp)/'processes'), PI_CODING_AGENT_DIR=str(Path(tmp)/'pi-home'))

    agents=('codex','claude','opencode','agy','pi','dsh')
    for name in agents[1:]:
        launcher=Path(tmp)/name
        launcher.symlink_to(ROOT/'scripts/fixtures/other_agent.py')
        env['CALA_'+name.upper()+'_BIN']=str(launcher)

    def api(path, body=None, method=None, status=200, operation=None):
        req = urllib.request.Request(base+'/v1/'+path,
                                     data=None if body is None else json.dumps(body).encode(),
                                     headers={'Authorization': 'Bearer '+env['CALA_TOKEN'],
                                              'Content-Type': 'application/json'}, method=method)
        if operation:
            req.add_header('Idempotency-Key',operation)
        try:
            response = urllib.request.urlopen(req, timeout=8)
        except urllib.error.HTTPError as err:
            response = err
        with response:
            payload = response.read()
            assert response.status == status, (path, response.status, payload)
            return json.loads(payload)

    def start():
        def ready():
            try:
                return api('spaces')
            except urllib.error.URLError:
                return False
        p = subprocess.Popen([str(ROOT/'target/debug/cala-core')],env=env)
        wait(ready)
        return p

    def send(text, project='inspiration', **kwargs):
        data = dict(text=text, id=str(uuid.uuid4()), space='personal',project=project,**kwargs)
        result = api('bot/send', data)
        assert api('bot/send', data) == result
        return result['flow']

    def finished(flow, expected):
        def latest():
            row = api('workspace/activity?flow='+flow)['items'][0]
            return row if row['state']!='running' else None
        row = wait(latest)
        assert row['text']==expected, row

    process = start()
    try:
        for name in agents:
            flow = send('fixture-cli', agent=name, provider_id='native-'+name)
            finished(flow, 'CLI verified')
            if name == 'agy':
                # A crashed ACP process may leave its workspace on disk.
                workspace = Path(tmp) / 'bot' / flow
                workspace.mkdir()
                (workspace / 'AGENTS.md').write_text('stale')
            finished(send('fixture-cli', flow=flow), 'CLI verified')
            if name == 'agy':
                assert not workspace.exists()
            options = dict(reasoning_effort='low') if name == 'codex' else {}
            finished(send('  原样发送\nUser: 这也是原文  ', agent=name, provider_id='native-'+name, **options), 'verbatim')
            first,reply,new=[row.split() for row in (Path(tmp)/'processes').read_text().splitlines()[-3:]]
            assert first[:2]==reply[:2] and first[1]!=new[1], (name,first,reply,new)
            assert (first[0]==new[0])==(name!='claude'), (name,first,new)
            assert len({first[2],reply[2],new[2]})==3
            assert not Path(first[2]).exists()
            if name=='claude':
                assert (Path(tmp)/'thread.flushed').exists()
        print('PASS: injected Bot CLI across ' + ', '.join(agents))
        chats=[]
        for room in ['room-a','room-a','room-b']:
            flow=send('fixture-text-chat',home=True,feishu=dict(conversation=room))
            finished(flow,'环境？')
            assert not api('workspace/activity?flow='+flow+'&tab=pending')['items']
            chats.append(flow)
        assert chats[0]==chats[1]!=chats[2]
        print('PASS: duplex text chat resumes by conversation without waiting for a form')
        # The old dispatcher already owns a native thread for this topic.
        channel=dict(address=dict(platform='feishu',account='default',conversation='topic'),
                     methods=['send','receive'])
        def context(**extra):
            flow=send('fixture-context',**extra)
            def read():
                row=api('workspace/activity?flow='+flow)['items'][0]
                return json.loads(row['text']) if row['state']=='idle' else None
            return flow,wait(read)
        topic,old=context(channel=channel,home=True)
        assert old['dispatcher']
        channel['routing']='session'
        bound,current=context(channel=channel,home=True)
        assert bound==topic and current['thread']==old['thread'] and not current['dispatcher']
        flow = send('记住偏好')
        finished(flow, 'stored')
        writes = api('bot/operations?flow='+flow)['items']
        assert len(writes)==1 and writes[0]['reason']=='explicit preference' and writes[0]['status']==200
        assert 'ocean blue' not in str(writes)
        process.terminate()
        process.wait(timeout=8)
        process = start()
        _,local=context(flow=topic)
        assert local['channel'] is None and not local['dispatcher']
        bound,resumed=context(channel=channel,reasoning_effort='high')
        assert bound==topic and resumed['thread']==local['thread']==old['thread']
        assert not resumed['dispatcher']
        print('PASS: topic claims its existing thread and stays bound across restart and a Cala follow-up')
        finished(send('回忆偏好'), 'recall ok')
        finished(send('隔离检查',None), 'recall ok')
        saved = api('bot/memory?project=inspiration&q=color')['items'][0]
        assert saved['flow']==flow and saved['value']=='ocean blue'
        change = dict(scope='project',owner='inspiration',key='color',value='green',kind='preference')
        api('bot/memory', change, 'PUT', 400)
        new = api('bot/memory',dict(change,expected=saved['revision']),'PUT')
        assert not api('bot/memory/'+str(saved['revision']),method='DELETE')['forgotten']
        assert api('bot/memory/'+str(new['revision']),method='DELETE')['forgotten']
        finished(send('隔离检查'), 'recall ok')

        # Native question, approval and private request, all outstanding at the same time.
        topic = api('topics',dict(project_id='inspiration',title='Login'))['id']
        for kind in ('question','approve','secret'):
            task = api('tasks',dict(topic_id=topic,title=kind,prompt=kind))
            api('tasks/'+task['id']+'/run',{})
        attention = 'bot/attention?space=personal'
        wait(lambda: api(attention)['total']==3)
        flow = send('处理需要我')
        finished(flow, 'one answered')
        assert sorted(i['kind'] for i in api(attention)['items'])==['approval','private']
        writes=api('bot/operations?flow='+flow)['items']
        assert sorted(x['status'] for x in writes)==[200,403,403]
        decision=api('workspace/activity?tab=decisions&project=inspiration')['items'][0]['data']
        assert decision['actor']=='bot' and decision['flow']==flow
        assert decision['operation']==next(x['id'] for x in writes if x['status']==200)
        client = dict(id=str(uuid.uuid4()),settings=dict(theme=dict(current='light',options=['light','dark'])))
        queue = 'bot/client-actions?client_id='
        for choice in ['decline', 'approve']:
            flow = send('配置审核',client=client)
            def pending_review():
                rows = api('workspace/activity?flow='+flow+'&tab=pending')['items']
                return rows[0] if rows else None
            request = wait(pending_review)
            assert api('bot/watches')['pending']==1
            assert not any(t['title']=='Reviewed' for t in api('snapshot')['tasks'])
            action = dict(id=request['id'],reply=dict(kind='question',answers=[dict(question_id='q1',option_ids=[choice])]))
            assert api('bot/actions',action)==api('bot/actions',action)
            if choice=='approve':
                # This headless answer must not restore the original device.
                finished(flow,'confirmed once')
                assert api(queue+client['id'])=={'items':[],'active':False}
                assert len([t for t in api('snapshot')['tasks'] if t['title']=='Reviewed'])==1
            else:
                assert not api('bot/operations?flow='+flow)['items']
        def approve(item, action, status=200):
            return api('bot/actions',dict(id=item['id'],reply=dict(kind='approval',action_id=action)),status=status)
        for agent in ('claude','agy','opencode','codex'):
            flow=send('fixture-native-approval',agent=agent,provider_id='native-'+agent)
            def pending_approval():
                latest=api('workspace/activity?flow='+flow)['items'][0]
                assert latest['state'] in ('waiting','running'), (agent,latest['text'])
                return latest if latest['pending'] and latest['text']!='expired' else None
            item=wait(pending_approval)
            assert item['data']['interaction']['kind']=='approval'
            approve(item, 'invented', 400)
            if agent=='codex':
                wait(lambda: [i['text'] for i in api('workspace/activity?flow='+flow+'&tab=pending')['items']]==['second','first'])
                item=pending_review()
                assert approve(item,'decline')==approve(item,'decline')
                item=wait(pending_review)
                assert item['text']=='first' and item['state']=='waiting'
            approve(item, 'accept' if agent in ('claude','codex') else 'option:once')
            finished(flow,'approved')
            assert pending_review() is None
        expired_flow=send('fixture-native-approval',agent='codex',provider_id='native-codex')
        flow=expired_flow
        stale=wait(pending_review)
        print('PASS: native approvals, concurrent decisions, withdrawals and invalid actions')
        for agent,cancel in [('codex',False),('claude',False),('codex',True)]:
            flow=send('fixture-native-question',agent=agent,provider_id='native-'+agent)
            request=wait(pending_review)
            assert request['data']['interaction']['questions'][0]['text']=='环境？'
            if cancel:
                api('bot/actions',dict(id=request['id'],cancel=True))
                wait(lambda:api('workspace/activity?flow='+flow)['items'][0]['state']=='stopped')
            else:
                action=dict(id=request['id'], reply=dict(kind='question',answers=[dict(question_id='q0',option_ids=['o0'])]))
                assert api('bot/actions',action)==api('bot/actions',action)
                finished(flow,'same turn answered')
        flow=send('fixture-native-question',agent='codex',provider_id='native-codex')
        request=wait(pending_review)
        process.terminate()
        process.wait(timeout=8)
        process=start()
        assert pending_review()['id']==request['id']
        assert approve(stale,'accept')['status']=='cancelled'
        assert not api('workspace/activity?flow='+expired_flow+'&tab=pending')['items']
        action=dict(id=request['id'], reply=dict(kind='question',answers=[dict(question_id='q0',option_ids=['o0'])]))
        api('bot/actions',action)
        finished(flow,'resumed after restart')
        print('PASS: Codex and Claude native questions, same-turn answers, duplicates, cancellation and restart')
        for name in ('cancel','answer'):
            flow=send('fixture-private-key',agent='codex',provider_id='native-codex')
            request=wait(pending_review)
            form=request['data']['interaction']
            assert form['questions'][0]['secret'] and 'bot.example' in request['text']
            action=dict(id=request['id'])
            if name=='cancel':
                action['cancel']=True
                assert api('bot/actions',action)['status']=='cancelled'
                assert all(p['name']!='Bot Gateway' for p in api('providers')['providers'])
                continue
            secret=str(uuid.uuid4())
            action['reply']=dict(kind='question',answers=[dict(question_id='q0',text=secret)])
            result=api('bot/actions',action)
            assert result==api('bot/actions',action)
            provider=result['answer']['provider_id']
            finished(flow,'bot provider '+provider)
            assert (Path(tmp)/'model-keys'/provider).read_text()==secret
            assert not any(secret.encode() in f.read_bytes() for f in Path(tmp).glob('cala.sqlite*'))
        print('PASS: private Bot key submission, cancellation, replay and redacted history')
        finished(send('修改设置'), 'settings ok')
        assert api('git/worktrees')['fetch_before_create']
        assert api('projects/inspiration/radar')['auto_start']

        flow = send('设置深色',client=client)
        item = api(queue+client['id']+'&wait=true')['items'][0]
        assert api('bot/watches')['pending']==0
        assert api(queue+str(uuid.uuid4()))['items']==[]
        route = 'bot/client-actions/'+item['id']
        ack = dict(client_id=client['id'],status='applied',actual='dark')
        api(route,dict(ack,client_id=str(uuid.uuid4())),status=400)
        api(route,dict(ack,actual='light'),status=400)
        assert api(queue+client['id'])['items']==[item]
        assert api(route,ack)==api(route,ack)
        finished(flow,'已核对界面结果 applied')
        assert not api(queue+client['id'])['items']
        # A new turn can come from another device. Codex restores the definitions,
        # but settings, the active window and completion must come from this turn.
        mobile=dict(id=str(uuid.uuid4()),settings=dict(theme=dict(current='dark',options=['dark','light'])))
        assert send('设置浅色',client=mobile,flow=flow)==flow
        item=wait(lambda: api(queue+mobile['id'])['items'])[0]
        assert not api(queue+client['id'])['items']
        api('bot/client-actions/'+item['id'],dict(client_id=mobile['id'],status='applied',actual='light'))
        finished(flow,'已核对界面结果 applied')
        finished(send('无窗口',flow=flow),'no tools')
        finished(send('仅输出文本',client=client),'<client>{"action":"set","key":"theme","value":"dark"}</client>')
        assert not api(queue+client['id'])['items']
        # In one model turn, inspect choices, reject invalid arguments, change
        # theme, read it back, execute CLI, navigate and see the actual project.
        for name in agents:
            flow=send('连续操作',agent=name,provider_id='native-'+name,client=dict(client,views=['kanban','radar']))
            for action,actual in [('set','dark'),('navigate',dict(view='radar',project='inspiration'))]:
                item=wait(lambda: api(queue+client['id'])['items'])[0]
                assert item['flow']==flow and item['effect']['action']==action, item
                current=api('workspace/activity?flow='+flow)['items'][0]
                assert current['state']=='running' and current['pending'],current
                route='bot/client-actions/'+item['id']
                reply=dict(ack,actual=actual)
                receipt=api(route,reply)
                assert receipt==api(route,reply) and receipt['actual']==actual
            finished(flow,'已核对界面结果 applied')
            assert [i['kind'] for i in api('workspace/activity?flow='+flow)['items']]==['show','client','client','user']
        print('PASS: same-turn Frontend Tools and CLI across '+', '.join(agents))
        flow=send('更改管家',client=dict(client,agent_selection=True))
        item=wait(lambda: api(queue+client['id'])['items'])[0]
        route='bot/client-actions/'+item['id']
        api(route,dict(ack,actual=dict(agent='codex')),status=400)
        api(route,dict(ack,actual=dict(agent='codex',model='fixture-worker')))
        finished(flow,'next agent saved')
        # A dropped process cannot leave an executable command behind.
        flow=send('设置深色',client=client)
        item=wait(lambda: api(queue+client['id'])['items'])[0]
        process.kill()
        process.wait(timeout=8)
        process=start()
        assert api(queue+client['id'])=={'items':[],'active':False}
        assert api('bot/client-actions/'+item['id'],ack)['status']=='interrupted'
        assert api('workspace/activity?flow='+flow)['items'][0]['state']=='interrupted'
        # A thread originally created without any client can later use one.
        flow=send('无窗口')
        finished(flow,'no tools')
        send('设置深色',client=client,flow=flow)
        item=wait(lambda: api(queue+client['id'])['items'])[0]
        api('bot/client-actions/'+item['id'],dict(client_id=client['id'],status='failed',error='User changed devices'))
        finished(flow,'已核对界面结果 failed')
        # A navigation receipt alone cannot claim an external account was connected.
        flow = send('连接飞书', client=dict(client, connections=['feishu']))
        item = wait(lambda: api(queue+client['id'])['items'])[0]
        result = api('bot/client-actions/'+item['id'],dict(ack,actual='connected'))
        assert result['status']=='failed', result
        finished(flow,'已核对界面结果 failed')
        flow = send('连接 Lark', client=dict(client, connections=['feishu','lark']))
        item = wait(lambda: api(queue+client['id'])['items'])[0]
        assert item['effect']['service']=='lark' and item['effect']['draft']=='lark'
        result = api('bot/client-actions/'+item['id'],dict(ack,actual='connected'))
        assert result['status']=='failed', result
        finished(flow,'已核对界面结果 failed')
        flow = send('连接 Slack', client=dict(client, connections=['feishu','slack']))
        item = wait(lambda: api(queue+client['id'])['items'])[0]
        assert item['effect']['service']=='slack' and uuid.UUID(item['effect']['draft'])
        result = api('bot/client-actions/'+item['id'],dict(ack,actual='connected'))
        assert result['status']=='failed', result
        finished(flow,'已核对界面结果 failed')
        flow = send('连接飞书', client=dict(client, connections=['feishu']))
        item = api(queue+client['id']+'&wait=true')['items'][0]
        route='bot/client-actions/'+item['id']
        cancelled=api(route,dict(client_id=client['id'],status='cancelled'))
        assert cancelled['status']=='cancelled' and api(route,dict(ack,actual='connected'))==cancelled
        wait(lambda: not api(queue+client['id']+'&wait=true')['active'])
        rows=api('workspace/activity?flow='+flow)['items']
        assert rows[0]['state']=='idle' and [r['kind'] for r in rows]==['client','user'],rows
        print('PASS: CLI, scoped memory, restart, correction, forget, delegated questions, approval boundaries, settings and client receipts')

        def job(flow):
            return next(j for j in api('workspace/activity?tab=chat&flow='+flow)['jobs'] if j['id']==flow)
        a=send('fixture-hold')
        wait(lambda: job(a)['progress'])
        time.sleep(2.4)
        finished(send('fixture-cli'), 'CLI verified')
        assert job(a)['state']=='running' and job(a)['progress']['completed']==6
        send('只列已合入的改动',flow=a,appendTo=a)
        finished(a,'Steered: 只列已合入的改动')
        assert api('workspace/activity?flow='+a)['items'][1]['data']['dispatch']=='delivered'
        split=send('fixture-split')
        finished(split,'已分配两项工作。')
        children=api('workspace/activity?tab=chat&flow='+split)['jobs']
        assert len(children)==3 and children[0]['split']
        left,right=children[1]['id'],children[2]['id']
        finished(right,'CLI verified')
        wait(lambda: job(left)['progress'])
        room=dict(conversation='room-a',interactive=True,source='bot')
        finished(send('fixture-forward-blocked '+left,feishu=room),'未转交')
        finished(send('fixture-forward'),'已转交')
        finished(left,'Steered: fixture-forward')
        chat=send('fixture-hold',feishu=room)
        wait(lambda: job(chat)['progress'])
        finished(send('fixture-forward-blocked '+chat),'未转交')
        finished(send('fixture-forward-blocked '+chat,feishu=dict(room,conversation='room-b')),'未转交')
        assert [i['kind'] for i in api('workspace/activity?flow='+chat)['items']]==['user']
        finished(send('fixture-forward',feishu=dict(room,source='user')),'已转交')
        finished(chat,'Steered: fixture-forward')
        chat=send('fixture-hold',feishu=room)
        wait(lambda: job(chat)['progress'])
        send('手动补充',flow=chat,appendTo=chat)
        finished(chat,'Steered: 手动补充')
        assert api('connectors/feishu/requests/'+chat)['reply']=='Steered: 手动补充'
        print('PASS: Bot relays stay in one channel and explicit user follow-ups can cross channels')
        held=send('fixture-hold')
        other=send('fixture-hold')
        wait(lambda: job(held)['progress'] and job(other)['progress'])
        assert api('bot/jobs/'+held+'/stop',{})['state']=='stopping'
        wait(lambda: job(held)['state']=='stopped')
        assert job(other)['state']=='running'
        api('bot/jobs/'+other+'/stop',{})
        wait(lambda: job(other)['state']=='stopped')
        no_steer=send('fixture-later',agent='claude')
        wait(lambda: job(no_steer)['progress'])
        send('fixture-next',flow=no_steer,appendTo=no_steer)
        finished(no_steer,'next completed')
        assert [r['text'] for r in api('workspace/activity?flow='+no_steer)['items'] if r['kind']=='show']==['next completed','first completed']
        print('PASS: concurrent messages, delegation, progress, steering, per-job cancellation and non-steering continuation')
        # The correction follows the second submission, but belongs to the first turn.
        failed=send('fixture-hold')
        wait(lambda: job(failed)['progress'])
        send('保存草稿并导出说明',flow=failed)
        send('只列 iOS',flow=failed,appendTo=failed)
        wait(lambda:job(failed)['state']=='error')
        seq=job(failed)['latest']
        # A new turn intentionally repeats the same write with a *new* key.
        # The previous draft must survive and its ID must be returned.
        send('重试未完成的导出',project=None,flow=failed,retryOf=seq)
        finished(failed,'导出成功')
        drafts=[t for t in api('snapshot')['topics'] if t['title']=='重试保留的草稿']
        assert len(drafts)==1
        retry=job(failed)['anchor']
        def draft_receipt():
            result=api('bot/jobs/'+failed+'/wait?until=topic&anchor='+retry)
            assert result['ready'] and [o['id'] for o in result['objects'] if o['kind']=='topic']==[drafts[0]['id']],result
        draft_receipt()
        api('bot/send',dict(id=str(uuid.uuid4()),flow=failed,text='stale retry',retryOf=seq),status=400)
        finished(send('fixture-cli',flow=failed),'CLI verified')
        assert not api('bot/jobs/'+failed+'/wait?until=topic')['ready']
        draft_receipt()
        print('PASS: queued retry keeps its own corrections and receipts, including after reuse')
        delivered=send('fixture-files')
        finished(delivered,'周报已更新')
        files=api('bot/files?project=inspiration&type=text/markdown&q=Tide')['items']
        assert len(files)==1 and files[0]['version']==2 and files[0]['flow']==delivered,files
        versions=api('bot/files?series='+files[0]['series'])['items']
        assert [v['version'] for v in versions]==[2,1]
        assert base64.b64decode(api('bot/files/'+versions[1]['id'])['data']).decode()=='## 初稿'
        finished(send('fixture-schedule',client=client),'已保存')
        schedule=api('bot/schedules')['items'][0]
        assert schedule['enabled']==False and schedule['project']=='inspiration'
        key=schedule['id']
        operation=str(uuid.uuid4())
        run=api('bot/schedules/'+key+'/run',{},operation=operation)['flow']
        finished(run,'简报已交付')
        assert api('bot/schedules/'+key+'/run',{},operation=operation)['flow']==run
        assert len(api('bot/schedules/'+key+'/runs')['items'])==1
        assert api('bot/schedules/'+key+'/runs')['items'][0]['file']==api('bot/files')['items'][0]['id']
        saved=api('bot/schedules',dict(id=key,time='10:30',updated=schedule['updated']))
        assert api('bot/schedules/next?days=1,2,3,4,5&zone=Asia/Shanghai&time=10:30')['next']==saved['next']
        api('bot/schedules',dict(id=key,time='13:00',updated=schedule['updated']),status=400)
        api('bot/agent',dict(selection=dict(agent='codex')),'PUT')
        home=send('fixture-home',home=True)
        wait(lambda: job(home)['state']=='idle')
        thread=api('workspace/activity?flow='+home)['items'][0]['text']
        assert send('fixture-split',home=True)==home
        finished(home,'已分配两项工作。')
        anchor=job(home)['anchor']
        assert anchor!=home
        children=[j for j in api('workspace/activity?tab=chat&flow='+home)['jobs'] if j['parent']==home]
        assert len(children)==2 and all(j['anchor']==anchor for j in children),children
        held,done=[j['id'] for j in children]
        wait(lambda: job(held)['progress'])
        finished(done,'CLI verified')
        # Opening a project on another computer keeps the same Bot thread.
        assert send('fixture-home-follow',None,home=True,host=uuid.uuid4().hex)==home
        finished(home,thread)
        assert job(held)['state']=='running' and job(held)['anchor']==anchor
        assert not job(home)['split'] and job(home)['anchor']!=anchor
        api('bot/jobs/'+held+'/stop',dict(anchor=anchor))
        wait(lambda: job(held)['state']=='stopped')
        assert api('bot/jobs/'+home+'/wait?anchor='+anchor)['state']=='stopped'
        assert api('bot/jobs/'+home+'/wait')['reply']==thread
        trace=[line.split() for line in (Path(tmp)/'processes').read_text().splitlines()]
        foreground={pid for pid,f,_ in trace if f==home}
        assert len(foreground)==1 and foreground.isdisjoint(pid for pid,f,_ in trace if f in (held,done))
        # The resident thread stays open, but its CLI lease ends after every turn.
        def home_opens():
            rows=(Path(tmp)/'processes').read_text().splitlines()
            return [row.split() for row in rows if row.split()[1]==home]
        assert len(home_opens())==1 and not Path(home_opens()[0][2]).exists()
        # A new unquoted send while the foreground is busy must run on its
        # own thread. Only an explicit correction should steer the original.
        assert send('fixture-hold',home=True)==home
        wait(lambda: job(home)['progress'])
        api('bot/jobs/'+home+'/stop',dict(anchor=anchor),status=400)
        independent=send('fixture-cli',home=True)
        assert independent!=home
        finished(independent,'CLI verified')
        assert job(home)['state']=='running'
        send('继续',flow=home,appendTo=job(home)['anchor'])
        finished(home,'Steered: 继续')
        assert send('fixture-home-follow',home=True)==home
        finished(home,thread)
        assert api('bot/jobs/'+home+'/wait')['ready']
        print('PASS: persistent home, independent delegate PIDs, original anchors and background results')

        def stream(flow):
            version=api('workspace/activity?tab=chat')['version']
            cursor,text=0,''
            progress = False
            for _ in range(12):
                update=api(f'bot/updates?after={version}&stream={cursor}')
                version,cursor=update['version'],update['stream']
                if 'append' in update:
                    assert update['append']['flow']==flow
                    text+=update['append']['text']
                else:
                    text=update.get('replies',{}).get(flow,'')
                assert '<' not in text,update
                progress |= text == '我查一下。'
                if text=='正在整理结果。':
                    assert flow != home or progress, 'missing completed progress message'
                    return cursor
            raise AssertionError('missing streamed response')
        assert send('fixture-stream',home=True)==home
        cursor=stream(home)
        snapshot=api('bot/updates?after=0&stream=0')
        assert snapshot['reads'][home]==[['board',1],['search',2]],snapshot['reads']
        assert job(home)['state']=='running'
        assert api('workspace/activity?flow='+home)['items'][0]['kind']=='user'
        wait(lambda: job(home)['state']=='idle')
        assert home not in api(f'bot/updates?after=0&stream={cursor}')['reads']
        rows=api('workspace/activity?flow='+home)['items']
        assert rows[0]['kind']=='show' and rows[1]['kind']=='user' and '完成' in rows[0]['text'],rows[0]
        other=send('fixture-stream-stop')
        cursor=stream(other)
        api('bot/jobs/'+other+'/stop',{})
        wait(lambda: job(other)['state']=='stopped')
        assert other not in api(f'bot/updates?after=0&stream={cursor}')['replies']
        assert [i['kind'] for i in api('workspace/activity?flow='+other)['items']]==['user']
        print('PASS: ephemeral stream, Markdown, one durable reply and cancellation cleanup')

        process.terminate()
        process.wait(timeout=8)
        # Emulate a host that was offline at the scheduled time. Only the
        # temporary acceptance database is touched, while Core is stopped.
        with sqlite3.connect(Path(tmp)/'cala.sqlite') as db:
            db.execute('UPDATE schedules SET enabled=1,next_at=1 WHERE id=?',(key,))
        # Hold Codex recovery open. Core must serve the first send immediately,
        # and that send must join the warmup rather than opening a second copy.
        hold=Path(tmp)/'processes.hold'
        hold.touch()
        process=start()
        wait(lambda: len(home_opens())==2)
        assert job(home)['state']=='idle'
        assert api('bot/schedules/'+key)['time']=='10:30'
        assert send('fixture-home',home=True)==home
        hold.unlink()
        finished(home,thread)
        assert len(home_opens())==2
        wait(lambda:len(api('bot/schedules/'+key+'/runs')['items'])==2)
        automatic=api('bot/schedules/'+key+'/runs')['items'][0]
        finished(automatic['id'],'简报已交付')
        assert api('bot/schedules/'+key)['next']>time.time()*1000
        assert api('bot/jobs/'+automatic['id']+'/wait?until=file')['objects'][0]['name']=='简报.md'
        assert api('bot/jobs/'+automatic['id']+'/wait')['ready']
        api('bot/jobs/'+automatic['id']+'/wait?until=unknown',status=400)
        assert len(api('bot/schedules/'+key+'/runs')['items'])==2
        assert api('bot/schedules/'+key,method='DELETE')['removed']
        assert api('bot/files/'+files[0]['id']+'?text=true')['text'].endswith('6 项。')
        print('PASS: versioned files, headless scheduled runs, edit conflicts, time zones and durable results')
    finally:
        process.terminate()
        process.wait(timeout=8)
        error = Path(tmp)/'thread.error'
        if error.exists():
            print(error.read_text())
