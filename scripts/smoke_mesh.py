"""Local Core + actual paired grants, with a deterministic Agent at the CLI boundary."""

import json
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
from contextlib import ExitStack
from copy import copy
from pathlib import Path
from smoke_peers import Core, ROOT


def key():
    return str(uuid.uuid4())


def invite(core, personal=True):
    return core.request("/v1/pairing/invites" + ("?mesh=true" if personal else ""), {})["qr_payload"]


def device(core, offer):
    grant = core.request("/v1/pairing/claim", {"device_name": "iPhone", "code": offer["code"]})
    client = copy(core)
    client.token = grant["token"]
    client.grant = grant["device_id"]
    return client


def wait(fn):
    for _ in range(160):
        if value := fn():
            return value
        time.sleep(0.075)
    raise AssertionError("Timed out waiting for Core")


def setup(tmp, stack):
    for name in ["codex.py", "delegation.py"]:
        shutil.copy(ROOT / "scripts/fixtures" / name, tmp / name)
    (tmp / "bot.py").write_text("""import json,subprocess,uuid
def run_bot(thread,prompt,*args):
    text=prompt.strip()
    if text.startswith("新增会话 "):
        _, host, topic = text.split()
        def task(*args):
            return json.loads(subprocess.check_output(["cala","--json","--host",host,"--key",str(uuid.uuid4()),"--reason","user request","task",*args],text=True))
        parent = task("create",topic,"Extra session")
        child = task("create",topic,"Temporary","--parent",parent["id"])
        assert task("delete",child["session"]["id"])["deleted"]
        assert task("restore",child["id"])["restored"]
        assert task("delete",child["id"])["deleted"]
        selected = task("config",parent["session"]["id"],"--model","fixture-lead","--effort","high")
        assert selected["selected"]["reasoning_effort"]=="high"
        return "已新建会话。"
    if text in ("让 Mac mini 跑回归测试","列出可调度的电脑"):
        board=json.loads(subprocess.check_output(["cala","--json","api","GET","/v1/workspace/spaces/personal/snapshot"],text=True))
        if text=="列出可调度的电脑":
            return "执行设备："+"、".join(sorted(d["host_id"] for d in board["devices"]))
        host=next(p["hostId"] for p in board["projects"] if p.get("deviceName")=="Mac mini" and p.get("hostId"))
        data=subprocess.check_output(["cala","--json","--host",host,"--key",str(uuid.uuid4()),"--reason","user request","topic","start","inspiration","Mesh regression","--prompt","approve"],text=True)
        assert json.loads(data)["task"]["id"]
        return "已在 Mac mini 上启动回归测试。"
    if text=="环境" and "option_ids" not in prompt:
        subprocess.check_output(["cala","--json","bot","question",json.dumps(dict(questions=[dict(text="哪个环境？",options=["预发布","线上"])]))],text=True)
        return "waiting"
    return "已记录"
with_frontend=run_bot
""")
    a, b = Core(tmp, "book"), Core(tmp, "mini")
    for c, name in [(a, "MacBook"), (b, "Mac mini")]:
        c.env.update(
            HOME=str(tmp),
            CALA_DEVICE_NAME=name,
            CALA_CODEX_BIN=str(tmp / "codex.py"),
            CALA_AGY_BIN=str(tmp / "missing-agy"),
            CALA_CLAUDE_BIN=str(tmp / "missing-claude"),
            CODEX_HOME=str(tmp / "codex"),
            CLAUDE_CONFIG_DIR=str(tmp / "claude"),
            CALA_TEST_BOT_THREAD=str(tmp / name),
            OPENCODE_AUTH_CONTENT="{}",
        )
        if "--pair" in sys.argv:
            c.env["CALA_PAIR_URL"] = "http://127.0.0.1:8799"
        if "--relay" in sys.argv:
            from smoke_relay import Relay

            relay = Relay()
            stack.callback(relay.stop)
            c.env.update(relay.host_env)
        stack.callback(c.stop)
        c.start()
        c.request("/v1/pairing/endpoints", {"local_url": f"http://127.0.0.1:{c.port}"}, method="PUT")
    if "--pair" in sys.argv:
        offer = a.request("/v1/pairing/code?mesh=true", {})
        assert offer["mesh"] and len(offer["code"]) == 8
        preview = b.request("/v1/peers/code/preview", {"code": offer["code"]})
        assert preview["name"] == "MacBook" and preview["local_name"] == "Mac mini" and preview["mesh"]
        assert "qr_payload" not in preview and "code" not in preview
        assert not a.request("/v1/devices")["devices"]
        pair = dict(code=offer["code"], expected_host=preview["host_id"], mesh=True)
        b.request("/v1/peers/code", {**pair, "expected_host": "wrong"}, expected=409)
        b.request("/v1/peers/code", {**pair, "mesh": False}, expected=409)
        connected = b.request("/v1/peers/code", pair)
        assert connected["reverse_connected"]
        assert a.request("/v1/workspace/v2")["mesh_id"] == b.request("/v1/workspace/v2")["mesh_id"]
        print("personal short code plus reverse grant ok", flush=True)
        return a, b
    for origin, target, name in [(a, b, "Mac mini"), (b, a, "MacBook")]:
        origin.request(
            "/v1/peers",
            dict(qr_payload=invite(target), device_name=origin.env["CALA_DEVICE_NAME"], name=name),
        )
    return a, b


