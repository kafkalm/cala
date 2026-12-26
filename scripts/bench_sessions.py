"""Release Core + installed Codex, loopback Responses API. No provider account."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from http.server import ThreadingHTTPServer
import json
import math
from pathlib import Path
import re
import subprocess
import tempfile
import threading
import time

from smoke_bot_native import Model, environment
from smoke_peers import Core, ROOT


class Endpoint(ThreadingHTTPServer):
    request_queue_size = 128


class Probe(Model):
    def do_POST(self):
        self.received = time.monotonic()
        super().do_POST()

    def model_request(self, body):
        # Previous turns may appear on resume, but only for this session.
        keys = set(re.findall(r'probe-session-(\d+)-end', str(body['input'])))
        assert len(keys) == 1, keys
        i = int(keys.pop())
        batch = self.server.batch
        assert i not in batch.arrivals
        batch.arrivals[i] = self.received
        batch.barrier.wait(timeout=30)
        assert batch.release.wait(30)


class Batch:
    def __init__(self, n):
        self.arrivals = {}
        self.barrier = threading.Barrier(n + 1)
        self.release = threading.Event()


def summary(samples):
    ordered = sorted(samples)
    def percentile(p):
        return round(ordered[math.ceil(p * len(ordered)) - 1], 2)
    return dict(n=len(samples), p50=percentile(.5), p95=percentile(.95), max=percentile(1))


def configure_helpers(home):
    binary = Path('/Applications/ChatGPT.app/Contents/Resources/cua_node/bin/node_repl')
    assert binary.is_file()
    with (home/'codex/config.toml').open('a') as config:
        config.write('\n[features]\ncode_mode=true\n')
        for i in range(2):
            config.write(f'\n[mcp_servers.test_repl_{i}]\ncommand="{binary}"\n')


def run(core, model, args):
    request = core.request
    n = args.sessions
    topic = request('/v1/topics', dict(project_id='inspiration', title='Session benchmark'))
    times = {name: [] for name in ('cold', 'warm', 'resume', 'monitor_batch')}
    memory = []
    children = set()
    retired = []

    def snapshot(route):
        return request(route + '/session/processes')['processes']

    def wave(phase):
        batch = model.batch = Batch(n)
        starts = {}

        def send(i):
            start = phase == 'cold'
            starts[i] = time.monotonic()
            request(routes[i] + ('/run' if start else '/reply'), {} if start else dict(prompt=prompts[i]))

        def completed(route):
            for _ in range(500):
                task = request(route)
                if task['status'] != 'running':
                    assert task['status'] == 'completed', task['status']
                    return task['session']['native_session_id']
                time.sleep(.02)
            raise TimeoutError(route)

        try:
            list(pool.map(send, range(n)))
            batch.barrier.wait(timeout=30)
            times[phase].extend((batch.arrivals[i] - starts[i]) * 1000 for i in range(n))
            begin = time.monotonic()
            trees = list(pool.map(snapshot, routes))
            times['monitor_batch'].append((time.monotonic() - begin) * 1000)
            pids = [tree[0]['pid'] for tree in trees]
            children.update(p['name'] for tree in trees for p in tree[1:])
            if args.helpers:
                assert all(sum(p['name']=='node_repl' for p in tree)==2 for tree in trees), children
            all_pids = [p['pid'] for tree in trees for p in tree]
            assert len(set(pids)) == n and len(set(all_pids)) == len(all_pids)
            memory.append(sum(p['rss_kib'] for tree in trees for p in tree) / 1024)
        finally:
            batch.release.set()
        ids = list(pool.map(completed, routes))
        assert all(ids) and len(set(ids)) == n
        return pids, ids

    def park():
        begin = time.monotonic()
        while time.monotonic() - begin < 12:
            time.sleep(.15)
            if not any(pool.map(snapshot, routes)):
                retired.append((time.monotonic() - begin) * 1000)
                return
        raise TimeoutError('Agents still resident')

    with ThreadPoolExecutor(max_workers=n) as pool:
        for group in range(args.groups):
            prompts = [f'probe-session-{i}-end' for i in range(n)]
            routes = ['/v1/tasks/' + request('/v1/tasks', dict(topic_id=topic['id'], title=f'Benchmark {group}-{i}',
                      prompt=prompt, agent='codex', provider_id='native-codex'))['id']
                      for i, prompt in enumerate(prompts)]
            original, sessions = wave('cold')
            for _ in range(args.turns):
                assert wave('warm') == (original, sessions)
            park()
            resumed, same_sessions = wave('resume')
            assert set(original).isdisjoint(resumed) and sessions == same_sessions
            park()
    return dict(concurrency=n, groups=args.groups, warm_turns=args.turns, children=sorted(children),
                elapsed_ms={name: summary(samples) for name, samples in times.items()},
                sampled_tree_rss_mib=summary(memory), idle_release_ms=summary(retired))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/cala-core')
    parser.add_argument('--sessions', type=int, default=8)
    parser.add_argument('--groups', type=int, default=3)
    parser.add_argument('--turns', type=int, default=5)
    parser.add_argument('--helpers', action='store_true', help='Start two idle ChatGPT Node REPL servers with each isolated Codex client on macOS')
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='cala-bench-') as tmp, Endpoint(('127.0.0.1', 0), Probe) as server:
        home = Path(tmp).resolve()
        server.agent = 'codex'
        threading.Thread(target=server.serve_forever, daemon=True).start()
        core = Core(home, 'data')
        env = environment('codex', home, f'http://127.0.0.1:{server.server_port}')
        version = subprocess.check_output([env['CALA_CODEX_BIN'], '--version'], env=env, text=True).strip()
        env.update(CALA_TOKEN=core.token, CALA_LISTEN=core.env['CALA_LISTEN'], CALA_SESSION_IDLE_SECS='2')
        if options.helpers:
            configure_helpers(home)
        core.env = env
        try:
            core.start(options.binary)
            print(json.dumps(dict(client=version, **run(core, server, options)), indent=2))
        finally:
            core.stop()
            server.shutdown()
