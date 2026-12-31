"""End-to-end lifetime checks. Uses one isolated Core and its own real Git worktrees."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep
from uuid import uuid4
import argparse
import sqlite3
import subprocess

from smoke_peers import Core


def eventually(read, timeout=8):
    end = monotonic()+timeout
    while monotonic() < end:
        result = read()
        if result:
            return result
        sleep(.05)
    raise AssertionError(f"Timed out waiting for {read}")


def check(tmp, rounds):
    host = Core(tmp, "host")
    marker = tmp/'exiting'
    host.env.update(CALA_SESSION_IDLE_SECS='1', CALA_TEST_RETIRE_MARKER=str(marker),
                    CALA_TEST_RETIRE_TICKS='850')
    api = host.request

    def processes(path):
        return api(path+'/session/processes')['processes']

    def cleanup_reason(tree):
        def result():
            data = api('/v1/git/worktrees/usage?poll=true')
            return next((entry['reason'] for entry in data.get('cleanup', [])
                         if entry['worktree'] == tree.name), None)
        return eventually(result)

    def task(prompt):
        row = api('/v1/topics/start', dict(project_id='inspiration', title=prompt, prompt=prompt))
        path = '/v1/tasks/'+row['task']['id']
        eventually(lambda: api(path)['status']=='completed')
        return path

    def archive(path):
        saved = api(path)
        board = api('/v1/snapshot')
        unread = next(t.get('unread_event') for t in board['tasks'] if t['id']==saved['id'])
        if unread:
            api('/v1/tasks/read', {saved['id']:unread})
        api('/v1/topics/'+saved['topic_id']+'/archive', {})

    try:
        host.start()
        path = task('fixture-heartbeat')
        native = api(path)['session']['native_session_id']
        before = processes(path)[0]['pid']
        # Both incoming frames and read-only controls keep arriving past the deadline.
        def cold():
            api(path+'/session/prediction',dict(turn='no-such-turn'))
            return not processes(path)
        eventually(cold,4)
        assert api(path+'/session/restore', {}) is False
        assert not processes(path)
        print('PASS continuous idle traffic, no prewarming')
        slow = task('fixture-retire')
        pid = processes(slow)[0]['pid']
        eventually(marker.exists)
        sleep(3.25)
        assert processes(slow)[0]['pid'] == pid
        assert api(slow+'/session/processes')['retirement']['reason']=='exit_timeout'
        api(slow+'/reply',dict(prompt='too late',expected_idle=True),expected=409)
        marker.unlink()
        eventually(lambda: not processes(slow))
        print('PASS no group kill or duplicate agent on slow EOF')

        tree = Path(api(path)['worktree'])
        def git(*args):
            return subprocess.check_output(['git','-C',tree,*args])
        (tree/'edits').write_text('index')
        git('add','edits')
        (tree/'edits').write_text('working')
        (tree/'new').write_bytes(b'\x00other')
        archive(path)
        eventually(lambda:not tree.exists())
        for _ in range(20):
            assert api(path)['supports_passive_reads']
            assert not api(path+'/files',['edits','new'])
            assert not api(path+'/session/restore',{})
            assert api(path+'/skills') == {'headers':[]}
            for url in ('file?path=edits&','files?','changes?'):
                assert api(path+'/'+url+'existing_only=true',expected=404)['error']=='checkout_absent'
        assert not tree.exists() and not processes(path)
        print('PASS passive file, image, history and change probes leave checkout absent')
        api(path+'/reply',dict(prompt='still archived',expected_idle=True),expected=409)
        api('/v1/topics/'+api(path)['topic_id']+'/archive',method='DELETE')
        # A single transport key survives duplicate submissions from two clients.
        assert rounds > 0
        starts = set()
        with ThreadPoolExecutor(2) as pool:
            for n in range(rounds):
                if n % 10 == 0:
                    eventually(lambda: not processes(path))
                key = str(uuid4())

                def submit(_):
                    return api(path+'/reply', dict(prompt=f'once {n}', expected_idle=True),
                               key, expected=(200, 202))

                answers = list(pool.map(submit, range(2)))
                receipt = api('/v1/operations/'+key)
                assert receipt['state']=='finished' and receipt['status']==200, receipt
                start = receipt['result']['start']
                starts.add(start)
                assert all(a.get('start')==start or a.get('state')=='pending' for a in answers)
                eventually(lambda: api(path)['status']=='completed')
                assert api(path)['session']['native_session_id']==native
                assert submit(0)['start']==start
        assert len(starts)==rounds
        assert processes(path)[0]['pid']!=before
        with sqlite3.connect(tmp/'host'/'cala.sqlite') as db:
            total = db.execute("SELECT count(*) FROM events WHERE task_id=? AND kind='started'",
                               (path.split('/')[-1],)).fetchone()[0]
            assert total == rounds+1
        print(f'PASS {rounds} concurrent duplicate deliveries and receipt replays')
        assert (tree/'edits').read_text()=='working' and git('show',':edits')==b'index'
        assert (tree/'new').read_bytes()==b'\x00other'
        print('PASS cold send restored native ID, staged, unstaged and binary data exactly once')

        # Age a committed reply without waiting a week. A recent steering
        # rejection is still recoverable and the transcript must survive both.
        rejected = str(uuid4())
        api(path+'/steer', dict(prompt='late', expected_turn_id='previous'), rejected, expected=409)
        host.stop()
        with sqlite3.connect(tmp/'host'/'cala.sqlite') as db:
            assert db.execute("""UPDATE peer_operations
                SET message_finished_at=message_finished_at-8*86400
                WHERE id=? AND message_finished_at IS NOT NULL""", (key,)).rowcount == 1
            assert db.execute('SELECT message_finished_at FROM peer_operations WHERE id=?',
                              (rejected,)).fetchone()[0]
        host.env['CALA_SESSION_IDLE_SECS']='0'
        host.start()
        eventually(lambda: api('/v1/operations/'+key, expected=(200,404)).get('error'))
        assert api('/v1/operations/'+rejected)['status'] == 409
        with sqlite3.connect(tmp/'host'/'cala.sqlite') as db:
            assert db.execute("SELECT count(*) FROM events WHERE task_id=? AND kind='started'",
                              (path.split('/')[-1],)).fetchone()[0] == total
        print('PASS expired message receipt removed, recent rejection and conversation preserved')

        path = task('fixture-long-handoff')
        session = api(path)
        events = '/v1/events?task_id='+session['id']
        before = api(events)
        assert any(len(e['payload'].get('params', {}).get('item', {}).get('aggregatedOutput', '')) == 120000
                   for e in before['events'])
        archive(path)

        def packed():
            with sqlite3.connect(tmp/'host'/'cala.sqlite') as db:
                return db.execute("SELECT count(*) FROM events WHERE task_id=? AND frame_gzip IS NOT NULL",
                                  (session['id'],)).fetchone()[0]

        assert eventually(packed) == 1
        assert api(events) == before
        api('/v1/topics/'+session['topic_id']+'/archive', method='DELETE')
        assert api(events) == before
        api(path+'/reply', dict(prompt='continue', expected_idle=True))
        eventually(lambda: api(path)['status']=='completed')
        assert api(path)['session']['native_session_id']==session['session']['native_session_id']
        assert packed()==1
        print('PASS archived command round-trips, restores and continues on the original thread')

        api('/v1/git/worktrees',dict(merged_branch_expiry_days=0),method='PATCH')
        path = task('both disabled')
        tree = Path(api(path)['worktree'])
        archive(path)
        sleep(1.5)
        assert processes(path) and tree.exists()
        assert cleanup_reason(tree) == 'waiting_for_exit'
        host.stop()
        # No registration survives restart. A live, independently launched
        # process using the checkout must still veto disk cleanup.
        with subprocess.Popen(['sleep','20'], cwd=tree) as service:
            try:
                host.start()
                api('/v1/git/worktrees',dict(merged_branch_expiry_days=0),method='PATCH')
                assert cleanup_reason(tree) == 'in_use'
                assert service.poll() is None and tree.exists()
            finally:
                service.terminate()
        api('/v1/git/worktrees',dict(merged_branch_expiry_days=0),method='PATCH')
        eventually(lambda:not tree.exists())
        print('PASS restart protects a detached working directory until its process exits')
        assert not processes(path)
        api(path+'/files?path=')
        assert tree.exists() and not processes(path)
        api('/v1/git/worktrees',dict(merged_branch_expiry_days=0),method='PATCH')
        sleep(.5)
        assert tree.exists()
        print('PASS disabled branch expiry and disabled idle exit, manual file reopen without Agent')
        host.stop()
        host.env['CALA_SESSION_IDLE_SECS']='600'
        host.start()
        path = task('expedite idle')
        tree = Path(api(path)['worktree'])
        assert processes(path)
        branch = api('/v1/projects/inspiration/branches')['current']
        other = api('/v1/tasks', dict(topic_id=api(path)['topic_id'], title='Independent',
                    agent='codex', prompt='hello', base_branch='refs/heads/'+branch))
        second = '/v1/tasks/'+other['id']
        api(second+'/run', {})
        eventually(lambda: api(second)['status']=='completed')
        independent = Path(api(second)['worktree'])
        assert independent != tree and independent.exists()
        # The Topic tree appears in both topics and task_execution.
        usage = api('/v1/git/worktrees/usage')
        assert next(t for t in usage['topics'] if t['id']==other['topic_id'])['count']==2
        board = api('/v1/snapshot')
        api('/v1/tasks/read',{t['id']:t['unread_event'] for t in board['tasks']
                              if t['id']==other['id'] and t.get('unread_event')})
        archive(path)
        eventually(lambda: not tree.exists() and not independent.exists())
        assert not processes(path) and not processes(second)
        api(second+'/files?path=')
        assert independent.exists() and not tree.exists() and not processes(second)
        print('PASS archive drops both Agents, counts shared paths once and restores one independent branch')
    finally:
        marker.unlink(missing_ok=True)
        host.stop()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rounds', type=int, default=1, help='Repeated duplicate deliveries, every tenth after retirement')
    args = parser.parse_args()
    with TemporaryDirectory(prefix='cala-reclamation-') as directory:
        check(Path(directory), args.rounds)
