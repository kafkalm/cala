"""Check the real macOS idle-sleep assertion of an isolated Cala Core."""

import subprocess
import sys
import tempfile
import time
from pathlib import Path

from bench_workspace import wait_status
from smoke_peers import Core


def assertion(core, expected):
    for _ in range(60):
        lines = subprocess.check_output(['pmset', '-g', 'assertions'], text=True).splitlines()
        owned = [line for line in lines if f'pid {core.process.pid}(' in line]
        if not expected and not owned:
            return None
        if expected and len(owned) == 1 and 'PreventUserIdleSystemSleep' in owned[0]:
            return owned[0].split('[')[1].split(']')[0]
        time.sleep(.04)
    raise AssertionError((expected, owned))


def exercise(tmp, core, count=2):
    def save(enabled):
        result = core.request('/v1/device/keep-awake', dict(enabled=enabled), method='PUT')
        assert result == dict(enabled=enabled, failed=False), result

    def start(prompt):
        task = core.request('/v1/topics/start', dict(
            project_id='inspiration', title='Sleep test', agent='codex', prompt=prompt))
        return task['task']['id']

    def wait_active(task):
        for _ in range(200):
            if core.request(f'/v1/tasks/{task}')['session'].get('active_turn_id'):
                return
            time.sleep(.04)
        raise AssertionError(f'Turn not active: {task}')

    def interrupt(task):
        core.request(f'/v1/tasks/{task}/interrupt', {})
        wait_status(core, task, 'interrupted')

    for key in ('CALA_REMOTE_URL', 'CALA_RELAY_URL', 'CALA_RELAY_HOST_KEY'):
        core.env.pop(key, None)
    core.env.update(CALA_AGY_BIN=str(tmp/'missing-agy'), CALA_CLAUDE_BIN=str(tmp/'missing-claude'),
                    CODEX_HOME=str(tmp/'codex'), CLAUDE_CONFIG_DIR=str(tmp/'claude'))
    plugged_in = 'AC Power' in subprocess.check_output(['pmset', '-g', 'batt'], text=True)
    core.start()
    assert core.request('/v1/devices')['keep_awake'] == dict(enabled=True, failed=False)
    local = f'http://127.0.0.1:{core.port}'
    core.request('/v1/pairing/endpoints', dict(local_url=local), method='PUT')
    invite = core.request('/v1/pairing/invites', {})['qr_payload']
    phone = core.request('/v1/pairing/claim', dict(code=invite['code'], device_name='Test iPhone'))
    host = core.token
    core.token = phone['token']
    core.request('/v1/device/keep-awake', dict(enabled=False), method='PUT', expected=403)
    core.request('/v1/devices', expected=403)
    core.token = host
    assertion(core, False)

    core.request('/v1/pairing/endpoints', dict(local_url=local, remote_url='https://mini.example.org'), method='PUT')
    assertion(core, plugged_in)
    save(False)
    assertion(core, False)
    core.stop()
    # Even a disconnected Relay counts as configured. Remove each route separately.
    (tmp/'core'/'remote.env').write_text('CALA_RELAY_URL=http://127.0.0.1:1\nCALA_RELAY_HOST_KEY=' + 'x'*32 + '\n')
    core.start()
    assert not core.request('/v1/devices')['keep_awake']['enabled']
    assertion(core, False)
    save(True)
    standby = assertion(core, plugged_in)
    routes = core.request('/v1/pairing/routes/https', method='DELETE')
    assert not routes['https'] and not routes['relay']['connected']
    assert assertion(core, plugged_in) == standby

    core.token = phone['token']
    task = start('hold')
    core.token = host
    wait_active(task)
    current = assertion(core, True)
    core.request('/v1/pairing/routes/relay', method='DELETE')
    assert assertion(core, True) == current
    save(False)
    assertion(core, False)
    save(True)
    current = assertion(core, True)
    rest = [start('hold') for _ in range(count-1)]
    for other in rest:
        wait_active(other)
    for other in rest:
        interrupt(other)
        assert assertion(core, True) == current
    interrupt(task)
    assertion(core, False)

    task = start('approve')
    wait_status(core, task, 'waiting_for_approval')
    assertion(core, False)
    request = core.request(f'/v1/tasks/{task}/requests')['requests'][0]['id']
    core.request(f'/v1/tasks/{task}/requests/{request}/respond',
                 {'response': {'kind': 'approval', 'action_id': 'accept'}})
    wait_status(core, task, 'completed')
    assertion(core, False)
    core.request(f'/v1/tasks/{task}/reply', dict(prompt='hold', expected_idle=True))
    assertion(core, True)
    interrupt(task)
    assertion(core, False)
    print(f'PASS keep awake: remote standby, phone, {count} sessions, approval, resume, idle')


if __name__ == '__main__' and sys.platform == 'darwin':
    with tempfile.TemporaryDirectory() as folder:
        tmp = Path(folder)
        core = Core(tmp, 'core')
        try:
            exercise(tmp, core, 20)
        finally:
            core.stop()
