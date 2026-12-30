"""macOS: restart a real development Core and GPUI with a running fixture turn."""
import os
import signal
import subprocess
import tempfile
import time
from pathlib import Path
from smoke_peers import Core, ROOT


def wait(check):
    for _ in range(160):
        result = check()
        if result:
            return result
        time.sleep(.25)
    raise AssertionError('Timed out waiting for development instance')


def exercise(tmp):
    core = Core(tmp, 'data')
    data = tmp / 'data'
    data.mkdir()
    (data / 'token').write_text(core.token)
    env = {k:v for k,v in os.environ.items() if not k.startswith('CALA_')}
    env.update(PATH='/usr/bin:/bin:/usr/sbin:/sbin', CALA_DATA_DIR=str(data),
               CALA_URL=f'http://127.0.0.1:{core.port}', CALA_CODEX_BIN=str(ROOT/'scripts/fixtures/codex.py'))
    def launch(mode):
        subprocess.run([ROOT/'scripts/cala-dev', mode], env=env, cwd=ROOT, check=True)

    def pids():
        lines = subprocess.check_output(['/bin/ps', '-axww', '-o', 'pid=,command='], text=True)
        desktop = [int(row.split()[0]) for row in lines.splitlines()
                   if row.strip().endswith(f' {ROOT}/target/debug/cala-desktop --dev-data-dir={data}')]
        host = subprocess.run(['/usr/sbin/lsof','-t',data/'host.lock'], capture_output=True, text=True)
        return desktop, host.stdout.strip()

    try:
        launch('start')
        windows, owner = pids()
        assert len(windows) == 1 and owner
        launch('start')
        assert pids() == (windows, owner)
        topic = core.request('/v1/topics',dict(project_id='inspiration', title='Restart'))['id']
        task = core.request('/v1/tasks',dict(topic_id=topic,title='Running',prompt='hold'))['id']
        path = '/v1/tasks/' + task
        core.request(path+'/run', {})
        wait(lambda: core.request(path)['session'].get('active_turn_id'))
        original = core.request(path)['session']
        env['CALA_ROLE'] = 'task'
        launch('restart')
        wait(lambda: (data/'dev.log').exists() and 'Ready:' in (data/'dev.log').read_text())
        new_windows, new_owner = pids()
        assert len(new_windows) == 1 and new_windows != windows and new_owner and new_owner != owner
        resumed = wait(lambda: core.request(path)['status'] == 'completed' and core.request(path)['session'])
        assert original['native_session_id'] and all(original[k] == resumed[k] for k in ('id','native_session_id'))
        print('PASS: isolated start, duplicate start, restart and session continuity')
    finally:
        windows, owner = pids()
        for pid in windows + ([int(owner)] if owner else []):
            os.kill(pid, signal.SIGTERM)
        wait(lambda: pids() == ([], ''))


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='cala-dev-') as directory:
        exercise(Path(directory))
