"""Measure one or two Core builds against identical temporary workspaces."""
import argparse
import datetime as dt
import gzip
import http.client
import json
import os
import random
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, ExitStack
from pathlib import Path
from urllib.parse import urlencode

from smoke_peers import Core, ROOT

SPACE = '/v1/workspace/spaces/personal'


def put_task(db, n):
    topic, task, session = (f'{i:08}-1111-4111-8111-{n:012}' for i in (1, 2, 3))
    label = f'Review issue {n}'
    db.execute("INSERT INTO topics(id,project_id,title,worktree) VALUES(?,'inspiration',?,0)", (topic, label))
    db.execute("INSERT INTO tasks(id,topic_id,title,prompt,status,permission_mode) VALUES (?,?,?,?,'completed','ask_for_approval')",
               (task, topic, label, 'Check the last build for regressions and report findings.'))
    db.execute('UPDATE topics SET entry_task_id=? WHERE id=?', (task, topic))
    db.execute("INSERT INTO sessions(id,task_id,provider_id) VALUES(?,?,?)", (session, task, task))
    db.execute("INSERT INTO task_execution(task_id,model) VALUES(?,'gpt-5.4')", (task,))
    return task


def events(task, turn, when, deltas):
    stamp = when.isoformat(timespec='milliseconds').replace('+00:00', 'Z')
    key = str(turn)

    def event(kind, payload):
        return task, kind, json.dumps(payload), stamp

    def frame(method, **params):
        return event('agent.frame', dict(method=method, params=dict(threadId=task, **params)))

    yield event('started', {})
    yield event('turn.started', dict(thread_id=task, turn_id=key, agent='codex', model='gpt-5.4', provider_id='native-codex'))
    for _ in range(deltas):
        yield frame('item/agentMessage/delta', turnId=key, delta='token ' * 10)
    counters = dict(inputTokens=900, cachedInputTokens=800, outputTokens=100, totalTokens=1000)
    yield frame('thread/tokenUsage/updated', turnId=key,
                tokenUsage=dict(last=counters, total={k: v * turn for k, v in counters.items()}))
    yield frame('turn/completed', turn=dict(id=key, status='completed'))
    yield event('completed', {})


def seed(db, tasks, turns, archived):
    # This benchmark measures idle reads. A catalog refresh or any other
    # concurrent commit would legitimately invalidate an idle revision.
    if db.execute("SELECT 1 FROM sqlite_schema WHERE name='price_sources'").fetchone():
        db.executemany("INSERT OR REPLACE INTO price_sources(id,adapter,checked_ms) VALUES(?,'public',?)",
                       ((source, int(time.time()*1000)) for source in ('openai','anthropic','google')))
    today = dt.datetime.combine(dt.date.today(), dt.time()).astimezone(dt.timezone.utc)
    for n in range(1, tasks + 1):
        task = put_task(db, n)
        db.executemany("INSERT INTO events(task_id,kind,payload,created_at) VALUES (?,?,?,?)", (
            row for i in range(1, turns + 1)
            for row in events(task, i, today + dt.timedelta(seconds=1, minutes=i-turns), 10 if turns > 1 else 0)
        ))
    db.execute("UPDATE topics SET archived_at=? WHERE rowid<=?", (int(today.timestamp() * 1000), archived))


def timed_get(core, path, encoding='identity'):
    with closing(http.client.HTTPConnection('127.0.0.1', core.port, timeout=60)) as conn:
        start = time.perf_counter()
        conn.request('GET', path, headers={
            'Authorization': 'Bearer ' + core.token,
            'Accept-Encoding': encoding,
        })
        response = conn.getresponse()
        data = response.read()
        elapsed = (time.perf_counter() - start) * 1000
        assert response.status == 200, (response.status, data[:400])
        compressed = response.getheader('Content-Encoding') == 'gzip'
        if compressed:
            assert encoding == 'gzip' and 'Accept-Encoding' in response.getheader('Vary')
        return elapsed, data, compressed


