"""Measure Core and local Codex alone or alongside one uninstrumented desktop.

Same loopback protocol harness as scripts/bench_sessions.py. No provider
connection, login, operator input, or access to a real Cala database.
"""
import argparse
from contextlib import contextmanager
import os
import select
import json
from pathlib import Path
from mac_memory import footprint
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from bench_sessions import Batch, Core, Endpoint, Probe, ROOT, environment


@contextmanager
def board(core, client):
    if not client:
        yield None
        return
    mode = "stock" if client == "Electron" else "package"
    env = dict(core.env, CALA_URL=f"http://127.0.0.1:{core.port}", CALA_GLOBAL_SHORTCUTS="0")
    for name in ("CALA_TEST_DESKTOP_BIN", "CALA_TEST_SCROLLBARS"):
        if name in os.environ:
            env[name] = os.environ[name]
    with subprocess.Popen(["node", Path(__file__).with_name("runtime-memory.cjs").resolve(), "--observe", mode],
                          env=env, cwd=env["HOME"], text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as driver:
        def read(start=False):
            if not start:
                driver.stdin.write("read\n")
                driver.stdin.flush()
            if not select.select([driver.stdout], [], [], 35 if start else 4)[0]:
                raise TimeoutError("Desktop has not answered")
            row = json.loads(driver.stdout.readline())
            assert len(row["pids"]) >= (3 if client == "Electron" else 1)
            assert row["responses"] > 0
            return row

        try:
            initial = read(start=True)
            yield (read, initial["sha256"])
        finally:
            driver.stdin.close()
            assert driver.wait(timeout=15) == 0


def measure(core, model, seconds, pool, desktop=None):
    request = core.request
    topic = request('/v1/topics', dict(project_id='inspiration', title='Memory test'))
    routes, rows = [], []

    def trees():
        return list(pool.map(lambda r: request(r + '/session/processes')['processes'], routes))

    def sample(phase):
        # A short-lived helper (e.g. a Git probe) may have exited
        # between enumeration and sampling. Retry the entire snapshot.
        for attempt in range(10):
            processes = trees()
            pids = [p['pid'] for tree in processes for p in tree]
            assert len(pids) == len(set(pids))
            assert core.process.pid not in pids
            ui = desktop[0]() if desktop else None
            ui_pids = ui["pids"] if ui else []
            assert not set(ui_pids).intersection([core.process.pid, *pids])
            measurements = [footprint(pid) for pid in pids]
            ui_bytes = [footprint(pid) for pid in ui_pids]
            if all(measurements) and all(ui_bytes):
                break
            time.sleep(.1)
        else:
            raise RuntimeError('No complete process sample')
        count = sum(bool(tree) for tree in processes)
        row = dict(phase=phase, sessions=count, processes=len(pids), core=footprint(core.process.pid),
                   agents=sum(measurements), rss=sum(p['rss_kib'] * 1024 for tree in processes for p in tree))
        if ui:
            row.update(desktop=sum(ui_bytes), desktopProcesses=len(ui_pids), snapshots=ui["responses"])
        rows.append(row)
        print(phase, count, 'sessions', round(row['agents']/2**20, 1), 'MiB', flush=True)
        return [tree[0]['pid'] for tree in processes if tree]

    def wave(n, name):
        start = len(routes)
        prompts = [f'probe-session-{i}-end' for i in range(n)]
        for i in range(start, n):
            task = request('/v1/tasks', dict(topic_id=topic['id'], prompt=prompts[i],
                           title=f'Benchmark {i}', agent='codex', provider_id='native-codex'))
            routes.append('/v1/tasks/' + task['id'])

        def send(i):
            if i >= start:
                request(routes[i] + '/run', {})
            else:
                request(routes[i] + '/reply', dict(prompt=prompts[i]))

        def completed(route):
            for _ in range(500):
                task = request(route)
                if task['status'] == 'completed':
                    return task['session']['native_session_id']
                assert task['status'] == 'running', task['status']
                time.sleep(.04)
            raise TimeoutError('No completed response')

        batch = model.batch = Batch(n)
        try:
            list(pool.map(send, range(n)))
            batch.barrier.wait(timeout=30)
            if desktop:
                # A background GPUI window polls every 8.4 s. Give both
                # clients the same 10 s with all requests still outstanding.
                previous = desktop[0]()["responses"]
                time.sleep(10)
                assert desktop[0]()["responses"] > previous, "No live board refresh"
            live = sample(name)
            assert len(live) == n
        finally:
            batch.release.set()
        ids = list(pool.map(completed, routes))
        assert all(ids) and len(set(ids)) == n
        return live, ids, time.monotonic()

    time.sleep(2)
    sample('baseline')
    first, initial, _ = wave(1, 'oneActive')
    time.sleep(3)
    assert sample('oneIdle') == first
    six, sessions, t0 = wave(6, 'sixActive')
    assert first == six[:1] and initial == sessions[:1]
    for delay in [3, 60, 300]:
        if delay + 3 >= seconds:
            break
        time.sleep(max(0, t0 + delay - time.monotonic()))
        assert sample(f'sixIdle{delay}') == six

    # Only completed sessions with no background child qualify for this sweep.
    time.sleep(max(0, t0 + seconds - 3 - time.monotonic()))
    while any(trees()):
        if time.monotonic() - t0 > seconds + 30:
            raise TimeoutError('Agents still resident')
        time.sleep(.25)
    released = round(time.monotonic() - t0, 2)
    assert not sample('retired')
    resumed, restored, _ = wave(6, 'resumed')
    assert set(resumed).isdisjoint(six) and restored == sessions
    return dict(samples=rows, idleSeconds=seconds, releaseSeconds=released,
                preserved=len(restored), replaced=len(resumed))


def run(seconds, client):
    with tempfile.TemporaryDirectory(prefix='cala-bench-') as tmp, Endpoint(('127.0.0.1', 0), Probe) as model:
        home = Path(tmp).resolve()
        model.agent = 'codex'
        threading.Thread(target=model.serve_forever, daemon=True).start()
        core = Core(home, 'data')
        env = environment('codex', home, f'http://127.0.0.1:{model.server_port}')
        version = subprocess.check_output([env['CALA_CODEX_BIN'], '--version'], env=env, text=True).strip()
        env.update(CALA_TOKEN=core.token, CALA_LISTEN=core.env['CALA_LISTEN'],
                   CALA_PAIR_URL='http://127.0.0.1:0', CALA_SESSION_IDLE_SECS=str(seconds))
        core.env = env
        try:
            core.start(ROOT/'target/release/cala-core')
            with board(core, client) as desktop, ThreadPoolExecutor(max_workers=6) as pool:
                result = measure(core, model, seconds, pool, desktop)
                if desktop:
                    result.update(desktop=client, sha256=desktop[1])
            result['client'] = version
            print('PASS', client or "Core", result['releaseSeconds'], 'seconds, restored', result['preserved'])
            return result
        finally:
            core.stop()
            model.shutdown()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--seconds', type=int, default=600)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--with-desktops', action='store_true')
    parser.add_argument('--trials', type=int, default=3)
    args = parser.parse_args()
    assert args.seconds >= 8
    args.output.parent.mkdir(parents=True, exist_ok=True)
    if not args.with_desktops:
        result = run(args.seconds, None)
        args.output.write_text(json.dumps(result, indent=2)+'\n')
        return
    result = dict(trials=args.trials, idleSeconds=args.seconds, activeSeconds=10, runs=[])
    for trial in range(1, args.trials+1):
        for client in (['GPUI', 'Electron'] if trial % 2 else ['Electron', 'GPUI']):
            result['runs'].append(dict(trial=trial, **run(args.seconds, client)))
            args.output.write_text(json.dumps(result, indent=2)+'\n')


if __name__ == '__main__':
    main()
