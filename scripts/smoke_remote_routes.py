"""Exercise the route editor API with two real Cores and a temporary broker."""
import base64
import json
import tempfile
import time
import uuid
from contextlib import ExitStack
from pathlib import Path

from smoke_peers import Core
from smoke_relay import Relay


def exercise(tmp, stack):
    broker = Relay()
    stack.callback(broker.stop)
    host, client = Core(tmp, 'host'), Core(tmp, 'client')
    home = tmp/'host'
    home.mkdir()
    config = home/'remote.env'
    config.write_text('# private settings\nCALA_PAIR_URL=\n')
    for core in (host, client):
        for key in ('CALA_PAIR_URL', 'CALA_RELAY_URL', 'CALA_RELAY_HOST_KEY', 'CALA_REMOTE_URL'):
            core.env.pop(key, None)
        stack.callback(core.stop)
        core.start()
        core.request('/v1/pairing/endpoints', {'local_url':f'http://127.0.0.1:{core.port}'}, method='PUT')

    routes, code = '/v1/pairing/routes', '/v1/pairing/code'
    relay, https = routes+'/relay', routes+'/https'
    url, key = broker.host_env['CALA_RELAY_URL'], broker.host_env['CALA_RELAY_HOST_KEY']
    def connected():
        for _ in range(150):
            if host.request(routes)['relay']['connected']:
                return
            time.sleep(.05)
        raise AssertionError('Relay never connected')
    assert host.request(routes) == {'https': None, 'relay': None}
    old = host.request(code, {})['link']
    host.request(https, {'url':url}, expected=400, method='PUT')
    host.request(https, {'url':'https://127.0.0.1:1'}, expected=502, method='PUT')
    host.request(relay, {'url':url, 'key':uuid.uuid4().hex}, method='PUT', expected=400)
    assert host.request(code)['link'] == old and key not in config.read_text()
    routes_now = host.request(relay, {'url':url, 'key':key}, method='PUT')
    assert routes_now['relay'] == {'url':url,'managed':False,'connected':True}
    assert config.stat().st_mode & 0o777 == 0o600 and config.read_text().startswith('# private settings\nCALA_PAIR_URL=\n')
    assert host.request(code)['state'] == 'inactive'
    host.request(code+'/claim', {'code':old}, expected=401)
    offer = host.request(code,{})['link']
    payload = json.loads(base64.b64decode(offer.split('#')[1]))['qr_payload']
    assert key not in str(payload) and payload['version'] == 2 and payload['relay']['origin'] == url+'/'
    host.request(relay, {'url':url}, method='PUT')
    host.request(relay, {'url':url, 'key':uuid.uuid4().hex}, method='PUT', expected=400)
    host.request(relay, {'url':'http://127.0.0.1:1'}, method='PUT', expected=400)
    assert host.request(code)['link'] == offer and host.request(routes) == routes_now
    host.stop()
    host.start()
    connected()
    # Check the actual relay path using the invitation issued before restarting.
    peer = client.request('/v1/peers/code', {'code':offer, 'expected_host':payload['host_id']})
    assert peer['relay_ready']
    browser = host.request(code+'/claim', {'code':host.request(code,{})['link']})
    token = host.token
    try:
        host.token = browser['token']
        host.request(routes, expected=403)
        host.request(relay, method='DELETE', expected=403)
    finally:
        host.token = token
    assert host.request(relay, method='DELETE')['relay'] is None
    assert key not in config.read_text() and 'CALA_RELAY_URL' not in config.read_text()
    assert 'relay' not in host.request('/v1/pairing/invites', {})['qr_payload']
    host.stop()
    host.start()
    assert host.request(routes)['relay'] is None
    host.stop()
    host.env.update(broker.host_env)
    host.start()
    assert host.request(routes)['relay']['managed']
    host.request(relay, method='DELETE', expected=409)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        exercise(Path(tmp), stack)
    print('PASS: route validation, hot reload, invitations, restart, relay pairing, host-only removal and env override')
