"""Exercise grant-scoped unpair with two actual Cores, including offline replay."""
import hashlib
import json
import os
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/debug/cala-core"
TOKEN = "cala-unpair-smoke-management-token"
HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def eventually(check):
    deadline = time.monotonic() + 40
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.15)
    raise AssertionError(f"Timed out waiting for {check}")


class Core:
    def __init__(self, data):
        self.data = data
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            self.addr = f"127.0.0.1:{sock.getsockname()[1]}"
        self.url = "http://" + self.addr
        self.process = None

    def start(self):
        self.process = subprocess.Popen(
            [BINARY], cwd=ROOT, env={**os.environ, "CALA_DATA_DIR": str(self.data),
                                      "CALA_TOKEN": TOKEN, "CALA_LISTEN": self.addr},
            stdout=subprocess.DEVNULL,
        )
        def ready():
            assert self.process.poll() is None
            try:
                return self.api("/health")["status"] == "ok"
            except urllib.error.URLError:
                return False
        eventually(ready)

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.terminate()
            self.process.wait(timeout=10)

    def api(self, path, body=None, method=None, headers=None):
        request = urllib.request.Request(
            self.url + path, data=json.dumps(body).encode() if body is not None else None,
            method=method, headers={"Content-Type": "application/json",
                                    **({"Authorization": f"Bearer {TOKEN}"} if headers is None else headers)},
        )
        with HTTP.open(request, timeout=15) as response:
            return json.load(response)

    def pair(self, target):
        invite = target.api("/v1/pairing/invites", {"local_url": target.url})
        return self.api("/v1/peers", {"qr_payload": invite["qr_payload"],
                                      "name": target.data.name, "device_name": self.data.name})

    def grants(self):
        return {d["id"] for d in self.api("/v1/devices")["devices"]}

    def directory(self, query):
        with sqlite3.connect(self.data / "peers/directory.sqlite") as db:
            return db.execute(query).fetchall()


def run(a, b):
    a.start()
    b.start()
    offer = a.api("/v1/pairing/invites", {"local_url": a.url})["qr_payload"]
    target = b.api("/v1/pairing/invites", {"local_url": b.url})["qr_payload"]
    try:
        b.api("/v1/pairing/claim", {"code": target["code"], "device_name": "A",
                                    "host_id": target["host_id"], "reverse": offer})
        raise AssertionError("Accepted mismatched return invitation")
    except urllib.error.HTTPError as error:
        assert error.code == 400
    assert not b.grants()
    first = a.pair(b)
    reverse = b.pair(a)
    old_token = json.loads(a.directory("SELECT profile FROM peers")[0][0])["token"]
    release_path = "/v1/pairing/grants/" + first["device_id"]
    old_proof = hashlib.sha256(old_token.encode()).hexdigest()
    try:
        b.api(release_path, method="DELETE", headers={"Cala-Release-Proof": "0" * 64})
        raise AssertionError("Accepted another grant's proof")
    except urllib.error.HTTPError as error:
        assert error.code == 401
    assert b.grants() == {first["device_id"]}

    b.stop()
    a.api("/v1/peers/" + first["host_id"], method="DELETE")
    assert not a.api("/v1/peers")["peers"]
    queued = a.directory("SELECT payload FROM pending_releases")
    assert len(queued) == 1 and old_token not in queued[0][0]
    a.stop()
    a.start()
    assert not a.api("/v1/peers")["peers"]
    b.start()
    eventually(lambda: not b.grants())
    eventually(lambda: not a.directory("SELECT grant_id FROM pending_releases"))
    assert b.api("/v1/peers")["peers"][0]["device_id"] == reverse["device_id"]
    assert reverse["device_id"] in a.grants()

    new = a.pair(b)
    b.api(release_path, method="DELETE", headers={"Cala-Release-Proof": old_proof})
    a.api("/v1/peers/" + first["host_id"] + "?grant_id=" + first["device_id"], method="DELETE")
    assert a.api("/v1/peers")["peers"][0]["device_id"] == new["device_id"]
    assert b.grants() == {new["device_id"]}
    replaced = a.pair(b)
    eventually(lambda: b.grants() == {replaced["device_id"]})
    a.api("/v1/peers/" + replaced["host_id"], method="DELETE")
    eventually(lambda: not b.grants())
    assert reverse["device_id"] in a.grants()

    # On owner-initiated revoke the controller may be offline for the whole
    # operation. The receipt survives an owner restart and names this grant only.
    outgoing = a.pair(b)
    credential = json.loads(b.directory("SELECT profile FROM peers")[0][0])["token"]
    reverse_path = "/v1/pairing/grants/" + reverse["device_id"]
    headers = {"Authorization": "Bearer " + credential}
    assert a.api(reverse_path, headers=headers)["state"] == "active"
    b.stop()
    a.api("/v1/devices/" + reverse["device_id"], method="DELETE")
    a.stop()
    a.start()
    try:
        a.api(reverse_path, headers=headers)
        raise AssertionError("Expected confirmation of the exact revoked grant")
    except urllib.error.HTTPError as error:
        assert error.code == 410
        assert json.load(error) == {"state": "revoked", "device_id": reverse["device_id"],
                                    "host_id": reverse["host_id"]}
    try:
        a.api(reverse_path, headers={"Authorization": "Bearer incorrect-token"})
        raise AssertionError("Another credential could read the revocation receipt")
    except urllib.error.HTTPError as error:
        assert error.code == 401
    b.start()
    eventually(lambda: not b.api("/v1/peers")["peers"])
    eventually(lambda: not b.directory("SELECT grant_id FROM pending_releases"))
    try:
        a.api(reverse_path, headers=headers)
        raise AssertionError("Acknowledged receipt remains available")
    except urllib.error.HTTPError as error:
        assert error.code == 401, "Owner must discard the receipt after acknowledgement"
    assert b.grants() == {outgoing["device_id"]}
    eventually(lambda: any(p["device_id"] == outgoing["device_id"] and p["state"] == "online"
                           for p in a.api("/v1/peers")["peers"]))
    # An idle, online controller converges without issuing a forwarded request.
    b.api("/v1/devices/" + outgoing["device_id"], method="DELETE")
    eventually(lambda: not a.api("/v1/peers")["peers"])
    a.stop()
    a.start()
    assert not a.api("/v1/peers")["peers"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="cala-unpair-") as directory:
        a, b = (Core(Path(directory) / name) for name in ("A", "B"))
        try:
            run(a, b)
            print("PASS offline release, restart, replay after new pairing, replacement, reverse grant, offline and idle revoke")
        finally:
            a.stop()
            b.stop()
