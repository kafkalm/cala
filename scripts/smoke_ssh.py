"""Run against a temporary SSH server and home. Requires asyncssh and built debug binaries."""
import asyncio
import functools
import hashlib
import platform
import threading
import tomllib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import uuid
import os
import shlex
import shutil
import signal
import socket
import tempfile
from pathlib import Path

import asyncssh
from smoke_peers import Core, ROOT


async def exercise(tmp, source):
    # Translate the remote loopback into a free fixture port on this machine.
    # Never stop or contact the user's running Core.
    with socket.socket() as probe:
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        probe.bind(('127.0.0.1', 0))
        remote_port = probe.getsockname()[1]
    home = tmp / 'remote'
    home.mkdir()
    key = asyncssh.generate_private_key('ssh-ed25519')
    identity = tmp / 'identity'
    identity.write_bytes(key.export_private_key())
    identity.chmod(0o600)
    connections = set()
    groups = []

    os_name = {'Darwin': 'macos', 'Linux': 'linux'}[platform.system()]
    arch = {'arm64': 'aarch64', 'aarch64': 'aarch64', 'x86_64': 'x86_64'}[platform.machine()]
    asset = f'cala-core-{os_name}-{arch}'
    cli_asset = f'cala-cli-{os_name}-{arch}'
    version = tomllib.loads((ROOT/'Cargo.toml').read_text())['workspace']['package']['version']
    release = tmp/'releases'/f'v{version}'
    release.mkdir(parents=True)
    binary = ROOT/'target/debug/cala-core'
    if source == "available":
        shutil.copyfile(binary, release/asset)
        shutil.copyfile(binary.with_name('cala'), release/cli_asset)
    downloads = []
    uploads = []
    class Releases(SimpleHTTPRequestHandler):
        def do_GET(self):
            downloads.append(self.path)
            super().do_GET()
        def log_message(self, *args):
            pass
    http = ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(Releases, directory=tmp/'releases'))
    threading.Thread(target=http.serve_forever, daemon=True).start()

    class Host(asyncssh.SSHServer):
        def connection_made(self, conn):
            connections.add(conn)
            self.conn = conn

        def public_key_auth_supported(self):
            return True

        def validate_public_key(self, username, supplied):
            return username == 'fixture' and supplied == key.convert_to_public()

        async def connection_requested(self, host, port, *_):
            if host == '127.0.0.1' and port == 4318:
                return await self.conn.forward_connection(host, remote_port)
            return False

    async def run_remote(session):
        installed = home/'.cala/bin'/('cala' if source == 'available' else 'cala-core')
        proc = await asyncio.create_subprocess_exec('/bin/sh', '-c', session.command.replace('127.0.0.1:4318', f'127.0.0.1:{remote_port}'),
            env={**({'CALA_SSH_RELEASE_BASE_URL': f'http://127.0.0.1:{http.server_port}'} if source else {}),
                 'HOME': str(home), 'PATH': '/usr/bin:/bin', 'CALA_CODEX_BIN': str(ROOT/'scripts/fixtures/codex.py'),
                 'CALA_CLI_TEST_BINARY': str(installed), 'CALA_CLI_TEST_TRACE': str(home/'trace')},
            stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE, start_new_session=True)
        groups.append(proc.pid)
        payload = await session.stdin.read()
        if payload:
            uploads.append(len(payload))
        stdout, stderr = await proc.communicate(payload)
        session.stdout.write(stdout)
        session.stderr.write(stderr)
        session.exit(proc.returncode)

    server = await asyncssh.listen('127.0.0.1', 0, server_factory=Host,
        server_host_keys=[asyncssh.generate_private_key('ssh-ed25519')],
        process_factory=run_remote, encoding=None)
    config = tmp/'ssh_config'
    config.write_text(f'Host fixture\n Hostname 127.0.0.1\n Port {server.get_port()}\n'
        f' User fixture\n IdentityFile {identity}\n IdentitiesOnly yes\n UserKnownHostsFile {tmp}/known_hosts\n')
    wrapper = tmp/'ssh'
    wrapper.write_text(f'#!/bin/sh\nexec {shlex.quote(shutil.which("ssh"))} -F {shlex.quote(str(config))} "$@"\n')
    wrapper.chmod(0o700)
    book = Core(tmp, 'local')
    book.env['PATH'] = str(tmp)+os.pathsep+os.environ['PATH']
    async def request(*args):
        return await asyncio.to_thread(book.request, *args)
    async def online(host):
        for _ in range(100):
            rows = (await request('/v1/peers'))['peers']
            if len(rows) == 1 and rows[0]['host_id'] == host and rows[0]['path'] == 'ssh':
                try:
                    return await request(f'/v1/hosts/{host}/snapshot')
                except AssertionError:
                    pass
            await asyncio.sleep(.15)
        raise AssertionError('SSH peer did not reconnect')
    try:
        await asyncio.to_thread(book.start)
        if source == "available":
            for manifest, reason in [
                ('', 'Invalid or missing'),
                ('0'*64 + f'  {asset}-other\n', 'Invalid or missing'),
                ('0'*63 + f'  {asset}\n', 'Invalid or missing'),
                ('0'*64 + f'  {asset}\n', 'Checksum mismatch'),
            ]:
                (release/'SHA256SUMS').write_text(manifest)
                rejected = await request('/v1/peers/ssh', {'target':'fixture'}, None, 400)
                assert reason in rejected['error'], rejected
                assert not (home/'.cala/bin/cala-core').exists() and not uploads
            with binary.open('rb') as stream:
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            manifest = f'{digest}  {asset}\n'
            (release/'SHA256SUMS').write_text(manifest + '0'*64 + f'  {cli_asset}\n')
            rejected = await request('/v1/peers/ssh', {'target':'fixture'}, None, 400)
            assert 'Checksum mismatch for ' + cli_asset in rejected['error'], rejected
            assert not (home/'.cala/bin/cala-core').exists() and not (home/'.cala/bin/cala').exists()
            with (release/cli_asset).open('rb') as stream:
                cli_digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            (release/'SHA256SUMS').write_text(manifest + f'{cli_digest}  {cli_asset}\n')
            downloads.clear()
        else:
            rejected = await request('/v1/peers/ssh', {'target':'fixture'}, None, 400)
            error = 'Failed to download SHA256SUMS' if source else 'no download URL is configured'
            assert error in rejected['error'], rejected
            assert not (home/'.cala/bin/cala-core').exists() and not uploads
            # An already installed Core can be paired without a release source.
            (home/'.cala/bin').mkdir(parents=True, exist_ok=True)
            shutil.copy2(binary, home/'.cala/bin/cala-core')
        peer = await request('/v1/peers/ssh', {'target': 'fixture'})
        assert (home/'.cala/bin/cala-core').is_file()
        expected = [f'/v{version}/SHA256SUMS'] if source else []
        if source == "available":
            expected.extend([f'/v{version}/{asset}', f'/v{version}/{cli_asset}'])
            assert os.access(home/'.cala/bin/cala', os.X_OK)
        assert downloads == expected, downloads
        assert not uploads, uploads
        host = peer['host_id']
        await online(host)
        prefix = '/v1/hosts/'+host
        topic = await request(prefix+'/topics', {'project_id':'inspiration','title':'SSH'}, str(uuid.uuid4()))
        task = await request(prefix+'/tasks', {'topic_id':topic['id'],'prompt':'approve','title':'approval'}, str(uuid.uuid4()))
        path = prefix+'/tasks/'+task['id']
        await request(path+'/run', {}, str(uuid.uuid4()))
        for _ in range(100):
            approvals = (await request(path+'/requests'))['requests']
            if approvals:
                break
            await asyncio.sleep(.1)
        approval, = approvals
        for conn in list(connections):
            conn.abort()
        await online(host)
        await asyncio.to_thread(book.stop)
        await asyncio.to_thread(book.start)
        await online(host)
        restored, = (await request(path+'/requests'))['requests']
        assert restored['id'] == approval['id']
        await request(path+'/requests/'+approval['id']+'/respond',
            {'response':{'kind':'approval','action_id':'accept'}}, str(uuid.uuid4()))
        for _ in range(100):
            if (await request(path))['status'] == 'completed':
                break
            await asyncio.sleep(.1)
        assert (await request(path))['status'] == 'completed'
        # Even an offline Core-only executor must inject a functional CLI.
        probe = await request(prefix+'/tasks', {'topic_id':topic['id'],'title':'CLI','prompt':'fixture-cli-session'}, str(uuid.uuid4()))
        probe_path = prefix+'/tasks/'+probe['id']
        await request(probe_path+'/run', {}, str(uuid.uuid4()))
        for _ in range(100):
            state = await request(probe_path)
            if state['status'] not in ('queued','running'):
                break
            await asyncio.sleep(.1)
        assert state['status'] == 'completed' and probe['id'] in (home/'trace').read_text(), state
        assert (home/'.cala/bin/cala').is_file() == (source == 'available')
        again = await request('/v1/peers/ssh', {'target':'fixture'})
        assert downloads == expected and not uploads
        assert again['device_id'] == peer['device_id']
        await request(f'/v1/peers/{host}', None, None, 200, 'DELETE')
        assert (await request('/v1/peers'))['peers'] == []
        print(source or 'no download URL', 'PASS: OpenSSH clean deployment, pairing, snapshot, reconnect, restart and removal')
    finally:
        await asyncio.to_thread(book.stop)
        http.shutdown()
        http.server_close()
        server.close()
        await server.wait_closed()
        for group in groups:
            try:
                os.killpg(group, signal.SIGTERM)
            except ProcessLookupError:
                pass
        # Core drains requests on SIGTERM. Wait until its listener has closed
        # before starting the next independent executor on the standard port.
        for _ in range(100):
            with socket.socket() as probe:
                if probe.connect_ex(('127.0.0.1', remote_port)) != 0:
                    break
            await asyncio.sleep(.1)


if __name__ == '__main__':
    for source in ("available", "unreachable"):
        with tempfile.TemporaryDirectory() as directory:
            asyncio.run(exercise(Path(directory), source))
