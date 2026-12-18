"""Check session isolation at fan-out using real Core and lightweight app-server peers."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import tempfile
import time

from smoke_peers import Core


def check(core, count):
    request = core.request
    topic = request('/v1/topics', dict(project_id='inspiration', title='Process isolation'))

    def start(i):
        task = request('/v1/tasks', dict(topic_id=topic['id'], title=f'Session {i}', prompt='hold'))
        route = '/v1/tasks/' + task['id']
        request(route + '/run', {})
        return route

    def wait(route, status):
        for _ in range(200):
            task = request(route)
            session = task['session']
            if task['status'] == status and (status != 'running' or session['active_turn_id']):
                return session['native_session_id']
            time.sleep(.05)
        raise TimeoutError((route, status, task['status']))

    def identity(route):
        session = wait(route, 'running')
        tree = request(route + '/session/processes')['processes']
        assert [p['kind'] for p in tree if p['parent'] is None] == ['agent'], tree
        return session, tree[0]['pid']

    def finish(route):
        request(route + '/reply', dict(prompt='finish ' + route))
        return wait(route, 'completed')

    with ThreadPoolExecutor(max_workers=8) as pool:
        routes = list(pool.map(start, range(count)))
        list(pool.map(lambda route: wait(route, 'running'), routes))
        live = list(pool.map(identity, routes))
        assert all(len(set(column)) == count for column in zip(*live))
        request(routes[0] + '/interrupt', {})
        wait(routes[0], 'interrupted')
        assert list(pool.map(identity, routes[1:])) == live[1:]
        assert list(pool.map(finish, routes[1:])) == [session for session, _ in live[1:]]
        print(f'PASS {count} distinct session IDs and PIDs, 1 interrupted, {count-1} completed')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='cala-processes-') as tmp:
        host = Core(Path(tmp), 'data')
        host.env.update(CALA_SESSION_IDLE_SECS='600', CALA_RUN_TIMEOUT_SECS='90')
        try:
            host.start()
            check(host, 64)
        finally:
            host.stop()
