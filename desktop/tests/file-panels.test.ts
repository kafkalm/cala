import {test} from 'node:test';
import assert from 'node:assert/strict';
import {FilePanels, missingFile, skipFile} from '../src/shared/session/filePanels.ts';

const request = (id: string, event: number, path: string) => ({id, file_request: {id: event, path}});

test('an initial workspace read never reopens history, including after manual close', () => {
  const files = new FilePanels();
  files.receive([request('b', 3, 'plan.md')]);
  assert.equal(files.get('b').open, false);
  files.receive([request('b', 4, 'plan.md')]);
  const b = files.get('b');
  assert.equal(b.open, true);
  b.open = false;
  files.receive([request('b', 4, 'plan.md')]);
  assert.equal(files.get('b').open, false);
  files.receive([request('b', 5, 'plan.md')]);
  assert.equal(files.get('b').open, true);
  assert.deepEqual(files.get('b').paths, ['plan.md']);
});

test('background requests update only their own file tabs, including on other hosts', () => {
  const files = new FilePanels();
  const local = 'session';
  const remote = JSON.stringify(['peer', local]);
  files.receive([{id:local}, {id:remote}]);
  const a = files.get(local);
  a.paths = ['local.md'];
  a.active = 'local.md';
  a.open = true;
  files.receive([request(remote, 7, 'one.md')]);
  files.receive([request(remote, 8, 'two.pdf')]);
  assert.deepEqual(a, {paths:['local.md'], active:'local.md', open:true});
  assert.equal(files.get(local), a);
  const b = files.get(remote);
  assert.deepEqual(b.paths, ['one.md','two.pdf']);
  assert.equal(b.active, 'two.pdf');
  assert.equal(b.open, true);
  b.active = 'one.md';
  files.receive([request(remote, 8, 'two.pdf')]);
  assert.equal(files.get(remote).active, 'one.md');
});

test('requests do not depend on the session being mounted or its transcript length', () => {
  const files = new FilePanels();
  files.receive([]);
  files.receive(Array.from({length:500}, (_, i) => request(String(i), i+1, i+'.md')));
  files.receive([request('499', 100000, 'new.md')]);
  assert.equal(files.get('0').active,'0.md');
  assert.equal(files.get('499').active,'new.md');
});

test('a missing file leaves a hidden panel closed until a fresh request', () => {
  const files = new FilePanels();
  files.receive([]);
  files.receive([request('b', 1, 'gone.md')]);
  skipFile(files.get('b'), 'gone.md');
  files.receive([request('b', 1, 'gone.md')]);
  assert.equal(files.get('b').open, false);
  assert.deepEqual(files.get('b').paths, []);
  files.receive([request('b', 2, 'gone.md')]);
  assert.equal(files.get('b').active, 'gone.md');
  assert.equal(files.get('b').open, true);
});

test('repeated background requests for a deleted file preserve the previous selection', () => {
  const files = new FilePanels();
  files.receive([]);
  files.receive([request('b', 1, 'design.md')]);
  files.receive([request('b', 2, 'gone.md')]);
  files.receive([request('b', 3, 'gone.md')]);
  const panel = files.get('b');
  skipFile(panel, 'gone.md');
  assert.equal(panel.open, true);
  assert.equal(panel.active, 'design.md');
  assert.deepEqual(panel.paths, ['design.md']);
});

test('only a missing workspace file is silently skipped', () => {
  assert.equal(missingFile('HTTP 404: File not found'), true);
  assert.equal(missingFile('HTTP 404 · File not found'), true);
  assert.equal(missingFile('HTTP 404: Unknown task'), false);
  assert.equal(missingFile('HTTP 403: Permission denied'), false);
});