def bench_writes(core, path):
    for concurrent in (False, True):
        times = []
        with ThreadPoolExecutor(max_workers=1) as pool:
            for _ in range(9):
                if concurrent:
                    read = pool.submit(core.request, path)
                    time.sleep(.002)
                start = time.perf_counter()
                core.request('/v1/topics', dict(project_id='inspiration', title='Timing', worktree=False))
                times.append((time.perf_counter()-start)*1000)
                if concurrent:
                    read.result()
        print('write ms%s %.2f' % (' during activity' if concurrent else '', statistics.median(times)), flush=True)


def wait_status(core, task, status):
    for _ in range(500):
        if core.request('/v1/tasks/' + task)['status'] == status:
            return
        time.sleep(.01)
    raise AssertionError(f'waiting for task {task} to reach {status}')


def active_poll(core, conditional):
    task = core.request('/v1/topics/start', dict(project_id='inspiration', title='Live card',
                                                worktree=False, prompt='approve'))['task']['id']
    wait_status(core, task, 'waiting_for_approval')
    route = SPACE + '/snapshot'
    snapshot = core.request(route)
    # Let the real, asynchronous Git scan complete before timing hot polls.
    for _ in range(20):
        if snapshot['topics'][-1].get('git', {}).get('state') != 'checking':
            break
        time.sleep(.05)
        snapshot = core.request(route)
    key = snapshot.get('progress_key')
    if conditional:
        assert key, 'a settled Git scan should permit incremental refresh'
    query = '?' + urlencode({'progress_key': key}) if key else ''
    times = []
    for _ in range(7):
        elapsed, data, _ = timed_get(core, route + query)
        times.append(elapsed)
        result = json.loads(data)
        if key:
            updates = result['progress']
            assert list(updates['tasks']) == [task] and len(updates['topics']) == 1
            assert updates['tasks'][task]['timing']['waiting_since'] is not None
        else:
            assert result['tasks'][-1]['status'] == 'waiting_for_approval'
    print('one live card poll ms %.2f bytes %d' % (statistics.median(times), len(data)), flush=True)
    if key:
        core.request('/v1/topics', dict(project_id='inspiration', title='New draft', worktree=False))
        changed = core.request(route + query)
        assert len(changed['topics']) == len(snapshot['topics']) + 1


def bench(core, binary, tasks, turns, archived):
    start = time.perf_counter()
    core.start(binary)
    try:
        print(binary.name, 'startup ms', round((time.perf_counter()-start)*1000, 2), flush=True)
        core.request('/v1/device/info')  # Identify hardware before measuring idle cursors.
        if turns > 1:
            today = dt.date.today()
            days = [int(dt.datetime.combine(today + dt.timedelta(days=i), dt.time()).timestamp() * 1000)
                    for i in range(-6, 2)]
            a, b = days[-2:]
            paths = [f'/monitor?from_ms={a}&to_ms={b}', f'/token-activity?boundaries_ms={a},{b}',
                     '/token-activity?boundaries_ms=' + ','.join(map(str, days))]
        else:
            paths = ['/snapshot']
        for path in paths:
            times = []
            for i in range(6):
                elapsed, data, _ = timed_get(core, SPACE + path)
                times.append(elapsed)
                if i:
                    continue
                obj = json.loads(data)
                if turns > 1:
                    daily = obj.get('days', [obj])
                    expected = turns if path == paths[-1] else 1
                    assert sum(day['turns'] for day in daily) == expected, daily
                    assert sum(day['total_tokens'] for day in daily) == expected * 1000, daily
                else:
                    assert len([t for t in obj['topics'] if t['status'] != 'archived']) == tasks - archived
                    assert all(t['usage']['total_tokens'] == 1000 for t in obj['tasks'])
                    print('snapshot topics returned', len(obj['topics']), flush=True)
            window = ('7d' if path == paths[-1] else '1d') if turns > 1 else ''
            print(path.split('?')[0], window, 'first ms %.2f median ms %.2f bytes %d' %
                  (times[0], statistics.median(times[1:]), len(data)), flush=True)
        if turns == 1:
            elapsed, body, compressed = timed_get(core, SPACE + '/snapshot', 'gzip')
            if compressed:
                decoded = json.loads(gzip.decompress(body))
                assert decoded['tasks'] == obj['tasks']
                assert [t['id'] for t in decoded['topics']] == [t['id'] for t in obj['topics']]
                print('gzip ms %.2f bytes %d' % (elapsed, len(body)), flush=True)
        if tasks == 10000 and not archived:
            times = []
            for _ in range(5):
                elapsed, body, _ = timed_get(core, '/v1/snapshot?projects_only=true')
                times.append(elapsed)
            assert json.loads(body)['projects'] == [
                {k:v for k,v in item.items() if k not in ('hostId','deviceName')}
                for item in obj['projects']
            ]
            print('project list median ms %.2f bytes %d' % (statistics.median(times), len(body)), flush=True)
        if turns == 1 and obj.get('revision'):
            revision = obj['revision']
            times = []
            for _ in range(9):
                start = time.perf_counter()
                assert core.request(SPACE+'/snapshot?revision='+revision) == {'unchanged': True}
                times.append((time.perf_counter()-start)*1000)
            print('unchanged poll ms %.2f' % statistics.median(times), flush=True)
            core.request('/v1/topics', dict(project_id='inspiration', title='New draft', worktree=False))
            changed = core.request(SPACE+'/snapshot?revision='+revision)
            assert len(changed['topics']) == tasks - archived + 1
        if turns == 1 and tasks == 10000 and not archived:
            active_poll(core, bool(obj.get("revision")))
        if turns > 1:
            bench_writes(core, SPACE + paths[-1])
    finally:
        core.stop()


