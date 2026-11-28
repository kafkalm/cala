#!/usr/bin/env python3
"""HTTP integration tests: two clients, CLI protocol, recovery, exclusion, errors."""
import json
import os
from pathlib import Path
import socket
import sqlite3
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
            assert response.status == status, (path, response.status, payload)
            return json.loads(payload)

    def start():
        global process
        process = subprocess.Popen([str(ROOT/'target/debug/cala-host')], env=env, stdout=log, stderr=log)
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
            if value['status'] != 'running':
                assert value['status'] == expected, value
                return value
            time.sleep(.03)
        raise AssertionError('Task stuck running')

    try:
        start()
        request('/v1/snapshot', status=401, token=None)
        request('/v1/snapshot', status=401, token='wrong')
        assert request('/v1/snapshot')['projects'][0]['id'] == 'inspiration'
        project = request('/v1/projects', {'name': 'Cala test', 'workdir': str(work)})
        request('/v1/projects', {'name': 'bad', 'workdir': 'relative'}, status=400)
        topic_id = request('/v1/topics', {'project_id': project['id'], 'title': 'First topic'})['id']
        request('/v1/tasks', {'topic_id':'missing','title':'bad','prompt':'bad'}, status=400)
        t = task('question')
        request('/v1/tasks/'+t['id']+'/reply', {'prompt':'premature'}, status=409)
        request('/v1/tasks/'+t['id']+'/run', {})
        first = wait(t['id'], 'needs_input')
        assert first['session']['id'] == t['session']['id']
        assert first['session']['provider_id'] == 'fixture-thread'
        request('/v1/tasks/'+t['id']+'/run', {}, status=409)
        # Every request opens a fresh HTTP client. Continuation is host-owned.
        request('/v1/tasks/'+t['id']+'/reply', {'prompt':'Proceed'})
        assert wait(t['id'])['session'] == first['session']
        initial_events = request('/v1/events?after=0')
        assert initial_events['events'][-1]['payload']['summary'] == 'Continued original session'
        cursor = initial_events['next_cursor']
        assert request(f'/v1/events?after={cursor}')['events'] == []

        holding = task('hold')
        blocked = task('hello')
        request('/v1/tasks/'+holding['id']+'/run', {})
        request('/v1/tasks/'+holding['id']+'/run', {}, status=409)
        request('/v1/tasks/'+blocked['id']+'/run', {}, status=409)
        project2 = request('/v1/projects', {'name':'Isolated', 'workdir':str(other)})
        topic2 = request('/v1/topics', {'project_id':project2['id'],'title':'Parallel'})['id']
        parallel = task(topic=topic2)
        request('/v1/tasks/'+parallel['id']+'/run', {})
        wait(parallel['id'])
        wait(holding['id'])
        early_failure = task('spawn_failure')
        request('/v1/tasks/'+early_failure['id']+'/run', {})
        wait(early_failure['id'], 'failed')
        request('/v1/tasks/'+early_failure['id']+'/run', {})
        wait(early_failure['id'], 'failed')
        for prompt in ['fail', 'malformed', 'slow']:
            failing = task(prompt)
            request('/v1/tasks/'+failing['id']+'/run', {})
            wait(failing['id'], 'failed')
        request('/v1/tasks/'+blocked['id']+'/run', {})
        wait(blocked['id'])
        assert request(f'/v1/events?after={cursor}')['events'][0]['id'] > cursor

        interrupted = task('slow')
        request('/v1/tasks/'+interrupted['id']+'/run', {})
        stop()
        start()
        assert request('/v1/tasks/'+interrupted['id'])['status'] == 'interrupted'
        assert request('/v1/tasks/'+t['id'])['session'] == first['session']
        # A second host may not use the same data directory.
        second = subprocess.run([str(ROOT/'target/debug/cala-host')], env=env, capture_output=True, timeout=5)
        assert second.returncode != 0 and b'Another Cala host' in second.stderr
        stop()
        # Simulate state left by a crash; startup marks it interrupted, never reruns it.
        with sqlite3.connect(data/'cala.sqlite') as db:
            db.execute("UPDATE tasks SET status='running' WHERE id=?", (interrupted['id'],))
        start()
        assert request('/v1/tasks/'+interrupted['id'])['status'] == 'interrupted'
        assert request('/v1/events?after=0')['events'][-1]['kind'] == 'interrupted'
        print('PASS: authentication, hierarchy, needs_input, same-session resume, independent clients, event replay, workdir exclusion, parallel isolation, provider failure, malformed output, timeout, shutdown, restart, single-host lock')
    finally:
        if process and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        log.close()
