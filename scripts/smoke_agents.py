#!/usr/bin/env python3
"""HTTP integration tests: two clients, CLI protocol, recovery, exclusion, errors."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
TOKEN = 'cala-smoke-token-not-a-real-secret-0000'

with tempfile.TemporaryDirectory(prefix='cala-test-') as tmp:
    data = Path(tmp) / 'data'
    work = Path(tmp) / 'work'
    other = Path(tmp) / 'other'
    work.mkdir()
    other.mkdir()
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    base = f'http://127.0.0.1:{port}'
    env = dict(os.environ, CALA_DATA_DIR=str(data), CALA_TOKEN=TOKEN,
               CALA_LISTEN=f'127.0.0.1:{port}', CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'),
               CALA_RUN_TIMEOUT_SECS='2')
    process = None
    log = tempfile.TemporaryFile()

    def request(path, body=None, status=200, token=TOKEN):
        headers = {'Content-Type': 'application/json'}
        if token:
            headers['Authorization'] = f'Bearer {token}'
        req = urllib.request.Request(base+path, data=None if body is None else json.dumps(body).encode(), headers=headers)
        try:
            response = urllib.request.urlopen(req, timeout=5)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            payload = response.read()
            assert response.status in (status if isinstance(status,tuple) else (status,)), (path, response.status, payload)
            return json.loads(payload)

    def start():
        global process
        process = subprocess.Popen([str(ROOT/'target/debug/cala-server')], env=env, stdout=log, stderr=log)
        for _ in range(100):
            if process.poll() is not None:
                log.seek(0)
                raise AssertionError(log.read().decode())
            try:
                request('/health')
                return
            except urllib.error.URLError:
                time.sleep(0.03)
        raise AssertionError('Host did not start')

    def stop():
        process.terminate()
        assert process.wait(timeout=5) == 0

    def task(prompt='hello', topic=None):
        return request('/v1/tasks', {'topic_id': topic or topic_id, 'title': prompt, 'prompt': prompt})

    def wait(task_id, expected='completed'):
        for _ in range(150):
            value = request('/v1/tasks/'+task_id)
            if value['status'] == expected:
                return value
            assert value['status'] in ('running','waiting_for_approval','needs_input'), value
            time.sleep(.03)
        raise AssertionError('Task stuck running')

    def active(task_id):
        for _ in range(100):
            value=request('/v1/tasks/'+task_id)
            if value['session']['active_turn_id']:
                return value['session']['active_turn_id']
            time.sleep(.02)
        raise AssertionError('No active turn')

    def start_task(prompt='hello', topic=None):
        value=task(prompt,topic)
        request('/v1/tasks/'+value['id']+'/run', {})
        return value['id']

    def pending(task_id):
        return request('/v1/tasks/'+task_id+'/requests')['requests']

    def answer(task_id, req_id, response, status=200):
        return request('/v1/tasks/'+task_id+'/requests/'+req_id+'/respond', {'response':response}, status=status)


    peer=str(ROOT/'scripts/fixtures/other_agent.py')
    env.update(CALA_CLAUDE_BIN=peer,CALA_OPENCODE_BIN=peer,CALA_GEMINI_BIN=peer)
    def create(provider,prompt):
        value=request('/v1/tasks',{'topic_id':topic_id,'title':prompt,'prompt':prompt,'provider':provider})
        assert value['session']['provider']==provider
        assert value['autonomy']=='supervised'
        request('/v1/tasks/'+value['id']+'/run',{})
        return value['id']
    try:
        start()
        caps=request('/v1/providers')['providers']
        assert {p['id'] for p in caps}=={'codex','claude','opencode','gemini'}
        assert all(not p['capabilities']['steer'] for p in caps if p['id']!='codex')
        topic_id=request('/v1/topics',{'project_id':'inspiration','title':'Adapters'})['id']
        request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','provider':'unknown'},status=400)
        for provider in ['claude','opencode','gemini']:
            request('/v1/tasks',{'topic_id':topic_id,'title':'bad','prompt':'bad','provider':provider,'autonomy':'read-only'},status=400)
            tid=create(provider,'hello')
            first=wait(tid)
            identity=first['session']
            request('/v1/tasks/'+tid+'/reply',{'prompt':'hello again'})
            assert wait(tid)['session']==identity
            initial_events=request('/v1/events?after=0')['events']
            assert sum(e['task_id']==tid and e['kind']=='session.ready' for e in initial_events)==1
            for decision in ['accept','decline','cancel']:
                approval=create(provider,'approve')
                wait(approval,'waiting_for_approval')
                item=pending(approval)[0]
                result={'decision':decision} if provider=='claude' else ({'cancelled':True} if decision=='cancel' else {'option_id':'allow' if decision=='accept' else 'deny'})
                if provider!='claude':answer(approval,item['id'],{'option_id':'always'},status=409)
                answer(approval,item['id'],result)
                wait(approval,'interrupted' if decision=='cancel' else 'completed')
                answer(approval,item['id'],result,status=409)
            if provider=='claude':
                question=create(provider,'question')
                wait(question,'needs_input')
                item=pending(question)[0]
                answer(question,item['id'],{'answers':{}},status=409)
                answer(question,item['id'],{'answers':{'Which option?':'A'}})
                wait(question)
            holding=create(provider,'hold')
            turn=active(holding)
            request('/v1/tasks/'+holding+'/steer',{'prompt':'new','expected_turn_id':turn},status=409)
            assert request('/v1/tasks/'+holding)['status']=='running'
            request('/v1/tasks/'+holding+'/stop',{})
            wait(holding,'interrupted')
            for failure in ['failed','crash','slow']:
                failing=create(provider,failure)
                wait(failing,'failed')
            approval=create(provider,'approve')
            wait(approval,'waiting_for_approval')
            stale=pending(approval)[0]['id']
            original=request('/v1/tasks/'+approval)['session']
            stop(); start()
            assert request('/v1/tasks/'+approval)['status']=='interrupted'
            answer(approval,stale,{'decision':'accept'},status=409)
            request('/v1/tasks/'+approval+'/reply',{'prompt':'hello'})
            recovered=wait(approval)['session']
            assert recovered['id']==original['id'] and recovered['provider_id']==original['provider_id'] and recovered['provider']==provider
            print('PASS:',provider,'session continuity, approvals, cancellation, failures, questions/capabilities, restart')
        # Resume must fail visibly when an ACP peer does not advertise history loading.
        stop()
        env['CALA_TEST_NO_LOAD']='1'
        start()
        tid=create('opencode','hello')
        original=wait(tid)['session']
        stop(); start()
        request('/v1/tasks/'+tid+'/reply',{'prompt':'continue'})
        recovered=wait(tid,'failed')['session']
        assert recovered['id']==original['id'] and recovered['provider_id']==original['provider_id']
        print('PASS: unsupported ACP resume preserves identity and refuses new history')
    finally:
        if process and process.poll() is None:
            process.terminate()
            try:process.wait(timeout=5)
            except subprocess.TimeoutExpired:process.kill();process.wait()
        log.close()
