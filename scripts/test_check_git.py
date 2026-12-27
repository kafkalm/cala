"""Exercise the installed hook against a disposable local remote."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name('check_git.py')


class GitChecks(unittest.TestCase):
    def command(self, *args, error=None, **env):
        result = subprocess.run(args, cwd=self.repo, capture_output=True, text=True,
                                env=dict(self.env, **env))
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def git(self, *args, **kwargs):
        return self.command('git', *args, **kwargs)

    def commit(self, title):
        self.git('commit', '-qm', title, '--allow-empty')

    def install(self, **kwargs):
        self.command(sys.executable, SCRIPT, '--install', **kwargs)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name)
        self.env = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM='1')
        self.git('init', '-q', '-b', 'main')
        self.git('init', '-q', '--bare', '-b', 'main', 'remote.git')
        self.git('remote', 'add', 'origin', './remote.git')
        self.git('config', 'user.name', 'Git test')
        self.git('config', 'user.email', 'test@example.org')
        self.commit('legacy history')
        self.git('push', 'origin', 'main')
        self.install()

    def test_no_arguments_exits_without_waiting_for_stdin(self):
        with subprocess.Popen([sys.executable, SCRIPT], cwd=self.repo, stdin=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True) as process:
            try:
                self.assertNotEqual(process.wait(timeout=5), 0)
                self.assertIn('git push', process.stderr.read())
            finally:
                process.kill()

    def test_main_and_new_branches(self):
        self.install()
        self.commit('fix(editor): preserve selection')
        self.git('push', 'origin', 'HEAD:main', 'HEAD:refs/heads/feat/new-feature',
                 'HEAD:refs/heads/cala/harbor-2')
        self.git('push', 'origin', ':feat/new-feature')

    def test_destination_and_multiple_refs(self):
        self.commit('docs(git): describe checks')
        self.git('push', 'origin', 'HEAD:main', 'HEAD:refs/heads/BadName', error='Invalid branch')
        self.assertEqual(self.git('ls-remote', 'origin', 'refs/heads/main').split()[0],
                         self.git('rev-parse', 'HEAD^'))

    def test_invalid_middle_commit(self):
        self.commit('fix: missing scope')
        self.commit('test(git): check push')
        for branch in ('main', 'fix/editor'):
            self.git('push', 'origin', 'HEAD:refs/heads/' + branch, error='type(scope)')
            self.command(sys.executable, SCRIPT, '--ci', BRANCH=branch, AFTER=self.git('rev-parse', 'HEAD'),
                         BEFORE=self.git('rev-parse', 'origin/main') if branch == 'main' else '0' * 40,
                         error='type(scope)')

    def test_ci_new_branch_and_first_line(self):
        self.commit('feat(api)!: change format')
        self.command(sys.executable, SCRIPT, '--ci', BRANCH='feat/api', AFTER='HEAD', BEFORE='0' * 40)
        self.commit('feat(api):\nmissing title')
        self.git('push', 'origin', 'main', error='type(scope)')

    def test_existing_hook(self):
        hook = self.repo / '.git/hooks/pre-push'
        hook.write_text('#!/bin/sh\nexit 0\n')
        self.install(error='left intact')
        self.assertEqual(hook.read_text(), '#!/bin/sh\nexit 0\n')


if __name__ == '__main__':
    unittest.main()
