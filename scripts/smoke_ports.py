"""Two real Cores; use a loopback stand-in for the second route to test LAN loss."""
import base64
import hashlib
import http.client
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sqlite3
import socket
import time
import tempfile
import threading
from urllib.parse import urlsplit


from smoke_peers import Core


class Site(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def do_GET(self):
        if self.path == '/hmr':
            assert self.headers['Upgrade'].lower() == 'websocket'
            assert self.headers['Origin'] == f'http://localhost:{self.server.server_port}'
            accept = hashlib.sha1((self.headers['Sec-WebSocket-Key'] +
                                  '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()
            self.send_response(101)
            self.send_header('Connection', 'Upgrade')
            self.send_header('Upgrade', 'websocket')
            self.send_header('Sec-WebSocket-Accept', base64.b64encode(accept).decode())
            self.end_headers()
            assert self.rfile.read(8) == b'\x81\x82ABCD)+'
            self.wfile.write(b'\x81\x02ok')
            self.close_connection = True
            return
        self.respond(b'<script src="/app.js"></script>' if self.path == '/' else b'asset')

    def do_POST(self):
        assert self.headers.get('Cookie') == 'app=ok'
        self.respond(self.rfile.read(int(self.headers['Content-Length'])))

    def respond(self, data):
        self.send_response(200)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def exercise(tmp, site, relay=None):
    mini, phone = Core(tmp, 'mini'), Core(tmp, 'phone')
    for core in (mini, phone):
        for key in ('CALA_RELAY_URL', 'CALA_RELAY_HOST_KEY', 'CALA_REMOTE_URL'):
            core.env.pop(key, None)
        core.env['CALA_PAIR_URL'] = ''
    if relay:
        (tmp/'mini').mkdir()
        (tmp/'mini'/'remote.env').write_text(''.join(f'{k}={v}\n' for k,v in relay.host_env.items()))
    mini.start()
    try:
        phone.start()
        try:
            mini.request('/v1/pairing/endpoints', {'local_url': f'http://127.0.0.1:{mini.port}'}, method='PUT')
            invitation = mini.request('/v1/pairing/code', {})
            assert invitation['code'] is None
            payload = json.loads(base64.b64decode(invitation['link'].split('#')[1]))['qr_payload']
            assert payload['remote_url'] is None
            if not relay:
                assert payload['version'] == 1 and 'relay' not in payload
            if relay:
                assert payload['version'] == 2
                assert set(payload['relay']) == {'origin', 'route', 'certificate'}
                assert payload['relay']['origin'].rstrip('/') == relay.host_env['CALA_RELAY_URL']
                assert relay.host_env['CALA_RELAY_HOST_KEY'] not in str(payload)
                import copy
                import ssl
                wrong = copy.deepcopy(payload)
                ca = ssl.create_default_context().get_ca_certs(binary_form=True)[0]
                wrong['relay']['certificate'] = base64.b64encode(ca).decode()
                phone.request('/v1/peers', {'qr_payload': wrong, 'name': 'Wrong', 'device_name': 'Phone'}, expected=400)
                assert mini.request('/v1/devices')['devices'] == []
            peer = phone.request('/v1/peers/code', {'code': invitation['link'], 'expected_host': payload['host_id']})
            if relay:
                assert peer["relay_ready"] is True
            # The pairing API requires public tunnel URLs to be HTTPS. Seed its saved
            # test profile with a second local endpoint to exercise route supervision
            # without provisioning a public TLS domain.
            phone.stop()
            with socket.socket() as lan:
                lan.bind(('127.0.0.1',0))
                lan.listen()
                lan.settimeout(.1)
                lan_url=f'http://127.0.0.1:{lan.getsockname()[1]}'
                stopping=threading.Event()
                def proxy_lan(client):
                    import select
                    with client,socket.create_connection(('127.0.0.1',mini.port),timeout=5) as dest:
                        while not stopping.is_set():
                            for src in select.select([client,dest],[],[],.1)[0]:
                                chunk=src.recv(65536)
                                if not chunk:return
                                (dest if src is client else client).sendall(chunk)
                def listen():
                    while not stopping.is_set():
                        try: client,_=lan.accept()
                        except TimeoutError:continue
                        threading.Thread(target=proxy_lan,args=(client,),daemon=True).start()
                server=threading.Thread(target=listen,daemon=True)
                server.start()
                with sqlite3.connect(tmp/'phone'/'peers'/'directory.sqlite') as db:
                    db.execute("UPDATE peers SET profile=json_set(profile,'$.local_url',?,'$.remote_url',?)",
                               (lan_url,None if relay else f'http://127.0.0.1:{mini.port}'))
                phone.start()
                def wait_route(expected):
                    for _ in range(100):
                        if phone.request('/v1/peers')['peers'][0].get('path')==expected:return
                        time.sleep(.05)
                    raise AssertionError('expected '+expected)
                wait_route('lan')
                topic = mini.request('/v1/topics', {'title': 'Demo', 'project_id': 'inspiration'})
                task = mini.request('/v1/tasks', {'topic_id': topic['id'], 'title': 'Site', 'prompt': 'Build it'})
                path = f"/v1/hosts/{peer['host_id']}/tasks/{task['id']}/port-preview"
                opened = phone.request(path, {'port': site.server_port})
                ticket=opened['url']
                url = urlsplit(ticket)
                assert url.scheme=='http' and url.hostname=='127.0.0.1'
                host=url.netloc

                def request(path, cookie='', data=None):
                    conn = http.client.HTTPConnection('127.0.0.1', url.port, timeout=5)
                    try:
                        conn.request('GET' if data is None else 'POST', path, body=data,
                                     headers={'Host': host, 'Cookie': cookie})
                        r = conn.getresponse()
                        return r.status, dict(r.getheaders()), r.read()
                    finally:
                        conn.close()

                assert request('/')[0] == 401
                status, headers, _ = request(url.path)
                assert status == 303 and headers['location'] == '/'
                cookie = headers['set-cookie'].split(';')[0]
                assert request(url.path)[0] == 401
                assert request('/', cookie)[2].startswith(b'<script')
                assert request('/app.js?x=1', cookie)[2] == b'asset'
                stopping.set()
                server.join(timeout=2)
                lan.close()
                # A first connection can encounter the disappearing LAN before reselection.
                for _ in range(3):
                    if request('/app.js',cookie)[0]==200:break
                wait_route('relay' if relay else 'tunnel')
                if relay:
                    import uuid
                    root = f"/v1/hosts/{peer['host_id']}"
                    key = str(uuid.uuid4())
                    payload = {'title': 'Relay receipt', 'project_id': 'inspiration'}
                    written = phone.request(root+'/topics', payload, key)
                    assert phone.request(root+'/operations/'+key)['result'] == written
                    relay.restart()
                    deadline = time.monotonic()+20
                    while time.monotonic()<deadline:
                        try:
                            if request('/app.js',cookie)[0] == 200:
                                break
                        except OSError:
                            pass
                        time.sleep(.2)
                    else:
                        raise AssertionError('Relay failed to reconnect')
                    assert phone.request(root+'/topics', payload, key) == written
                    relay.check_session(phone, root, mini, tmp)
                assert request('/app.js',cookie)[2]==b'asset'
                assert request('/form', cookie+'; app=ok', b'name=phone')[2] == b'name=phone'
                with socket.create_connection(('127.0.0.1', url.port), timeout=5) as ws:
                    ws.sendall((f'GET /hmr HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\n'
                                'Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n'
                                'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n').encode())
                    with ws.makefile('rb') as reader:
                        assert reader.readline().startswith(b'HTTP/1.1 101')
                        while reader.readline().strip():
                            pass
                        ws.sendall(b'\x81\x82ABCD)+')
                        assert reader.read(4) == b'\x81\x02ok'
            device, = mini.request('/v1/devices')['devices']
            conn = http.client.HTTPConnection('127.0.0.1', mini.port, timeout=5)
            conn.request('DELETE', '/v1/devices/'+device['id'], headers={'Authorization':'Bearer '+mini.token})
            assert conn.getresponse().status == 200
            conn.close()
            assert request('/',cookie)[0] == 502
            ctrl=http.client.HTTPConnection('127.0.0.1',phone.port,timeout=3)
            ctrl.request('DELETE','/v1/port-previews/'+opened['id'],headers={'Authorization':'Bearer '+phone.token})
            assert ctrl.getresponse().status==200
            ctrl.close()
            for _ in range(30):
                try: request('/',cookie)
                except OSError:break
                time.sleep(.03)
            else:raise AssertionError('preview did not close')
        finally:
            phone.stop()
    finally:
        mini.stop()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(('127.0.0.1',0),Site) as site:
        threading.Thread(target=site.serve_forever,daemon=True).start()
        try:
            exercise(Path(tmp),site)
        finally:
            site.shutdown()
    print('PASS: paired app preview, LAN to tunnel failover, loopback ticket, assets, forms, WebSocket frames, device revocation')