def legacy_workspace(root, baseline):
    # Seed before any version of Core opens the database. Both builds run
    # their own migrations, including real usage settlement for old turns.
    data = root / 'data'
    data.mkdir()
    if baseline:
        # Older binaries need their own schema (e.g. the former card_events view).
        bootstrap = isolated(root / 'initial')
        try:
            bootstrap.start(baseline)
        finally:
            bootstrap.stop()
        with closing(sqlite3.connect(root/'initial/data/cala.sqlite')) as source:
            if source.execute("PRAGMA user_version").fetchone()[0] < 15:
                db = sqlite3.connect(data / 'cala.sqlite')
                source.backup(db)
                db.execute("UPDATE projects SET workdir=? WHERE id='inspiration'",
                           (str(data/'inspiration'),))
                return db
    db = sqlite3.connect(data / 'cala.sqlite')
    db.executescript((ROOT / 'crates/cala-core/src/sqlite/schema.sql').read_text())
    db.execute("INSERT INTO projects(id,name,workdir) VALUES ('inspiration','Inspiration',?)",
               (str(data / 'inspiration'),))
    db.executescript("""
        INSERT INTO spaces(id,name,inspiration_id,feishu_connections)
            VALUES ('personal','Personal','inspiration',json_array('default'));
        INSERT INTO space_projects VALUES ('inspiration','personal');
        PRAGMA user_version=1;
    """)
    return db


def isolated(root):
    core = Core(root, 'data')
    # Keep automatic public price refreshes off the network for this test.
    core.env.update(CODEX_HOME=str(root/'codex'), CLAUDE_CONFIG_DIR=str(root/'claude'),
                    HTTPS_PROXY='http://127.0.0.1:1', https_proxy='http://127.0.0.1:1',
                    NO_PROXY='127.0.0.1,localhost', no_proxy='127.0.0.1,localhost')
    return core


def seed_requests(db):
    visible, archived = (put_task(db, i) for i in (1, 2))
    db.execute("UPDATE topics SET archived_at=1 WHERE entry_task_id=?", (archived,))
    db.execute("UPDATE tasks SET status='needs_input'")
    fields = json.dumps({'questions': [dict(id='a', question='A' * 2048)]})
    db.executemany("""INSERT INTO requests VALUES
        (?,?,?,'item/tool/requestUserInput',?,?,NULL)""",
        ((str(i), visible if i <= 100_000 else archived, str(i),
          '{}' if i < 100_000 else fields, 'answered' if i < 100_000 else 'pending')
         for i in range(101_001)))


def bench_requests(core, binary):
    start = time.perf_counter()
    core.start(binary)
    try:
        print(binary.name, 'startup ms', round((time.perf_counter()-start)*1000, 2), flush=True)
        times = []
        for _ in range(10):
            start = time.perf_counter()
            obj = core.request(SPACE + '/snapshot')
            times.append((time.perf_counter()-start)*1000)
            assert obj['requests'][0]['id'] == '100000'
            assert len(obj['requests']) == (1 if len(obj['topics']) == 1 else 1_001)
        print('approvals median ms %.2f count %d' % (
            statistics.median(times[1:]), len(obj['requests'])), flush=True)
    finally:
        core.stop()


