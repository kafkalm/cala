"""Exercise optional connector downloads without npm, system Node, or external accounts."""
import functools
import hashlib
import platform
import shutil
import sys
import tempfile
import threading
import tomllib
import zipfile
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from smoke_peers import Core, ROOT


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
    for key in ('CALA_CONNECTOR_ELECTRON','CALA_FEISHU_WORKER','NODE_PATH','NODE_OPTIONS'):
        core.env.pop(key,None)
    core.env.update(PATH='',HOME=str(tmp),CALA_CONNECTOR_RELEASE_BASE_URL=f'http://127.0.0.1:{server.server_port}')
    status = '/v1/connectors/installations'
    install = '/v1/connectors/feishu/install'
    destination = tmp/'data/extensions/connectors'
    try:
        core.start()
        assert core.request(status)=={'feishu':False,'slack':False}
        assert not downloads and not destination.exists()
        assert 'checksum' in core.request(install,{},expected=400)['error']
        assert not list(destination.iterdir())
        sums.write_text(manifest)
        assert core.request(install,{})=={'feishu':True,'slack':False}
        assert not (destination/'slack-worker.mjs').exists()
        assert core.request('/v1/connectors/slack/install',{})=={'feishu':True,'slack':True}
        assert downloads.count(runtime)==1
        core.stop()
        server.shutdown()
        core.start()
        assert core.request(status)=={'feishu':True,'slack':True}
        print('PASS: clean Core, checksum failure, retry, shared Node, offline restart')
    finally:
        core.stop()
        server.server_close()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(directory),Path(sys.argv[1]).resolve())
