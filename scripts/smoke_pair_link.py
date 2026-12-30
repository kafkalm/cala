"""Pair two isolated Cores using only the invitation, with no public services."""
import base64
import json
import sqlite3
import tempfile
from contextlib import ExitStack
from pathlib import Path

from smoke_peers import Core


def exercise(tmp, stack):
    host, client = Core(tmp, 'host'), Core(tmp, 'client')
    for core in (host, client):
        for key in ('CALA_PAIR_URL', 'CALA_RELAY_URL', 'CALA_RELAY_HOST_KEY', 'CALA_REMOTE_URL'):
            core.env.pop(key, None)
        stack.callback(core.stop)
    (tmp/'host').mkdir()
    config = tmp/'host'/'remote.env'
    config.write_text('CALA_PAIR_URL=\n')
    client.env['CALA_PAIR_URL'] = 'http://127.0.0.1:0'
    host.start()
    client.start()
    for core in (host, client):
        core.request('/v1/pairing/endpoints', {'local_url':f'http://127.0.0.1:{core.port}'}, method='PUT')

    path = '/v1/pairing/code'
    def link(core, mesh=False):
        row = core.request(path + ('?mesh=true' if mesh else ''), {})
        assert row['state'] == 'active' and row['code'] is None
        assert row['link'].startswith('cala://pair#')
        assert core.request(path)['link'] == row['link']
        return row['link']

    def decode(link):
        return json.loads(base64.b64decode(link.split('#')[1]))

    def assert_rejected(core, link):
        code = decode(link)['qr_payload']['code']
        core.request('/v1/pairing/claim', {'code':code, 'device_name':'Test phone'}, expected=401)

    # Unreachable Pair and explicitly disabled Pair both allow a local invite.
    reverse = link(client)
    client.request(path, method='DELETE')
    assert_rejected(client, reverse)
    first = link(host)
    invitation = decode(first)
    assert set(invitation) == {'qr_payload', 'expires_at', 'name'}
    assert invitation['qr_payload']['remote_url'] is None
    assert 'relay' not in invitation['qr_payload']
    assert 'owner' not in invitation and host.token not in str(invitation)
    assert_rejected(client, first)
    client.request('/v1/peers/code/preview', {'code':'cala://pair#bad'}, expected=400)

    changed = link(host, True)
    assert_rejected(host, first)
    preview = client.request('/v1/peers/code/preview', {'code':changed})
    assert preview['mesh'] and 'link' not in preview and 'code' not in preview
    client.request('/v1/peers/code', {'code':changed, 'expected_host':preview['host_id'], 'mesh':False}, expected=409)
    peer = client.request('/v1/peers/code', {'code':changed, 'expected_host':preview['host_id'], 'mesh':True})
    assert peer['reverse_connected']
    assert host.request(path)['state'] == 'paired' and not host.request(path)['link']
    assert_rejected(host, changed)

    expired = link(host)
    with sqlite3.connect(tmp/'host'/'cala.sqlite') as db:
        db.execute('UPDATE pairing_invites SET expires_at=unixepoch()-1')
    assert_rejected(host, expired)
    host.stop()
    config.write_text('CALA_PAIR_URL=\nCALA_REMOTE_URL=https://mini.example.com/\n')
    host.start()
    assert host.request('/v1/pairing/endpoints')['remote_url'] == 'https://mini.example.com'
    payload = host.request('/v1/pairing/invites', {})['qr_payload']
    assert payload['remote_url'] == 'https://mini.example.com' and 'relay' not in payload
    local_only = host.request('/v1/pairing/invites', {'local_url':payload['local_url']})['qr_payload']
    assert local_only['remote_url'] is None


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        exercise(Path(tmp), stack)
    print('PASS: Pair offline/disabled, link preview, Mesh, replay, cancellation, expiry and self-hosted HTTPS')
