"""Exercise optional connector downloads without npm, system Node, or external accounts."""
import functools
import hashlib
import json
import subprocess
import uuid
import platform
import shutil
import sys
import tempfile
import threading
import time
import tomllib
import zipfile
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from smoke_peers import Core, ROOT


def source_restart(tmp):
    core = Core(tmp,'source')
    for key in ('CALA_EXTENSION_SOURCE_DIR','CALA_CONNECTOR_RELEASE_BASE_URL','CALA_FEISHU_WORKER'):
        core.env.pop(key,None)
    installed = tmp/'source/extensions/connectors'
    installed.mkdir(parents=True)
    feishu = installed/'feishu-worker.mjs'
    slack = installed/'slack-worker.mjs'
    current = ROOT/'connectors/dist'
    feishu.write_text('// Cala extension 0.1.0\n// previous')
    try:
        core.start()
        assert feishu.read_bytes() == (current/feishu.name).read_bytes()
        assert not slack.exists()
        core.stop()
        same_version = feishu.read_bytes().splitlines()[0]+b'\n// different contents'
        feishu.write_bytes(same_version)
        slack.write_text('// old')
        core.start()
        assert slack.read_bytes() == (current/slack.name).read_bytes()
        assert feishu.read_bytes() == same_version
        core.stop()
        newer = b'// Cala extension 99.0.0\n'
        slack.write_bytes(newer)
        core.start()
        core.request('/v1/extensions/update',{})
        assert feishu.read_bytes() == same_version and slack.read_bytes() == newer
        print('PASS: upgrade installed older and unversioned workers, skip equal or newer versions')
    finally:
        core.stop()


def exercise(tmp, node):
    system = {'Darwin':'macos','Linux':'linux'}[platform.system()]
    arch = {'arm64':'aarch64','aarch64':'aarch64','x86_64':'x86_64'}[platform.machine()]
    runtime = f'cala-node-{system}-{arch}.zip'
    version = tomllib.loads((ROOT/'Cargo.toml').read_text())['workspace']['package']['version']
    release = tmp/'releases'/f'v{version}'
    release.mkdir(parents=True)
    with zipfile.ZipFile(release/runtime,'w',zipfile.ZIP_DEFLATED,compresslevel=1) as archive:
        archive.write(node,'node')
        archive.write(node.parent.parent/'LICENSE','LICENSE')
    for service in ('feishu','slack'):
        shutil.copy(ROOT/'connectors/dist'/f'{service}-worker.mjs',release)
    manifest = ''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n' for p in release.iterdir())
    sums = release/'SHA256SUMS'
    sums.write_text('0'*64+'  feishu-worker.mjs\n')
    downloads = []

    class Handler(SimpleHTTPRequestHandler):
        def log_message(self, *args):
            downloads.append(Path(self.path).name)

    server = ThreadingHTTPServer(('127.0.0.1',0),functools.partial(Handler,directory=release.parent))
    threading.Thread(target=server.serve_forever,daemon=True).start()
    core = Core(tmp,'data')
    for key in ('CALA_EXTENSION_SOURCE_DIR','NVM_DIR','CALA_FEISHU_WORKER','NODE_PATH','NODE_OPTIONS'):
        core.env.pop(key,None)
    core.env.update(PATH='',HOME=str(tmp),CALA_CONNECTOR_RELEASE_BASE_URL=f'http://127.0.0.1:{server.server_port}')
    status = '/v1/connectors/installations'
    install = '/v1/connectors/feishu/install'
    destination = tmp/'data/extensions/connectors'
    controller = Core(tmp, 'controller')
    try:
        core.start()
        assert core.request(status)=={'feishu':False,'slack':False}
        assert not downloads and not destination.exists()
        assert 'checksum' in core.request(install,{},expected=400)['error']
        assert not destination.exists()
        sums.write_text(manifest)
        assert core.request(install,{})=={'feishu':True,'slack':False}
        assert not (destination/'slack-worker.mjs').exists()
        assert core.request('/v1/connectors/slack/install',{})=={'feishu':True,'slack':True}
        assert downloads.count(runtime)==1
        controller.start()
        invitation = core.request('/v1/pairing/invites', {'local_url':f'http://127.0.0.1:{core.port}'})
        peer = controller.request('/v1/peers', {'qr_payload':invitation['qr_payload'],'device_name':'Desktop','name':'Linux'})
        host = peer['host_id']
        def extension(*args):
            result = subprocess.run([ROOT/'target/debug/cala','--json','--host',host,'extension',*args],
                env=dict(controller.env,CALA_URL=f'http://127.0.0.1:{controller.port}'),
                text=True,capture_output=True,timeout=15,check=True)
            return json.loads(result.stdout)

        assert extension('list')['feishu']['current']==version
        assert controller.request(status)=={'feishu':False,'slack':False}
        slack='/v1/hosts/'+host+'/connectors/slack/setup'
        config={'app_token':'fixture-app','bot_token':'fixture-bot','owner_id':'fixture-owner'}
        account=controller.request(slack,config,key=str(uuid.uuid4()),method='PUT')
        assert account['configured'] and 'fixture' not in json.dumps(account)
        saved=tmp/'data/slack-installation.json'
        original=saved.read_bytes()
        assert not (tmp/'controller/slack-installation.json').exists()
        assert not extension('uninstall','slack')['slack']['installed']
        assert saved.read_bytes()==original and (destination/'node').is_file()
        assert extension('update')['feishu']['ready'] and not (destination/'slack-worker.mjs').exists()
        assert extension('install','slack')['slack']['ready']
        assert downloads.count(runtime)==1
        worker=destination/'feishu-worker.mjs'
        worker.write_bytes(b'// Cala extension 0.0.1\n'+worker.read_bytes())
        assert extension('list')['feishu']['current']=='0.0.1'
        sums.write_text('0'*64+'  feishu-worker.mjs\n')
        assert 'checksum' in core.request('/v1/extensions/feishu/update',{},expected=400)['error']
        assert extension('list')['feishu']['current']=='0.0.1'
        sums.write_text(manifest)
        assert extension('update','feishu')['feishu']['current']==version
        assert not (tmp/'controller/extensions').exists()
        controller.stop()
        core.stop()
        current = (release/worker.name).read_bytes()
        previous = b'// Cala extension 0.0.1\n'+current
        worker.write_bytes(previous)
        for checksums, expected in [('0'*64+'  feishu-worker.mjs\n',previous),(manifest,current)]:
            sums.write_text(checksums)
            downloads.clear()
            core.start()
            for _ in range(100):
                if worker.name in downloads and worker.read_bytes() == expected:
                    break
                time.sleep(.05)
            core.stop()
            assert downloads == ['SHA256SUMS',worker.name]
            assert worker.read_bytes() == expected
            assert saved.read_bytes()==original
        server.shutdown()
        core.start()
        assert core.request(status)=={'feishu':True,'slack':True}
        print('PASS: clean Core, checksum failure, retry, shared Node, release upgrade, offline restart')
    finally:
        controller.stop()
        core.stop()
        server.server_close()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as directory:
        source_restart(Path(directory))
        exercise(Path(directory),Path(sys.argv[1]).resolve())
