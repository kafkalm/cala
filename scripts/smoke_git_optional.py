#!/usr/bin/env python3
"""No Git: create and run in-place; install Git: retain sessions, isolate new work."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
TOKEN = 'cala-optional-git-smoke-token-00000'

with tempfile.TemporaryDirectory(prefix='cala-no-git-') as tmp:
    root = Path(tmp)
    binaries = root/'bin'
    binaries.mkdir()
    (binaries/'python3').symlink_to(sys.executable)
    data = root/'data'
    env = dict(os.environ, PATH=str(binaries), CALA_LISTEN='127.0.0.1:0',
               CALA_DATA_DIR=str(data), CALA_TOKEN=TOKEN,
               CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'))
    host = None

    def start():
        global host, base
        host = subprocess.Popen([ROOT/'target/debug/cala-core'], env=env,
                                stderr=subprocess.PIPE, text=True)
        line = host.stderr.readline()
        assert 'listening on' in line, line
        base = 'http://'+line.split('listening on ')[1].split()[0]

    def stop():
        host.terminate()
        assert host.wait(timeout=5) == 0
        host.stderr.close()

    def request(path, body=None):
        req = urllib.request.Request(base+path, data=None if body is None else json.dumps(body).encode(),
            headers={'Authorization':'Bearer '+TOKEN, 'Content-Type':'application/json'})
        with urllib.request.urlopen(req, timeout=10) as response:
            raw = response.read()
            return json.loads(raw) if response.headers.get_content_type() == 'application/json' else raw

    def wait(task):
        for _ in range(200):
            state = request('/v1/tasks/'+task)
            if state['status'] == 'completed':
                return state
            assert state['status'] == 'running', state
            time.sleep(.03)
        raise AssertionError('task did not complete')

    def run(project):
        topic = request('/v1/topics', {'project_id':project, 'title':'Optional Git'})
        task = request('/v1/tasks', {'topic_id':topic['id'], 'title':'Run', 'prompt':'hello'})
        request('/v1/tasks/'+task['id']+'/run', {})
        return wait(task['id'])

    def cwd(task):
        events = request('/v1/events?after=0')['events']
        return [e['payload']['cwd'] for e in events if e['task_id']==task and e['kind']=='session.ready'][-1]

    try:
        start()
        assert request('/v1/git')['installed'] is False
        assert not (data/'inspiration/.git').exists()
        # A launcher without a working Git installation (e.g. macOS CLT stub).
        launcher = binaries/'git'
        launcher.write_text('#!/bin/sh\nexit 1\n')
        launcher.chmod(0o755)
        assert request('/v1/git')['installed'] is False
        request('/v1/projects', {'name':'Unavailable Git launcher'})
        launcher.unlink()
        space = request('/v1/spaces', {'name':'No Git'})
        assert not (data/'spaces'/space['id']/'inspiration/.git').exists()
        project = request('/v1/projects', {'name':'Existing Project'})
        directory = Path(project['workdir'])
        (directory/'note.md').write_text('before Git')
        task = run(project['id'])
        assert task['worktree'] is None
        assert Path(cwd(task['id'])) == directory
        assert request('/v1/tasks/'+task['id']+'/file?path=note.md') == b'before Git'
        idea = run(space['inspiration_id'])
        assert idea['worktree'] is None
        assert not (data/'worktrees').exists()
        stop()
        start()
        request('/v1/tasks/'+task['id']+'/reply', {'prompt':'continue without Git'})
        assert wait(task['id'])['worktree'] is None
        assert Path(cwd(task['id'])) == directory
        # Git is installed into the existing PATH while Core stays running.
        (binaries/'git').symlink_to(shutil.which('git'))
        assert request('/v1/git')['installed'] is True
        request('/v1/tasks/'+task['id']+'/reply', {'prompt':'continue after installing Git'})
        assert wait(task['id'])['worktree'] is None
        isolated = run(project['id'])
        assert isolated['worktree']
        checkout = Path(cwd(isolated['id']))
        assert checkout != directory and (checkout/'note.md').read_text() == 'before Git'
        assert (directory/'.git').is_dir()
        (checkout/'note.md').write_text('isolated edit')
        assert (directory/'note.md').read_text() == 'before Git'
        # Reopening a direct session after installing Git must still use its old cwd.
        stop()
        start()
        request('/v1/tasks/'+task['id']+'/reply', {'prompt':'continue after restart'})
        assert wait(task['id'])['worktree'] is None
        assert Path(cwd(task['id'])) == directory
        print('PASS: missing Git startup, project/space creation, execution, preview, restart and later installation')
    finally:
        if host and host.poll() is None:
            stop()