def bench_year(binary):
    """Saturated ledger for builds with the v15 daily history schema."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        core = isolated(root)
        core.start(binary)
        core.stop()
        today = dt.date.today()
        days = [int(dt.datetime.combine(today - dt.timedelta(days=364-i), dt.time()).timestamp() * 1000)
                for i in range(366)]
        projects = 40
        with closing(sqlite3.connect(root/'data/cala.sqlite')) as db:
            if db.execute("PRAGMA user_version").fetchone()[0] < 15:
                raise ValueError('--suite year requires a Core build with daily usage history')
            db.executemany("INSERT INTO projects(id,name,workdir) VALUES(?,?,?)",
                           ((str(i), f'Cala Test {i}', tmp) for i in range(projects)))
            db.executemany("INSERT INTO space_projects VALUES(?,'personal')", ((str(i),) for i in range(projects)))
            db.executemany("""
                INSERT INTO token_usage_history
                    (day_ms,project_id,agent,model,account,basis,turns,input,output,cached,total,cache_input,
                     cache_read,cost_usd,reported,estimated,rate_tokens,rate_ms)
                VALUES(?,?,'codex',?,?,'',2,900,100,800,1000,900,800,0.1,0,1,0,0)""",
                ((day, str(i), 'm'+str(j), 'a'+str(j))
                 for day in days[:-1] for i in range(projects) for j in range(5)))
            db.commit()
        core.start(binary)
        try:
            query = '/token-activity?boundaries_ms=' + ','.join(map(str, days))
            for suffix in ('', '&project_id=3'):
                times = []
                for _ in range(8):
                    start = time.perf_counter()
                    response = core.request(SPACE + query + suffix)
                    times.append((time.perf_counter() - start) * 1000)
                    assert len(response['days']) == 365
                    expected = 365 * 5000 * (1 if suffix else projects)
                    assert sum(d['total_tokens'] for d in response['days']) == expected
                print(binary.name, 'year', suffix or 'all', 'ms', round(statistics.median(times), 2), flush=True)
            for prefix in (SPACE, '/v1/spaces/personal'):
                _, plain, _ = timed_get(core, prefix + query, 'gzip;q=0')
                _, body, compressed = timed_get(core, prefix + query, 'gzip')
                decoded = gzip.decompress(body) if compressed else body
                assert json.loads(decoded) == json.loads(plain)
                print(prefix, 'year bytes', len(plain), 'wire', len(body), flush=True)
            bench_writes(core, SPACE + query)
        finally:
            core.stop()


def bench_teams(binary):
    """Two simultaneous agents per topic, with real gaps between rounds."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        core = isolated(root)
        with closing(legacy_workspace(root, None)) as db:
            # More sessions than fit in the hot card cache.
            seed(db, 2000, 10, 0)
            db.execute("UPDATE tasks SET topic_id=(SELECT id FROM topics WHERE rowid=tasks.rowid-1) WHERE rowid%2=0")
            db.execute("DELETE FROM topics WHERE rowid%2=0")
            db.execute("""UPDATE events SET created_at=strftime('%Y-%m-%dT%H:%M:%fZ',created_at,'+20 seconds')
                          WHERE kind='completed'""")
            db.commit()
        core.start(binary)
        try:
            times = []
            for _ in range(6):
                elapsed, body, _ = timed_get(core, SPACE + '/snapshot?cards=true')
                times.append(elapsed)
            topics = json.loads(body)['topics']
            assert len(topics) == 1000
            for topic in topics:
                assert topic['timing']['running_ms'] == 200000, topic
                assert topic['usage']['total_tokens'] == 20000, topic
            print(binary.name, 'teams first ms %.2f median ms %.2f' %
                  (times[0], statistics.median(times[1:])), flush=True)
        finally:
            core.stop()


