#!/usr/bin/env python3
"""Cala pre-push hook and GitHub Actions check. Keep this file standalone."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

TYPES = 'feat|fix|perf|refactor|docs|test|chore|build|ci|style|revert|merge'
BRANCH = re.compile(rf'(?:{TYPES}|cala)/[a-z][a-z0-9]*(?:-[a-z0-9]+)*')
TITLE = re.compile(rf'(?:{TYPES})\([^()\s]+\)!?: \S.*')
HEADS = 'refs/heads/'


def git(*args):
    return subprocess.check_output(['git', *args], text=True).strip()


def core_version(revision):
    manifest = git('show', revision + ':Cargo.toml')
    match = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"$', manifest, re.M)
    return tuple(map(int, match.groups())) if match else None


def install():
    if subprocess.run(['git', 'config', '--get', 'core.hooksPath'], stdout=subprocess.DEVNULL).returncode == 0:
        sys.exit('Custom core.hooksPath configured. Call scripts/check_git.py from your existing pre-push hook.')
    hook = Path(git('rev-parse', '--git-common-dir')) / 'hooks' / 'pre-push'
    hook.parent.mkdir(exist_ok=True)
    source = Path(__file__)
    if hook.is_symlink() or (hook.exists() and hook.read_bytes().splitlines()[:2] != source.read_bytes().splitlines()[:2]):
        sys.exit('Existing pre-push hook left intact. Add scripts/check_git.py to it manually.')
    shutil.copyfile(source, hook)
    hook.chmod(0o755)
    print('Installed Cala pre-push for all worktrees of this clone.')


def check(branch, before, after, remote):
    ok = True
    if branch != 'main' and not BRANCH.fullmatch(branch):
        print(f'Invalid branch {branch!r}. Use type/lowercase-name, e.g. fix/image-loading.', file=sys.stderr)
        ok = False
    # A new branch has no before SHA. Do not lint inherited main history.
    base = before if before.strip('0') else None
    if not base and branch != 'main':
        main = f'refs/remotes/{remote}/main'
        if subprocess.run(['git', 'show-ref', '--verify', '--quiet', main]).returncode == 0:
            base = main
    if base and git('diff', '--name-only', '--diff-filter=M', f'{base}...{after}', '--', 'connectors/dist/*-worker.mjs'):
        old, new = core_version(base), core_version(after)
        if not old or not new or new <= old:
            print('Bump the Core version in Cargo.toml and rebuild both connector workers.', file=sys.stderr)
            ok = False
    history = git('log', '-z', '--format=%h %B', f'{base}..{after}' if base else after, '--')
    for entry in history.split('\0'):
        if not entry:
            continue
        sha, _, title = entry.partition('\n')[0].partition(' ')
        if not TITLE.fullmatch(title):
            print(f'{branch} {sha}: expected type(scope): summary, e.g. fix(editor): preserve selection', file=sys.stderr)
            ok = False
    return ok


def main():
    if sys.argv[1:] == ['--install']:
        install()
        return True
    if sys.argv[1:] == ['--ci']:
        return check(os.environ['BRANCH'], os.environ['BEFORE'], os.environ['AFTER'], 'origin')
    if len(sys.argv) != 3:
        sys.exit('Run git push to trigger the pre-push hook. Use --install for setup or --ci in GitHub Actions.')
    ok = True
    for line in sys.stdin:
        _, after, ref, before = line.split()
        if ref.startswith(HEADS) and after.strip('0'):
            if not check(ref[len(HEADS):], before, after, sys.argv[1]):
                ok = False
    return ok


if __name__ == '__main__':
    try:
        sys.exit(0 if main() else 1)
    except subprocess.CalledProcessError:
        sys.exit('Could not read the commit range. Fetch the remote history and retry.')
