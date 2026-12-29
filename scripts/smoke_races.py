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


def call(path, body=None, key=None, expected=200, method=None):
    headers = {"Authorization": "Bearer " + token, "Content-Type": "application/json"}
    if key:
        headers["Idempotency-Key"] = key
    req = urllib.request.Request(base + "/v1/" + path, headers=headers, method=method,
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


def prompts(task):
    entries = call("tasks/" + task + "/session/history?limit=100")["entries"]
    return [e["text"] for e in entries if e["role"] == "user"]


def wait_done(topic_id):
    for _ in range(100):
        row = next(t for t in call("snapshot")["topics"] if t["id"] == topic_id)
        if row["status"] == "done":
            return
        time.sleep(.1)
    raise AssertionError("Follow-up session did not complete")


def add_session(topic):
    task = call("tasks", dict(topic_id=topic, title="Notes", prompt="Notes", **worker))
    assert not task.get("race_state")
    path = "tasks/" + task["id"]
    call(path + "/run", {})
    for _ in range(100):
        if call(path)["status"] == "completed":
            return checkout(task["id"])
        time.sleep(.1)
    raise AssertionError("Parallel session did not complete")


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
    assert left.parent == right.parent and left.name.startswith("race-")
    assert left.name.rsplit("-",1)[0] == right.name.rsplit("-",1)[0]
    usage = call("git/worktrees/usage")
    while usage.get("scanning"):
        usage = call("git/worktrees/usage?poll=true")
    entry, = usage["topics"]
    assert entry["id"] == topic and entry["status"] == "needs_you"
    assert entry["count"] == usage["count"] == 2
    assert entry["bytes"] == usage["bytes"] > 0
    flows = call("orchestrations?topic_id=" + topic)
    assert len(flows) == 2
    for flow in flows:
        assert len(flow["dispatched_task_ids"]) == 2
        assert all(checkout(t) == checkout(flow["id"]) for t in flow["dispatched_task_ids"])
    assert (left / "worker-marker").read_text() == (right / "worker-marker").read_text() == "done"
    snapshot = call("snapshot")
    assert snapshot["topics"][0]["status"] == "needs_you"
    assert not snapshot["topics"][0].get("git")
    assert all(row["race_state"] == "candidate" for row in snapshot["tasks"])

    # A race-first Topic gets its own regular checkout on demand.
    original = add_session(topic)
    assert original not in (left, right)
    (original / "notes").write_text("keep")

    def fork(kind, topic_id=topic, **kwargs):
        return call("topics/" + topic_id + "/races", dict(prompt="Review",
                    race=dict(kind=kind, contestants=[dict(agent=worker)] * 2, **kwargs)))["race"]

    def decisions():
        return [i["race"] for i in call("bot/attention?space=personal")["items"] if i["kind"] == "race"]

    assert decisions() == [start["race"]]
    child = fork("worker", commander=b)
    x, y = finished(child)
    assert decisions() == [child]
    assert (checkout(x) / "worker-marker").read_text() == "done"
    assert call("tasks/" + x + "/changes")["entries"] == []
    (checkout(y) / "worker-marker").write_text("chosen")
    (right / "other").write_text("parallel")
    (right / "worker-marker").write_text("conflict")
    call("races/" + child + "/adopt", dict(task_id=y), expected=400)
    assert (right / "worker-marker").read_text() == "conflict"
    (right / "worker-marker").write_text("done")
    call("races/" + child + "/adopt", dict(task_id=y))
    assert decisions() == [start["race"]]
    assert (right / "worker-marker").read_text() == "chosen"
    assert (right / "other").read_text() == "parallel"
    assert (left / "worker-marker").read_text() == "done"
    assert prompts(y) == ["Review"] and prompts(b) == ["fixture-delegation"]
    before = call("tasks/" + b)["session"]["native_session_id"]
    assert call("races/" + start["race"] + "/adopt", dict(task_id=b))["changed"]
    adoption = dict(task_id=b, confirm=True, continue_prompt="采用这个方案，按原要求继续。")
    for _ in range(2):
        assert call("races/" + start["race"] + "/adopt", adoption)["decision"] == b
    call("races/" + start["race"] + "/adopt", dict(task_id=a), expected=400)
    wait_done(topic)
    assert call("tasks/" + b)["session"]["native_session_id"] == before
    assert prompts(a) == ["fixture-delegation"]
    assert prompts(b) == ["fixture-delegation", adoption["continue_prompt"]]
    assert call("races/" + start["race"] + "/adopt", adoption)["decision"] == b
    assert len(prompts(b)) == 2
    snapshot = call("snapshot")
    assert snapshot["topics"][0]["status"] == "done"
    states = {row["id"]: row.get("race_state") for row in snapshot["tasks"]}
    assert states[a] == states[x] == states[y] == "inactive"
    for flow in flows:
        expected = "inactive" if flow["id"] == a else None
        assert states[flow["id"]] == expected
        assert all(states[t] == expected for t in flow["dispatched_task_ids"])
    call("tasks/" + a + "/reply", dict(prompt="read-only", expected_idle=True), expected=409)
    task = call("tasks", dict(topic_id=topic, title="Continue", prompt="continue", agent="codex"))
    assert Path(task["worktree"]) == right
    assert (original / "notes").read_text() == "keep" and not (right / "notes").exists()
    assert call("snapshot")["topics"][0]["status"] == "working"
    call("tasks/" + task["id"] + "/run", {})

    wait_done(topic)
    call("tasks/" + task["id"] + "/reply", dict(prompt="continue again", expected_idle=True))
    assert call("snapshot")["topics"][0]["status"] == "working"
    wait_done(topic)
    next_race = fork("individual")
    c, d = finished(next_race)
    assert (checkout(c) / "worker-marker").read_text() == "chosen"
    (right / "other").write_text("changed")
    assert call("races/" + next_race + "/adopt", dict(task_id=d))["changed"]
    assert prompts(d) == ["Review"]
    call("races/" + next_race + "/adopt", dict(task_id="original"))
    assert prompts(d) == ["Review"]
    assert call("snapshot")["topics"][0]["status"] == "done"
    again = fork("individual")
    chosen, _ = finished(again)
    call("races/" + again + "/adopt", dict(task_id=chosen, continue_prompt=" "), expected=400)
    assert call("races/" + again + "?summary=true")["decision"] is None
    call("races/" + again + "/adopt", dict(task_id=chosen))
    wait_done(topic)
    assert len(prompts(chosen)) == 2
    assert call("snapshot")["topics"][0]["status"] == "done"
    nested = call("topics/start", {**body, "prompt": "fixture-race-tool"})
    roots = finished(nested["race"])
    assert all(e["summary"] == "Race selected" for e in call("races/" + nested["race"]))
    assert all((checkout(t) / "worker-marker").read_text() == "initial" for t in roots)

    # Per-session choices work with or without a project commander.
    lead = dict(agent, reasoning_effort="high", permission_mode="ask_for_approval")
    started = call("topics/start", dict(project_id="inspiration", title="Pair", prompt="Review",
                                        orchestrate=True, commander=lead, **worker))["task"]
    assert started["session"]["model"] == lead["model"]
    assert started["session"]["reasoning_effort"] == "high"
    assert started["worker_config"]["model"] == worker["model"]
    wait_done(started["topic_id"])

    # An existing, non-orchestrated Topic can race without changing its original checkout.
    plain = call("topics/start", dict(project_id="inspiration", title="Ordinary", prompt="Draft"))
    plain_id = plain["topic"]["id"]
    wait_done(plain_id)
    original = checkout(plain["task"]["id"])
    call("projects/inspiration/orchestrator", agent, method="PUT")
    append = dict(topic_id=plain_id, title="Team", prompt="fixture-delegation",
                  collaborate=True, **worker)
    key = str(uuid.uuid4())
    team = call("tasks", append, key)
    assert call("tasks", append, key)["id"] == team["id"]
    assert team["orchestrate"] and team["worker_config"]["model"] == worker["model"]
    assert team["session"]["model"] == agent["model"] and checkout(team["id"]) == original
    call("tasks/" + team["id"] + "/run", {})
    wait_done(plain_id)
    assert len(call("orchestrations/" + team["id"])["dispatched_task_ids"]) == 2
    assert not call("tasks/" + plain["task"]["id"])["orchestrate"]
    (original / "draft").write_text("staged")
    subprocess.check_call(["git", "add", "draft"], cwd=original)
    (original / "draft").write_text("uncommitted")
    (original / "new-file").write_text("untracked")
    race = fork("individual", plain_id)
    assert add_session(plain_id) == original
    first, second = finished(race)
    assert len({original, checkout(first), checkout(second)}) == 3
    assert original.parent == checkout(first).parent == checkout(second).parent
    assert (checkout(first) / "draft").read_text() == "uncommitted"
    assert (checkout(second) / "new-file").read_text() == "untracked"
    assert subprocess.check_output(["git", "show", ":draft"], cwd=original) == b"staged"
    (checkout(second) / "draft").write_text("revision")
    (original / "draft").write_text("kept")
    assert call("races/" + race + "/adopt", dict(task_id=second))["changed"]
    call("races/" + race + "/adopt", dict(task_id=second, confirm=True))
    wait_done(plain_id)
    assert len(prompts(second)) == 2
    next_task = call("tasks", dict(topic_id=plain_id, title="Continue", prompt="Continue", agent="codex"))
    assert Path(next_task["worktree"]) == checkout(second)
    assert (original / "draft").read_text() == "kept"
    changes = "topics/" + plain_id + "/changes"
    assert "new-file" in [entry["path"] for entry in call(changes)["entries"]]
    assert "revision" in str(call(changes + "?path=draft"))
    call("projects/inspiration/orchestrator", worker, method="PUT")
    team = call("tasks", {**append, "commander": lead})
    assert team["session"]["model"] == lead["model"]
    assert team["worker_config"]["model"] == worker["model"]
    assert call("projects/inspiration/orchestrator")["model"] == worker["model"]
    print("PASS existing Topics, teams, rework, worker race, conflict, adoption and repeated race")


def test_forks():
    def done(task):
        for _ in range(150):
            state=call("tasks/"+task)
            if state["status"]=="completed":
                return state
            assert state["status"]!="failed", (state["title"],"failed")
            time.sleep(.1)
        raise AssertionError(state["status"])
    parent=call("topics/start",dict(project_id="inspiration",title="Research",prompt="fixture-long-handoff",**agent))["task"]
    source=done(parent["id"])
    origin=checkout(source["id"])
    (origin/"draft").write_text("initial")
    fork=dict(fork_from=source["id"],fork_at=source["completed_event"])
    body=dict(topic_id=source["topic_id"],title="Review",prompt="Review",**agent,**fork)
    path="tasks/"+source["id"]
    call(path+"/reply",dict(prompt="later parent message"))
    latest=done(source["id"])
    turns=call(path+"/session/history?turns=true&limit=1")
    assert turns["entries"][0]["event_id"]==turns["next_after"]==fork["fork_at"]
    assert turns["entries"][0]["text"]=="Research complete"
    tail=call(path+"/session/history?turns=true&after="+str(turns["next_after"]))
    assert [row["event_id"] for row in tail["entries"]]==[latest["completed_event"]]
    assert latest["completed_event"]!=fork["fork_at"]
    first=call(path+"/session/history?limit=1")["entries"][0]
    call("tasks",dict(body,fork_at=first["event_id"]),expected=400)
    child=call("tasks",body)
    assert child["fork_at"]==fork["fork_at"]
    assert child["parent_task_id"]==source["id"]
    copy=checkout(child["id"])
    assert copy!=origin and (copy/"draft").read_text()=="initial"
    assert not call("tasks/"+child["id"]+"/changes")["entries"]
    (copy/"fork-only").write_text("independent")
    changes="topics/"+source["topic_id"]+"/changes"
    assert [entry["path"] for entry in call(changes)["entries"]]==["draft"]
    assert "initial" in str(call(changes+"?path=draft"))
    delayed=call("tasks",dict(body,agent="claude",model="fixture-claude",prompt="verify fork"))
    contestants=[dict(agent=dict(agent=name),prompt="verify fork") for name in ["claude","pi"]]
    race=call("topics/"+source["topic_id"]+"/races",dict(prompt="",race=dict(kind="individual",contestants=contestants,**fork)))["race"]
    a,b=finished(race)
    assert len({origin,copy,checkout(a),checkout(b)})==4
    for task in (a,b):
        assert call("tasks/"+task)["fork_at"]==fork["fork_at"]
        assert (checkout(task)/"draft").read_text()=="initial"
        (checkout(task)/"draft").write_text(task)
        assert len(call("tasks/"+task+"/changes")["entries"])==1
    assert (origin/"draft").read_text()=="initial"
    call("tasks",dict(body,fork_at=done(a)["completed_event"]),expected=400)
    call(path+"/reply",dict(prompt="another parent message"))
    done(source["id"])
    for task in (child,delayed):
        call("tasks/"+task["id"]+"/run",{})
        result=done(task["id"])
        assert result["session"]["native_session_id"]!=source["session"]["native_session_id"]
    assert prompts(child["id"])==["Review"]
    events=call("events?task_id="+child["id"])["events"]
    native=next(e["payload"]["params"] for e in events if e["payload"].get("method")=="fixture/fork")
    assert native==dict(parent=source["session"]["native_session_id"],turn="turn-1")
    assert call("tasks/"+source["id"])["session"]["native_session_id"]==source["session"]["native_session_id"]
    call("races/"+race+"/adopt",dict(task_id="original"))
    cli_parent=call("topics/start",dict(project_id="inspiration",title="Compare",prompt="fixture-fork-race",**agent))["task"]
    done(cli_parent["id"])
    print("PASS isolated forks, native thread, cross-agent recovery, parent cutoff and CLI comparison")


with tempfile.TemporaryDirectory() as temp:
    env = dict(os.environ, CALA_LISTEN="127.0.0.1:0", CALA_TOKEN=token, CALA_DATA_DIR=temp,
               CALA_CODEX_BIN=str(ROOT / "scripts/fixtures/codex.py"))
    peer=ROOT/"scripts/fixtures/other_agent.py"
    pi=Path(temp)/"pi"
    pi.symlink_to(peer)
    env.update(CALA_CLAUDE_BIN=str(peer),CALA_PI_BIN=str(pi))
    with subprocess.Popen([ROOT / "target/debug/cala-core"], env=env, stderr=subprocess.PIPE, text=True) as core:
        try:
            base = "http://" + core.stderr.readline().split("listening on ")[1].split()[0]
            run()
            test_forks()
        finally:
            core.terminate()