def bench_ui(binary):
    """Exercise the embedded app, the bottom of a long lane and the separate archive."""
    for archived in (0, 9900):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            with closing(legacy_workspace(root, None)) as db:
                seed(db, 10000, 1, archived)
                db.commit()
            core = isolated(root)
            core.env.pop('CALA_APP_HTML', None)
            core.start(binary)
            try:
                url = f'http://127.0.0.1:{core.port}'
                invite = core.request('/v1/pairing/invites', dict(local_url=url))
                grant = core.request('/v1/pairing/claim', dict(device_name='Chrome', code=invite['qr_payload']['code']))
                print(binary.name, 'tasks 10000 archived', archived, flush=True)
                subprocess.run(['node', str(ROOT / 'scripts/bench_board.cjs'), url, str(archived)],
                               env=dict(os.environ, CALA_DEVICE_TOKEN=grant['token']), check=True)
            finally:
                core.stop()


def bench_context(binary):
    """A cold read after restart, then repeat the same incremental metrics poll."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        core = isolated(root)
        with closing(legacy_workspace(root, None)) as db:
            seed(db, 1, 3001, 0)
            task = db.execute('SELECT task_id FROM sessions').fetchone()[0]
            db.commit()
        cold, warm = [], []
        for _ in range(5):
            core.start(binary)
            try:
                for samples in (cold, warm, warm):
                    elapsed, body, _ = timed_get(core, f'/v1/tasks/{task}?metrics=true')
                    assert json.loads(body)['session']['context_usage']['used_tokens'] == 1000
                    samples.append(elapsed)
            finally:
                core.stop()
        print(binary.name, 'context cold median ms %.2f warm median ms %.2f' %
              (statistics.median(cold), statistics.median(warm)), flush=True)


def bench_sessions(binary):
    """Interactive replies during long history reads and a full board refresh."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        core = isolated(root)
        with closing(legacy_workspace(root, None)) as db:
            seed(db, 10000, 1, 0)
            task = db.execute('SELECT id FROM tasks WHERE rowid=1').fetchone()[0]
            line = 'src/api/workspace.rs:132: token activity in project switched: finished.\\n'
            payload = json.dumps(dict(method='item/commandExecution/outputDelta',
                                      params=dict(delta=line * 920, turnId='1')))
            db.executemany("INSERT INTO events(task_id,kind,payload) VALUES(?,'agent.frame',?)",
                           [(task, payload)] * 100)
            db.commit()
        core.start(binary)
        try:
            live = core.request('/v1/topics/start', dict(project_id='inspiration', title='Test',
                                                         worktree=False, prompt='hello'))['task']['id']
            wait_status(core, live, 'completed')
            page = '/v1/events?' + urlencode(dict(task_id=task, tail='true', requests='true'))
            assert len(core.request(page)['events']) == 100
            board = SPACE + '/snapshot?cards=true'
            with ThreadPoolExecutor(max_workers=4) as pool:
                for label, paths in [('idle', []), ('page', [page]), ('board', [board]),
                                     ('board + 3 pages', [board, page, page, page])]:
                    samples = []
                    for _ in range(12):
                        reads = [pool.submit(timed_get, core, path, 'gzip') for path in paths]
                        if reads:
                            time.sleep(.002)
                        start = time.perf_counter()
                        core.request('/v1/tasks/' + live + '/reply', dict(prompt='hello'))
                        samples.append((time.perf_counter() - start) * 1000)
                        wait_status(core, live, 'completed')
                        for read in reads:
                            read.result()
                    print(binary.name, label, 'reply median ms %.2f max ms %.2f' %
                          (statistics.median(samples), max(samples)), flush=True)
        finally:
            core.stop()


