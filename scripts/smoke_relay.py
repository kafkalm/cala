"""Boot two Cores and a real broker. Cut LAN, then restart the broker mid-preview."""
import os
import socket
import subprocess
import tempfile
import threading
import uuid
import time
from pathlib import Path
from http.client import HTTPConnection
from http.server import ThreadingHTTPServer
from smoke_peers import ROOT
from smoke_ports import Site, exercise


class Relay:
    def __init__(self):
        with socket.socket() as s:
            s.bind(('127.0.0.1', 0))
            addr = f'127.0.0.1:{s.getsockname()[1]}'
        key = uuid.uuid4().hex
        self.addr = addr
        self.host_env = dict(CALA_RELAY_URL='http://'+addr, CALA_RELAY_HOST_KEY=key)
        self.env = dict(os.environ, CALA_RELAY_LISTEN=addr, CALA_RELAY_HOST_KEYS=key)
        self.start()

    def start(self):
        self.process = subprocess.Popen([ROOT/'target/debug/cala-relay'], env=self.env)
        for _ in range(100):
            if self.process.poll() is not None:
                raise AssertionError('Relay exited at startup')
            try:
                with socket.create_connection(('127.0.0.1', int(self.addr.split(':')[1])), timeout=1):
                    return
            except ConnectionRefusedError:
                time.sleep(.03)
        raise AssertionError('Relay startup timed out')

    def stop(self):
        self.process.terminate()
        self.process.wait(timeout=5)

    def check_admission(self):
        headers = {'Connection': 'Upgrade', 'Upgrade': 'websocket',
                   'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'dGhlIHNhbXBsZSBub25jZQ=='}
        def status(path, key=None):
            conn = HTTPConnection(self.addr, timeout=3)
            try:
                auth = {'Authorization': 'Bearer '+key} if key else {}
                conn.request('GET', path, headers={**headers, **auth})
                return conn.getresponse().status
            finally:
                conn.close()
        unknown = uuid.uuid4().hex
        attach = '/attach/'+str(uuid.uuid4())
        assert status('/control') == status('/control', unknown) == 401
        assert status(attach, unknown) == 401
        assert status(attach, self.host_env['CALA_RELAY_HOST_KEY']) == 404
        assert status('/dial/'+'0'*64) == 503

    def check_session(self, client, host, executor, tmp):
        project = executor.request('/v1/projects', {'name':'Cala Test','workdir':str(tmp)}, str(uuid.uuid4()))
        started = client.request(host+'/topics/start', {'project_id':project['id'],'title':'Relay approval','prompt':'approve'}, str(uuid.uuid4()))
        task = host+'/tasks/'+started['task']['id']
        def wait(fetch):
            deadline = time.monotonic()+10
            while time.monotonic()<deadline:
                result = fetch()
                if result:
                    return result
                time.sleep(.05)
            raise AssertionError('Session did not advance')
        approval, = wait(lambda: client.request(task+'/requests')['requests'])
        key = str(uuid.uuid4())
        decision = {'response':{'kind':'approval','action_id':'accept'}}
        result = client.request(task+'/requests/'+approval['id']+'/respond', decision, key)
        assert client.request(host+'/operations/'+key)['result'] == result
        wait(lambda: client.request(task)['status'] == 'completed')
        client.request(task+'/reply', {'prompt':'Hello over Relay'}, str(uuid.uuid4()))
        wait(lambda: client.request(task)['status'] == 'completed')
        assert client.request(host+'/events?after=0')['next_cursor'] > 0

    def restart(self):
        self.stop()
        self.start()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Site) as site:
        relay = Relay()
        threading.Thread(target=site.serve_forever, daemon=True).start()
        try:
            relay.check_admission()
            exercise(Path(tmp), site, relay)
        finally:
            relay.stop()
            site.shutdown()
    print('PASS: paired LAN → encrypted Relay, write receipt, restart, preview assets, forms, HMR and revocation')