def switchable_link(core, stack):
    """Cut exactly one client link without stopping the target Core or its Mesh."""
    import http.client
    import threading
    from contextlib import closing
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    class Link(BaseHTTPRequestHandler):
        def forward(self):
            if self.server.down:
                self.send_error(503)
                return
            payload = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            with closing(http.client.HTTPConnection("127.0.0.1", core.port, timeout=10)) as conn:
                conn.request(self.command, self.path, payload, dict(self.headers))
                response = conn.getresponse()
                data = response.read()
                if self.command == "POST" and self.server.lose_reply:
                    # The Core committed the write but the client sees a gateway failure.
                    self.server.lose_reply = False
                    self.server.down = True
                    self.send_error(502)
                    return
                self.send_response(response.status)
                for name in ["Content-Type", "Cala-Peer-Protocol"]:
                    if value := response.getheader(name):
                        self.send_header(name, value)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

        do_GET = do_POST = do_DELETE = do_PATCH = do_PUT = forward

        def log_message(self, *args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Link)
    server.down = False
    server.lose_reply = False
    server.url = f"http://127.0.0.1:{server.server_port}"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    stack.callback(server.server_close)
    stack.callback(server.shutdown)
    return server


def ios_fixture(a, b, stack):
    """Loopback switches for MobileHostTests. No administrative token leaves the fixture."""
    from http.server import BaseHTTPRequestHandler, HTTPServer

    tmp = Path(a.env["CALA_DATA_DIR"]).parent
    studio = Core(tmp, "studio")
    studio.env.update(HOME=str(tmp), CALA_DEVICE_NAME="Mac Studio", CALA_PAIR_URL=a.env.get("CALA_PAIR_URL", ""))
    stack.callback(studio.stop)

    links = {"/book": (a, switchable_link(a, stack)), "/mini": (b, switchable_link(b, stack))}

    class Switch(BaseHTTPRequestHandler):
        def do_POST(self):
            if self.path == "/invite":
                if a.process.poll() is not None:
                    a.start()
                if "--pair" in sys.argv:
                    result = a.request("/v1/pairing/code?mesh=true", {})["code"]
                else:
                    result = invite(a)
                if "--relay" in sys.argv and "--pair" not in sys.argv:
                    assert result["version"] == 2
                    result["local_url"] = "http://127.0.0.1:1"
            elif self.path.startswith("/link/"):
                _, _, host, action = self.path.split("/")
                core, link = links["/" + host]
                link.down = action == "down"
                link.lose_reply = action == "lose-reply"
                result = {}
                if action == "invite":
                    result = invite(core)
                    result["local_url"] = link.url
            elif self.path == "/studio":
                if not studio.process:
                    studio.start()
                    studio.request("/v1/pairing/endpoints", {"local_url": f"http://127.0.0.1:{studio.port}"}, method="PUT")
                    studio.request("/v1/bot/memory", dict(scope="space", owner="personal",
                        key="Studio", kind="fact", value="Standalone computer"), method="PUT")
                result = studio.request("/v1/pairing/code", {})["code"] if "--pair" in sys.argv else invite(studio, False)
            elif self.path == "/mini":
                result = invite(b)
            elif self.path in ["/studio-devices", "/mini-devices"]:
                target = studio if self.path == "/studio-devices" else b
                result = str(len(target.request("/v1/devices")["devices"]))
            elif self.path == "/revoke-entry":
                for device in a.request("/v1/devices")["devices"]:
                    if device["name"] == "Multiple pairings":
                        a.request("/v1/devices/" + device["id"], method="DELETE")
                result = {}
            elif self.path == "/disconnect":
                a.stop()
                result = {}
            elif self.path == "/restore":
                a.start()
                wait(lambda: any(t["available"] for t in b.request("/v1/workspace/v2")["targets"]))
                result = {}
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.end_headers()
            self.wfile.write((result if isinstance(result, str) else json.dumps(result)).encode())

    with HTTPServer(("127.0.0.1", 5176), Switch) as switch:
        print("Cala Mesh iOS fixture ready", flush=True)
        switch.timeout = 1
        while not (Path(a.env["CALA_DATA_DIR"]).parent / "stop").exists():
            switch.handle_request()


