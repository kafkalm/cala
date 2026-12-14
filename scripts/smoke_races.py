"""Exercise race creation, team delegation, checkout isolation and decisions against Core."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import urllib.request
import urllib.error
import uuid

ROOT = Path(__file__).resolve().parents[1]
token = str(uuid.uuid4())
agent = dict(agent="codex", model="fixture-lead")
worker = dict(agent="codex", model="fixture-worker")


def call(path, body=None, key=None, expected=200):
    headers = {"Authorization": "Bearer " + token, "Content-Type": "application/json"}
    if key:
        headers["Idempotency-Key"] = key
    req = urllib.request.Request(base + "/v1/" + path, headers=headers,
                                 data=json.dumps(body).encode() if body is not None else None)
    try:
        response = urllib.request.urlopen(req, timeout=20)
    except urllib.error.HTTPError as e:
        response = e
    with response:
        data = response.read()
        assert response.status == expected, (path, data)
        return json.loads(data)


def finished(race):
    for _ in range(150):
        entries = call("races/" + race)
        if all(e["status"] == "completed" for e in entries):
            return [e["id"] for e in entries]
        for entry in entries:
            if entry["status"] == "failed":
                print(str(call("events?task_id=" + entry["id"]))[-1800:])
                raise AssertionError(entries)
        time.sleep(.1)
    raise AssertionError(entries)


def checkout(task):
    return Path(call("tasks/" + task)["worktree"])


def run():
    executables = call("agents/installations?executables_only=true")["agents"]
    assert any(row["id"] == "codex" and row["installed"] for row in executables)
    body = dict(project_id="inspiration", title="Team race", prompt="fixture-delegation",
                race=dict(kind="team", contestants=[dict(agent=agent, worker=worker)] * 2))
    key = str(uuid.uuid4())
    start = call("topics/start", body, key)
    assert call("topics/start", body, key) == start
    topic = start["topic"]["id"]
    a, b = finished(start["race"])
    left, right = checkout(a), checkout(b)
    for root in (a, b):
        config = call("tasks/" + root)["worker_config"]
        assert (config["agent"], config["model"]) == ("codex", "fixture-worker")
    assert left != right
    flows = call("orchestrations?topic_id=" + topic)
    assert len(flows) == 2
    for flow in flows:
        assert len(flow["dispatched_task_ids"]) == 2
        assert all(checkout(t) == checkout(flow["id"]) for t in flow["dispatched_task_ids"])
    assert (left / "worker-marker").read_text() == (right / "worker-marker").read_text() == "done"
    assert call("snapshot")["topics"][0]["status"] == "needs_you"

    def fork(kind, **kwargs):
        return call("topics/" + topic + "/races", dict(prompt="Review",
                    race=dict(kind=kind, contestants=[dict(agent=worker)] * 2, **kwargs)))["race"]

    child = fork("worker", commander=b)
    x, y = finished(child)
    assert (checkout(x) / "worker-marker").read_text() == "done"
    assert call("tasks/" + x + "/changes")["entries"] == []
    (checkout(y) / "worker-marker").write_text("chosen")
    (right / "other").write_text("parallel")
    (right / "worker-marker").write_text("conflict")
    call("races/" + child + "/adopt", dict(task_id=y), expected=400)
    assert (right / "worker-marker").read_text() == "conflict"
    (right / "worker-marker").write_text("done")
    call("races/" + child + "/adopt", dict(task_id=y))
    assert (right / "worker-marker").read_text() == "chosen"
    assert (right / "other").read_text() == "parallel"
    assert (left / "worker-marker").read_text() == "done"
    call("races/" + start["race"] + "/adopt", dict(task_id=b))
    call("races/" + start["race"] + "/adopt", dict(task_id=a), expected=400)
    assert call("snapshot")["topics"][0]["status"] == "done"
    task = call("tasks", dict(topic_id=topic, title="Continue", prompt="continue", agent="codex"))
    assert Path(task["worktree"]) == right
    assert call("snapshot")["topics"][0]["status"] == "working"
    call("tasks/" + task["id"] + "/run", {})

    def wait_done():
        for _ in range(100):
            if call("snapshot")["topics"][0]["status"] == "done":
                return
            time.sleep(.1)
        raise AssertionError("Follow-up session did not complete")

    wait_done()
    call("tasks/" + task["id"] + "/reply", dict(prompt="continue again", expected_idle=True))
    assert call("snapshot")["topics"][0]["status"] == "working"
    wait_done()
    next_race = fork("individual")
    c, d = finished(next_race)
    assert (checkout(c) / "worker-marker").read_text() == "chosen"
    (right / "other").write_text("changed")
    assert call("races/" + next_race + "/adopt", dict(task_id=d))["changed"]
    call("races/" + next_race + "/adopt", dict(task_id="original"))
    assert call("snapshot")["topics"][0]["status"] == "done"
    again = fork("individual")
    chosen, _ = finished(again)
    call("races/" + again + "/adopt", dict(task_id=chosen))
    assert call("snapshot")["topics"][0]["status"] == "done"
    nested = call("topics/start", {**body, "prompt": "fixture-race-tool"})
    roots = finished(nested["race"])
    assert all(e["summary"] == "Race selected" for e in call("races/" + nested["race"]))
    assert all((checkout(t) / "worker-marker").read_text() == "initial" for t in roots)
    print("PASS teams, rework, worker race, conflict, adoption and repeated race")


with tempfile.TemporaryDirectory() as temp:
    env = dict(os.environ, CALA_LISTEN="127.0.0.1:0", CALA_TOKEN=token, CALA_DATA_DIR=temp,
               CALA_CODEX_BIN=str(ROOT / "scripts/fixtures/codex.py"))
    with subprocess.Popen([ROOT / "target/debug/cala-core"], env=env, stderr=subprocess.PIPE, text=True) as core:
        try:
            base = "http://" + core.stderr.readline().split("listening on ")[1].split()[0]
            run()
        finally:
            core.terminate()
