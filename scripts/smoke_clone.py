"""Exercise project creation against a local Git HTTP repository, including retries."""
import functools
import http.server
import subprocess
import tempfile
import threading
from pathlib import Path

from smoke_peers import Core


class Repository(http.server.SimpleHTTPRequestHandler):
    hits = 0

    def log_message(self, *args):
        pass

    def do_GET(self):
        Repository.hits += 1
        super().do_GET()


def main():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        parent = root / "Work folder"
        parent.mkdir()
        source = root / 'src'
        source.mkdir()

        def git(*args, cwd=source):
            return subprocess.check_output(['git', *args], cwd=cwd, text=True).strip()

        git('init', '--quiet')
        (source / "README.md").write_text("Cala clone test\n")
        git('add', 'README.md')
        git('-c', 'user.name=Cala', '-c', 'user.email=cala@localhost', '-c', 'commit.gpgsign=false',
            'commit', '-q', '-m', 'test(project): seed checkout')
        git('clone', '-q', '--bare', str(source), str(root / 'sample.git'))
        git('update-server-info', cwd=root / 'sample.git')

        handler = functools.partial(Repository, directory=tmp)
        with http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            core = Core(root, 'data')
            url = f'http://127.0.0.1:{server.server_port}/sample.git'
            dest = parent / 'sample'
            body = dict(name='My project', clone_url=url, workdir=str(dest))
            core.start()
            try:
                def create(expected=200, **overrides):
                    return core.request('/v1/projects', {**body, **overrides}, expected=expected)

                create(400, default_provider_id='missing')
                create(400, space_id='missing')
                create(400, clone_url='file:///tmp/local')
                assert Repository.hits == 0
                create(400, clone_url=url+'-missing')
                assert not list(parent.iterdir())
                assert len(core.request('/v1/snapshot')['projects']) == 1
                created = create()
                assert created['workdir'] == str(dest)
                assert git('rev-parse', 'HEAD', cwd=dest) == git('rev-parse', 'HEAD')
                assert git('remote', 'get-url', 'origin', cwd=dest) == url
                assert git('status', '--porcelain', cwd=dest) == ''
                (dest / 'README.md').write_text('My edit')
                create(400)
                assert (dest / 'README.md').read_text() == 'My edit'
                assert list(parent.iterdir()) == [dest]
                managed = Path(create(workdir=None)['workdir'])
                assert managed.is_relative_to(root / 'data') and (managed / 'README.md').is_file()
                assert len(core.request('/v1/snapshot')['projects']) == 3
                print('URL validation, failed clone, retry, existing files and managed destination passed')
            finally:
                core.stop()
                server.shutdown()


if __name__ == '__main__':
    main()
