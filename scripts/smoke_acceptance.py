"""Race criteria against a real Core, Git and local model fixture."""
import tempfile
import time
import uuid
from pathlib import Path

from smoke_peers import Core


def wait(read, done):
    for _ in range(180):
        data = read()
        if done(data):
            return data
        time.sleep(.1)
    raise AssertionError(data)


def run(core):
    def call(path, *args, **kwargs):
        return core.request('/v1/' + path, *args, **kwargs)

    a = dict(agent='codex', model='fixture-lead')
    b = dict(agent='codex', model='fixture-worker')
    args = dict(project_id='inspiration', prompt='fixture-acceptance')
    history = []

    def discuss(feedback=''):
        answer = call('race-criteria', dict(**args, request_id=str(uuid.uuid4()), agent=a, branches=[],
                                            history=history, feedback=feedback))
        assert answer['base'] and answer['message']
        history.append(dict(user=feedback, message=answer['message'], criteria=answer['criteria']))
        return dict(agent=a, base=answer['base'], criteria=answer['criteria'])

    question = discuss()
    assert not question['criteria']
    assert len(discuss('全部，空列表也能导出。')['criteria']) == 2
    plan = discuss('中文在 Excel 里也要正常显示。')
    assert len(plan['criteria']) == 3
    assert not call('snapshot')['tasks']
    blank = dict(plan, criteria=[dict(title='范围', description=' ')])
    for invalid in [question, blank, dict(plan, base='outdated'), dict(plan, commands=[])]:
        call('topics/start', dict(**args, title='Invalid', race=dict(kind='individual',
             contestants=[dict(agent=a),dict(agent=b)], acceptance=invalid)), expected=(400,422))
    assert not call('snapshot')['tasks']

    def race(plan, kind='individual', num=2):
        contestants = [dict(agent=agent, **(dict(worker=b) if kind == 'team' else {}))
                       for agent in [a, b] * (num // 2)]
        created = call('topics/start', dict(**args, title='Export', race=dict(
            kind=kind, contestants=contestants, acceptance=plan)))
        path = 'races/' + created['race']
        entries = wait(lambda: call(path), lambda rows: all(row['status'] == 'completed' for row in rows))
        return path, [row['id'] for row in entries]

    def result(path):
        return wait(lambda: call(path), lambda row: row.get('state') not in (None, 'checking'))

    path, (left, right) = race(plan)
    one = path + '/checks/' + left
    two = path + '/checks/' + right
    data = result(one)
    assert data['state'] == 'passed' and data['criteria'] == plan['criteria'], data
    assert len(data['results']) == 3 and all(row['evidence'] for row in data['results'])
    assert call('tasks/'+left)['prompt'] == args['prompt']
    failed = result(two)
    assert failed['state'] == 'failed' and failed['results'][0]['state'] == 'failed', failed
    assert call(path + '/adopt', dict(task_id=right))['acceptance'] == 'failed'
    tree = Path(call('tasks/' + left)['worktree'])
    (tree/'new-file').touch()
    assert call(path + '/adopt', dict(task_id=left))['acceptance'] == 'stale'
    call('tasks/' + left + '/reply', dict(prompt='Recheck'))
    rerun = result(one)
    assert rerun['version'] != data['version'] and rerun['state'] == 'passed'
    assert result(two)['version'] == failed['version']
    call(path + '/adopt', dict(task_id='original'))
    path, roots = race(plan, 'team')
    for root in roots:
        data = result(path + '/checks/' + root)
        assert data['criteria'] == plan['criteria'] and len(data['results']) == 3
    call(path + '/adopt', dict(task_id='original'))
    # The parent commander only receives candidates with verified evidence.
    parent = call('topics/start', dict(project_id='inspiration', title='Worker race',
                  prompt='Start', orchestrate=True, commander=a, **b))['task']
    wait(lambda: call('tasks/'+parent['id']), lambda task: task['status']=='completed')

    def workers(criteria):
        return call('topics/'+parent['topic_id']+'/races', dict(prompt='fixture-acceptance',
            race=dict(kind='worker', commander=parent['id'], automatic=True,
                      contestants=[dict(agent=a),dict(agent=b)], acceptance=criteria)))['race']

    checked = workers(plan)
    decision = wait(lambda: call('races/'+checked+'?summary=true'), lambda data: data.get('decision'))
    assert decision['decision'] == decision['entries'][0]['id']
    wait(lambda: call('tasks/'+parent['id']), lambda task: task['status']=='completed')
    # Missing evidence returns control to the user, even with automatic selection on.
    rid = workers(dict(plan, criteria=[dict(title='unknown', description='No evidence')]))

    def summary():
        return next(r for t in call('snapshot')['topics'] if t['id'] == parent['topic_id']
                    for r in t['races'] if r['id'] == rid)

    assert not wait(summary, lambda row: row.get('needs_decision'))['automatic']
    for entry in call('races/' + rid):
        report = result('races/' + rid + '/checks/' + entry['id'])
        assert report['state'] == 'review' and report['results'][0]['state'] == 'review', report
    call('races/' + rid + '/adopt', dict(task_id='original'))
    path, roots = race(plan, num=20)
    assert [result(path + '/checks/' + root)['state'] for root in roots] == ['passed', 'failed'] * 10
    assert call(path + '/adopt', dict(task_id=roots[0]))['decision'] == roots[0]
    print('PASS multi-turn clarification, confirmation, isolated review, stale result, selective rerun, teams, automatic decisions, 20 entries')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        core = Core(Path(tmp), 'checks')
        try:
            core.start()
            run(core)
        finally:
            core.stop()