def main():
    with tempfile.TemporaryDirectory(prefix="cala-mesh-") as home, ExitStack() as stack:
        a, b = setup(Path(home), stack)
        if "--ios" in sys.argv:
            print("fixture", home, flush=True)
            return ios_fixture(a, b, stack)
        p = device(a, invite(a))
        guest = device(a, invite(a, False))
        if "--pair" in sys.argv:
            api = "/v1/pairing/code"
            assert p.request(api)["can_mesh"] and not guest.request(api)["can_mesh"]
            guest.request(api + "?mesh=true", {}, expected=403)
            new = p.request(api + "?mesh=true", {})
            assert new["mesh"] and a.request(api)["code"] == new["code"]
            guest.request(api, expected=403)
            guest.request(api, {}, expected=403)
            guest.request(api, method="DELETE", expected=403)
            assert p.request(api)["code"] == new["code"]
            grant = a.request(api + "/claim", {"code": new["code"]})
            joined = copy(a)
            joined.token = grant["token"]
            assert joined.request("/v1/workspace/v2")["mesh_id"] == p.request("/v1/workspace/v2")["mesh_id"]
            assert p.request(api)["state"] == "paired"
            a.request("/v1/devices/" + grant["device_id"], method="DELETE")
            print("phone invitation and guest isolation ok", flush=True)
        directory = p.request("/v1/workspace/v2")
        assert [target["name"] for target in directory["targets"]] == ["Mac mini"]
        host = directory["targets"][0]["host_id"]
        remote = "/v1/workspace/v2/hosts/" + host
        guest.request(remote + "/snapshot", expected=403)
        guest.request(remote + "/spaces/personal/archive", expected=403)
        guest.request(remote + "/topics/test/archive", {}, key(), expected=403)
        guest.request(remote + "/topics/test/archive", {}, key(), method="DELETE", expected=403)
        guest.request(remote + "/spaces/personal/token-activity?boundaries_ms=0,4102444800000", expected=403)
        guest.request(remote + "/providers/usage", expected=403)
        assert p.request(remote + "/providers/usage?settings=false")["host_id"] == host
        p.request(remote + "/providers/usage", {}, key=key(), expected=403)
        p.request("/v1/hosts/" + host + "/snapshot", expected=403)
        p.request(remote + "/devices", expected=403)
        p.request(remote + "/pairing/code", expected=403)
        p.request(remote + "/workspace/v2", expected=403)
        p.request(remote + "/agents")
        assert len(guest.request("/v1/workspace/spaces/personal/snapshot")["projects"]) == 1
        local = p.request("/v1/workspace/spaces/personal/snapshot?cards=true&local=true")
        assert len(local["projects"]) == 1 and local["projects"][0]["id"] == "inspiration"
        guest.request("/v1/workspace/activity?tab=chat", expected=403)
        p.request(remote + "/mesh/memory", expected=403)
        membership = "/v1/devices/" + guest.grant + "/mesh"
        a.request(membership, dict(mesh=True), method="PUT")
        guest.request(remote + "/agents")
        a.request(membership, dict(mesh=False), method="PUT")
        guest.request(remote + "/agents", expected=403)
        a.request(membership, dict(mesh=True), method="PUT")
        guest.request(remote + "/agents")
        a.request(membership, dict(mesh=False), method="PUT")
        prompt = dict(
            project_id="inspiration",
            title="登录回归 · 验证离线恢复后重新打开会话时的审批状态",
            prompt="approve",
        )
        k = key()
        first = p.request(remote + "/topics/start", prompt, k)
        assert first == p.request(remote + "/topics/start", prompt, k)
        task = first["task"]["id"]
        topic_path = "/topics/" + first["topic"]["id"]
        for tail in ["/sources?offset=0", "/card-extensions"]:
            assert p.request(remote + topic_path + tail) == b.request("/v1" + topic_path + tail)
        assert p.request(remote + "/tasks/" + task + "/session/side/history") == {"turns": []}
        wait(lambda: p.request(remote + "/tasks/" + task + "/requests")["requests"])
        info = "/tasks/" + task + "/session/processes"
        roots = p.request(remote + info)["processes"]
        assert roots[0]["kind"] == "agent" and roots[0]["pid"] == b.request("/v1" + info)["processes"][0]["pid"]
        assert roots[0]["stop"] is None
        p.request(remote + info + "/stop", dict(pid=roots[0]["pid"], target="invalid", tree=False), key(), expected=409)
        assert not a.request("/v1/snapshot")["tasks"]
        assert len(b.request("/v1/snapshot")["tasks"]) == 1
        stats = "/v1/workspace/spaces/personal"
        window = "/monitor?from_ms=0&to_ms=4102444800000"
        activity = "/token-activity?boundaries_ms=0,4102444800000"
        for route, identity in [(window, "host_id"), (activity, "id")]:
            assert {d[identity] for d in p.request(stats + route)["devices"]} == {directory["host_id"], host}
        print("direct task + receipt + permissions ok", flush=True)
        intro = p.request(remote + "/mesh/introduce", {}, key())["qr_payload"]
        direct = device(b, intro)
        assert direct.request("/v1/operations/" + k)["state"] == "finished"

        def chat():
            return p.request(remote + "/workspace/activity?tab=chat")

        def send(text):
            return dict(id=key(), text=text, space="personal", agent="codex", provider_id="native-codex")

        flow = p.request(remote + "/bot/send", send("环境"), key())["flow"]
        ask = wait(lambda: next((i for i in chat()["items"] if i["pending"]), None))
        after = chat()["watermark"]
        act = dict(id=ask["id"],reply=dict(kind="question",answers=[dict(question_id="q1",option_ids=["预发布"])]))
        p.request(remote + "/bot/actions", act, key())
        assert any(
            i["id"] == ask["id"]
            for i in direct.request("/v1/workspace/activity?tab=chat&changes=" + str(after))["changes"]
        )
        wait(lambda: any(i["kind"] == "show" and i["flow"] == flow for i in chat()["items"]))
        print("follow-up and durable changes ok", flush=True)
        streamed = p.request(remote + "/bot/send", send("fixture-stream"), key())["flow"]
        version, cursor, text = chat()["version"], 0, ""
        for _ in range(10):
            signal = p.request(remote + f"/bot/updates?after={version}&stream={cursor}")
            version, cursor = signal["version"], signal["stream"]
            if "append" in signal:
                assert signal["append"]["flow"] == streamed
                text += signal["append"]["text"]
            else:
                text = signal.get("replies", {}).get(streamed, "")
            assert "<" not in text, signal
            if text == "正在整理结果。":
                break
        else:
            raise AssertionError("missing remote draft")
        assert any(j["id"] == streamed for j in chat()["active"])
        assert direct.request("/v1/bot/updates?after=0&stream=0")["replies"][streamed] == text
        wait(lambda: any(i["kind"] == "show" and i["flow"] == streamed for i in chat()["items"]))
        assert streamed not in p.request(remote + f"/bot/updates?after=0&stream={cursor}")["replies"]
        print("remote event wakeup, live draft and final handoff ok", flush=True)
        user = p.request("/v1/bot/send", send("让 Mac mini 跑回归测试"))

        def operation():
            error = Path(home) / "MacBook.error"
            if error.exists():
                raise AssertionError(error.read_text())
            return next(
                (
                    j
                    for j in a.request("/v1/workspace/activity?tab=chat")["jobs"]
                    if j["id"] == user["flow"] and j["tasks"]
                ),
                None,
            )

        job = wait(operation)
        assert job["tasks"][0]["host"] == host and len(b.request("/v1/snapshot")["tasks"]) == 2
        print("real Bot CLI to mini ok", flush=True)
        kind = b.request("/v1/device/info")["kind"]
        for client in (a, p):
            board = client.request("/v1/workspace/spaces/personal/snapshot")
            assert all(
                topic["device"]["kind"] == kind
                for topic in board["topics"]
                if topic["hostId"] == host
            )
        if "--ui" in sys.argv:
            subprocess.run(
                ["node", "scripts/smoke_mesh_ui.cjs"],
                check=True,
                env=dict(
                    a.env,
                    CALA_URL=f"http://127.0.0.1:{a.port}",
                    CALA_MESH_TARGET=host,
                    CALA_MESH_INVITE=json.dumps(invite(a)),
                    CALA_MESH_HOME=home,
                ),
            )
        user = p.request("/v1/bot/send", send("新增会话 " + host + " " + first["topic"]["id"]))
        extra = wait(operation)["tasks"][0]
        assert extra["host"] == host and extra["topic"] == first["topic"]["id"]
        assert b.request("/v1/tasks/" + extra["id"])["title"] == "Extra session"
        def configured():
            operation()
            return b.request("/v1/tasks/"+extra["id"]+"/session/config")["selected"]["reasoning_effort"]=="high"
        wait(configured)
        assert not any(t["title"]=="Temporary" for t in b.request("/v1/snapshot")["tasks"])
        print("existing remote Topic + linked session + Bot configuration and child deletion ok", flush=True)

        # Linux joins Book only. Mini discovers it via Book and keeps all IDs native on the wire.
        def join(i):
            node = Core(Path(home), "linux" + str(i))
            stack.callback(node.stop)
            node.env.update(
                HOME=home, CALA_DEVICE_NAME="Linux " + str(i), CALA_CODEX_BIN=a.env["CALA_CODEX_BIN"]
            )
            node.start()
            node.request(
                "/v1/pairing/endpoints", {"local_url": f"http://127.0.0.1:{node.port}"}, method="PUT"
            )
            for origin, target in [(node, a), (a, node)]:
                origin.request(
                    "/v1/peers",
                    dict(
                        qr_payload=invite(target),
                        device_name=origin.env["CALA_DEVICE_NAME"],
                        name=target.env["CALA_DEVICE_NAME"],
                    ),
                )
            return node

        nodes = [join(i) for i in range(18 if "--scale" in sys.argv else 1)]
        links = b.request("/v1/workspace/v2")["targets"]
        assert len(links) == len(nodes) + 1, links
        linux = next(t for t in links if t["name"] == "Linux 0")
        assert linux["via"] == directory["host_id"]
        dest = "/v1/workspace/v2/hosts/" + linux["host_id"]
        samples = []
        for _ in range(12 if "--scale" in sys.argv else 1):
            started = time.monotonic()
            snapshot = b.request("/v1/workspace/spaces/personal/snapshot")
            samples.append(round((time.monotonic() - started) * 1000, 1))
            assert len({i["id"] for i in snapshot["projects"]}) == len(nodes) + 2, snapshot["devices"]
        print(len(nodes) + 2, "cores, board ms", samples, flush=True)
        third = b.request(dest + "/topics/start", dict(prompt, title="Linux only"), key())
        assert len(nodes[0].request("/v1/snapshot")["tasks"]) == 1
        assert not a.request("/v1/snapshot")["tasks"]
        executor = linux["host_id"]
        remote_topic = third["topic"]["id"]
        for route, identity in [(window, "host_id"), (activity, "id")]:
            devices = b.request(stats + route + "&host_id=" + executor + "&project_id=inspiration")["devices"]
            assert len(devices) == 1 and devices[0][identity] == executor, devices
            assert not devices[0].get("error"), devices
        b.request(dest + "/topics/" + remote_topic + "/archive", {}, key())
        board = b.request(stats + "/snapshot")
        assert all(row.get("hostId") != executor for row in board["topics"])
        assert [r["id"] for r in b.request(dest + "/spaces/personal/archive")["items"]] == [remote_topic]
        b.request(dest + "/topics/" + remote_topic + "/archive", {}, key(), method="DELETE")
        assert any(row.get("hostId") == executor for row in b.request(stats + "/snapshot")["topics"])
        print("relayed monitor, activity, archive and restore ok", flush=True)
        b.request(dest + "/devices", expected=403)
        b.request(dest + "/workspace/v2", expected=403)
        # Add a direct grant while Book still advertises this same executor.
        # Both Mini and its paired iPhone must see just one copy of its work.
        link = switchable_link(nodes[0], stack)
        offer = invite(nodes[0])
        offer["local_url"] = link.url
        b.request("/v1/peers", dict(qr_payload=offer, device_name="Mac mini", name="Linux 0"))
        for client in (b, device(b, invite(b))):
            targets = client.request("/v1/workspace/v2")["targets"]
            matches = [row for row in targets if row["host_id"] == executor]
            assert len(matches) == 1 and not matches[0].get("via"), matches
            board = client.request(stats + "/snapshot")
            assert sum(row.get("hostId") == executor for row in board["projects"]) == 1
            assert sum(row.get("hostId") == executor for row in board["topics"]) == 1
        print("overlapping direct and Mesh paths count once on desktop and phone", flush=True)
        link.down = True
        # A read before the next directory poll must use the retained alternative.
        assert b.request("/v1/hosts/" + executor + "/snapshot")["device"]["host_id"] == executor
        def target():
            rows = b.request("/v1/workspace/v2")["targets"]
            return next(t for t in rows if t["host_id"] == executor)

        wait(lambda: target().get("via") == directory["host_id"])
        board = b.request(stats + "/snapshot")
        assert sum(row.get("hostId") == executor for row in board["topics"]) == 1
        write = dict(prompt, title="Routed once")
        operation = key()
        created = b.request("/v1/hosts/" + executor + "/topics/start", write, operation)
        link.down = False
        wait(lambda: not target().get("via") and target()["available"])
        assert b.request(dest + "/topics/start", write, operation) == created
        assert len(nodes[0].request("/v1/snapshot")["tasks"]) == 2
        print("direct failure, Mesh forwarding, recovery and exactly one write ok", flush=True)
        for node in nodes:
            node.stop()
        print("partial mesh single relay ok", flush=True)

        def memory(core):
            return core.request("/v1/bot/memory")["items"]

        def remember(core, value, revision=0):
            return core.request(
                "/v1/bot/memory",
                dict(scope="global", key="回复语言", kind="preference", value=value, expected=revision),
                method="PUT",
            )["revision"]

        def synced(predicate):
            for _ in range(65):
                if result := predicate():
                    return result
                time.sleep(0.2)
            raise AssertionError("Memory did not converge")

        rev = remember(a, "中文")
        remote_memory = synced(lambda: memory(b))[0]
        assert remote_memory["value"] == "中文"
        a.stop()
        remember(b, "英文", remote_memory["revision"])
        assert direct.request("/v1/tasks/" + task)
        a.start()
        remember(a, "双语", rev)
        conflict = synced(lambda: next((m for m in memory(a) if m.get("choices")), None))
        assert sorted(x[1] for x in conflict["choices"]) == sorted(["双语", "英文"])
        resolved = remember(a, "双语", conflict["revision"])
        synced(lambda: memory(b)[0]["value"] == "双语" and not memory(b)[0].get("choices"))
        a.request("/v1/bot/memory/" + str(resolved), method="DELETE")
        synced(lambda: not memory(b))
        print("replication, offline conflict, resolution and deletion ok", flush=True)
        a.request("/v1/devices/" + p.grant, method="DELETE")
        p.request("/v1/workspace/v2", expected=401)
        direct.request("/v1/snapshot", expected=401)
        print("failover and revocation ok")


if __name__ == "__main__":
    main()
