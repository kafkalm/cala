"""Verify a long history read leaves the Core writer and a single Tokio worker free."""
import json
import os
import sqlite3
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path

from smoke_peers import Core


def exercise(core, data):
    topic = core.request('/v1/topics', dict(project_id='inspiration', title='History'))
    task = core.request('/v1/tasks', dict(topic_id=topic['id'], title='Test', prompt='Goal'))
    route = '/v1/tasks/' + task['id']
    history = route + '/session/history'
    (data / 'inspiration' / 'test.md').write_text('test')
    hidden = dict(type='stream_event', event=dict(delta=dict(type='input_json_delta', partial_json='part')))
    reply = dict(type='assistant', message=dict(content=[dict(type='text', text='answer')]))

    def frame(event):
        return json.dumps({'method': 'claude/event', 'params': {'event': event}})

    with closing(sqlite3.connect(data / 'cala.sqlite')) as db:
        # The draft has no checkout. Open the fixture directly in the temporary project.
        db.execute("UPDATE task_execution SET worktree=NULL WHERE task_id=?", (task['id'],))
        # After 75,000 events, the page and its probe span 3,307 Claude frames.
        db.execute("""
            WITH RECURSIVE frames(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM frames WHERE n<82500)
            INSERT INTO events(id,task_id,kind,payload)
            SELECT 905000+n, ?, CASE WHEN n=1 THEN 'session.ready' ELSE 'agent.frame' END,
                   CASE WHEN n=1 THEN '{"agent":"claude"}'
                        WHEN n BETWEEN 75001 AND 78307
                             AND (n-75000)*46/3307 > (n-75001)*46/3307 THEN ?
                        ELSE ? END FROM frames
        """, (task['id'], frame(reply), frame(hidden)))
        db.commit()
        start = time.monotonic()
        page = core.request(history + '?after=980000&limit=45')
        print('Page (ms)', round((time.monotonic() - start) * 1000, 2))
        assert len(page['entries']) == 45 and page['next_after'] == 983236
        assert all(e['agent'] == 'claude' and e['text'] == 'answer' for e in page['entries'])

        with ThreadPoolExecutor(1) as pool:
            start = time.monotonic()
            pending = pool.submit(core.request, history + '?limit=100')
            time.sleep(.02)
            probe = time.monotonic()
            assert core.request('/health') == {'status': 'ok'}
            write = time.monotonic()
            core.request(route + '/file', dict(path='test.md'))
            end = time.monotonic()
            assert db.execute("SELECT 1 FROM events WHERE task_id=? AND kind='file.opened'",
                              (task['id'],)).fetchone()
            # A new visible row distinguishes an already open snapshot from a queued request.
            db.execute("INSERT INTO events(task_id,kind,payload) VALUES(?,'session.external',?)",
                       (task['id'], json.dumps(dict(text='later'))))
            db.commit()
            assert not pending.done(), 'Health check or event write stalled behind history'
            result = pending.result()
            times = time.monotonic() - start, write - probe, end - write
            print('Full scan, health, event write (ms)', *(round(t * 1000, 2) for t in times))
            assert len(result['entries']) == 46 and result['next_after'] is None
            later, = core.request(history + '?after=983307')['entries']
            assert later['text'] == 'later'
            assert core.request(history + '?q=later')['matches'] == [dict(event=later['event_id'], count=1)]


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        core = Core(root, 'data')
        core.env = {k: v for k, v in core.env.items() if k in ('CALA_LISTEN', 'CALA_TOKEN', 'CALA_DATA_DIR')}
        core.env.update(PATH=os.environ['PATH'], HOME=tmp, TOKIO_WORKER_THREADS='1',
                        HTTPS_PROXY='http://127.0.0.1:1')
        try:
            core.start()
            exercise(core, root / 'data')
        finally:
            core.stop()