def bench_prompts(binary):
    """Long, distinct prompts with a reproducible vocabulary and Unicode headings."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        rng = random.Random(21)
        heading = 'Please check this build 🔧'
        words = ('file change list approval report fix topic workspace git web model account '
                 'task update name setup upload new status event interface review build test').split()
        with closing(legacy_workspace(root, None)) as db:
            seed(db, 5000, 1, 0)
            prompts = ((heading + '\n' + ' '.join(rng.choices(words, k=700)), i) for i in range(1, 5001))
            db.executemany("UPDATE tasks SET prompt=? WHERE rowid=?", prompts)
            db.execute("UPDATE topics SET prompt=(SELECT prompt FROM tasks WHERE id=topics.entry_task_id)")
            task, prompt = db.execute("SELECT id,prompt FROM tasks WHERE rowid=1").fetchone()
            db.commit()
        core = isolated(root)
        core.start(binary)
        try:
            path = SPACE + '/snapshot'
            for coding in ('identity', 'gzip'):
                times = []
                for _ in range(5):
                    elapsed, data, compressed = timed_get(core, path + '?cards=true', coding)
                    times.append(elapsed)
                print(binary.name, coding, 'median ms %.2f bytes %d' % (statistics.median(times), len(data)), flush=True)
                board = json.loads(gzip.decompress(data) if compressed else data)
                assert len(board['tasks']) == len(board['topics']) == 5000
                # An older build ignores the cards query and returns the complete prompt.
                if 'prompt_heading' in board['tasks'][0]:
                    assert all(t['prompt_heading'] == heading and 'prompt' not in t for t in board['tasks'])
                    assert all(t['prompt_from_entry'] and 'prompt' not in t for t in board['topics'])
                else:
                    assert all(t['prompt'].startswith(heading) for t in board['tasks'])
            assert core.request('/v1/tasks/' + task)['prompt'] == prompt
            assert core.request(path)['tasks'][0]['prompt'] == prompt
        finally:
            core.stop()


def bench_peers(binary):
    """Two local Core processes share an active board through real pairing."""
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        home = Path(tmp).resolve()
        pair = []
        for name in ('viewer', 'executor'):
            root = home/name
            root.mkdir()
            with closing(legacy_workspace(root, None)) as db:
                seed(db, 5000, 1, 0)
                db.commit()
            core = isolated(root)
            stack.callback(core.stop)
            core.start(binary)
            core.request('/v1/device/info')
            pair.append(core)
        viewer, executor = pair
        invite = executor.request('/v1/pairing/invites', dict(local_url=f'http://127.0.0.1:{executor.port}'))
        viewer.request('/v1/peers', dict(qr_payload=invite['qr_payload'], device_name='Viewer', name='Executor'))
        path = SPACE + '/snapshot'
        data = viewer.request(path)
        assert len(data['topics']) == len(data['tasks']) == 10_000 and not data['unavailable']
        revision = data.get('revision')
        route = path + ('?' + urlencode({'revision': revision}) if revision else '')
        times = []
        for _ in range(7):
            elapsed, body, _ = timed_get(viewer, route)
            times.append(elapsed)
            result = json.loads(body)
            if revision:
                assert result == {'unchanged': True}, list(result)
            else:
                assert len(result['topics']) == 10_000 and not result['unavailable']
        print(binary.name, 'two hosts median ms %.2f bytes %d' % (statistics.median(times), len(body)), flush=True)
        executor.request('/v1/topics', dict(project_id='inspiration', title='Remote', worktree=False))
        assert len(viewer.request(route)['topics']) == 10_001


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('before', type=Path)
    parser.add_argument('after', type=Path, nargs='?')
    suites = {
        'context': bench_context,
        'peers': bench_peers,
        'year': bench_year,
        'prompts': bench_prompts,
        'sessions': bench_sessions,
        'teams': bench_teams,
        'ui': bench_ui,
    }
    parser.add_argument('--suite', choices=['workspace', 'approvals', *suites], default='workspace')
    args = parser.parse_args()
    if args.suite in suites:
        measure = suites[args.suite]
        measure(args.before)
        if args.after:
            measure(args.after)
        return
    cases = [(100, 1, 0), (10000, 1, 9900), (10000, 1, 0), (1, 3001, 0)]
    for size in cases if args.suite == 'workspace' else [()]:
        if size:
            print('tasks %d turns %d archived %d' % size, flush=True)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            core = isolated(root)
            with closing(legacy_workspace(root, args.before if args.after else None)) as db:
                if size:
                    seed(db, *size)
                else:
                    seed_requests(db)
                db.commit()
            run = bench if size else bench_requests
            if args.after:
                shutil.copytree(root/'data', root/'candidate')
                with closing(sqlite3.connect(root/'candidate/cala.sqlite')) as db:
                    db.execute("UPDATE projects SET workdir=? WHERE id='inspiration'",
                               (str(root/'candidate/inspiration'),))
                    db.commit()
            run(core, args.before, *size)
            if args.after:
                core.env['CALA_DATA_DIR'] = str(root/'candidate')
                run(core, args.after, *size)


if __name__ == '__main__':
    main()
