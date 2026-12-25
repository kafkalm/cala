const test = require('node:test');
const assert = require('node:assert/strict');
const { transformSync } = require('esbuild');
const fs = require('node:fs');

function client(platform = 'MacIntel', desktop = true, storage = new Map()) {
  const native = [];
  const window = { addEventListener() {} };
  if (desktop) window.calaSetShortcuts = (...keys) => native.push(keys);
  const source = fs.readFileSync(require.resolve('../src/shared/shortcuts.ts'), 'utf8');
  const { code } = transformSync(source, { loader: 'ts', format: 'cjs' });
  const mod = { exports: {} };
  new Function('module', 'require', 'navigator', 'window', 'localStorage', code)(
    mod, require, { platform }, window,
    { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
  );
  return { ...mod.exports, native };
}

test('desktop shortcuts apply immediately, survive restart, and restore native bindings', () => {
  const storage = new Map();
  const app = client('MacIntel', true, storage);
  const { defaults, saveShortcuts, matches, native } = app;
  const tools = ['Meta+Shift+B', 'Meta+T', 'Meta+B', 'Control+`'];
  assert.deepEqual(native, [['Meta+Shift+K', 'Meta+W', tools]]);
  const search = { metaKey: true, code: 'KeyK' };
  assert.equal(app.shortcutLabel(defaults.settings), '⌘,');
  assert.ok(matches('settings', { metaKey: true, key: ',', code: 'Comma' }));
  assert.ok(!matches('settings', { key: ',', code: 'Comma' }));
  assert.ok(matches('search', search));
  assert.ok(matches('bot', { ...search, shiftKey: true }));
  assert.ok(matches('terminal', { ctrlKey: true, code: 'Backquote' }));
  assert.ok(matches('save', { metaKey: true, code: 'KeyS' }));
  assert.ok(matches('find', { metaKey: true, code: 'KeyF' }));
  assert.ok(matches('send', { key: 'Enter' }));
  assert.ok(!matches('send', { key: 'Enter', shiftKey: true }));
  saveShortcuts({ ...defaults, search: 'Meta+J', bot: '', close: 'Alt+W', send: 'Meta+Enter' });
  assert.deepEqual(native.at(-1), ['', 'Alt+W', tools]);
  assert.ok(!matches('search', search));
  assert.ok(!matches('bot', { ...search, shiftKey: true }));
  assert.ok(matches('send', { metaKey: true, key: 'Enter' }));
  assert.ok(!matches('send', { key: 'Enter' }));
  const reopened = client('MacIntel', true, storage);
  assert.ok(reopened.matches('search', { metaKey: true, code: 'KeyJ' }));
  assert.deepEqual(reopened.native, [['', 'Alt+W', tools]]);
  reopened.saveShortcuts(defaults);
  assert.deepEqual(reopened.native.at(-1), native[0]);
});

test('tool shortcuts distinguish toggle, new tabs and shell input', () => {
  const app = client();
  assert.ok(app.matches('tools', { metaKey: true, shiftKey: true, code: 'KeyB' }));
  assert.ok(app.matches('newTerminal', { metaKey: true, code: 'KeyT' }));
  assert.ok(!app.matches('terminal', { ctrlKey: true, shiftKey: true, code: 'Backquote' }));
  assert.ok(app.matches('newBrowserTab', { metaKey: true, code: 'KeyB' }));
  assert.ok(!app.matches('newTerminal', { ctrlKey: true, code: 'KeyT' }));
  app.saveShortcuts({ ...app.defaults, newBrowserTab: '' });
  assert.ok(!app.matches('newBrowserTab', { metaKey: true, code: 'KeyB' }));
  assert.equal(app.native.at(-1)[2][2], '');
});

test('existing terminal toggle keeps its customized chord', () => {
  const storage = new Map([['cala.shortcuts', JSON.stringify({ terminal: 'Control+Shift+`' })]]);
  const app = client('MacIntel', true, storage);
  const key = { ctrlKey: true, shiftKey: true, code: 'Backquote' };
  assert.ok(app.matches('terminal', key));
  assert.ok(!app.matches('newTerminal', key));
});

test('link and session clicks can use the same key or change independently', () => {
  const { defaults, clickMatches, saveShortcuts } = client();
  const click = { button: 0, metaKey: true };
  assert.ok(clickMatches('fullscreen', click));
  assert.ok(clickMatches('external', click));
  assert.ok(!clickMatches('fullscreen', { button: 0 }));
  assert.ok(!clickMatches('fullscreen', { ...click, shiftKey: true }));
  saveShortcuts({ ...defaults, fullscreen: 'Shift', external: '' });
  assert.ok(clickMatches('fullscreen', { button: 0, shiftKey: true }));
  assert.ok(!clickMatches('external', click));
  assert.ok(!clickMatches('external', { button: 0 }));
});

test('web keeps close separate from the browser tab shortcut', () => {
  const { defaults, matches } = client('Win32', false);
  assert.equal(defaults.fullscreen, 'Control');
  assert.ok(matches('search', { ctrlKey: true, code: 'KeyK' }));
  assert.ok(!matches('close', { ctrlKey: true, code: 'KeyW' }));
  assert.ok(matches('close', { altKey: true, shiftKey: true, code: 'KeyW' }));
});

test('key search distinguishes a single key, a chord and a modified click', () => {
  const { actions, chord, defaults, saveShortcuts, searchShortcut } = client();
  const results = query => actions.filter(action => searchShortcut(action, query));
  assert.deepEqual(results('K'), ['search', 'bot']);
  assert.deepEqual(results(chord({ key: 'Meta', metaKey: true })), ['newTopic', 'settings', 'search', 'bot', 'close', 'tools', 'newTerminal', 'newBrowserTab', 'splitRight', 'splitDown', 'nextPane', 'zoomPane', 'find', 'save', 'fullscreen', 'external']);
  assert.deepEqual(results('Meta+K'), ['search']);
  assert.deepEqual(results('Meta+Shift+K'), ['bot']);
  assert.deepEqual(results('Meta+Click'), ['fullscreen', 'external']);
  assert.deepEqual(results('Control+K'), ['search']);
  assert.deepEqual(results('Enter'), ['zoomPane', 'send']);
  saveShortcuts({ ...defaults, search: 'Meta+J', bot: '', fullscreen: 'Shift' });
  assert.deepEqual(results('K'), []);
  assert.deepEqual(results('Meta+J'), ['search']);
  assert.deepEqual(results('Shift+Click'), ['fullscreen']);
  assert.deepEqual(results(''), actions);
});

test('pane shortcuts leave shell control sequences alone', () => {
  const { matches } = client();
  assert.ok(matches('splitRight', {metaKey: true, code: 'KeyD'}));
  assert.ok(matches('splitDown', {metaKey: true, shiftKey: true, code: 'KeyD'}));
  assert.ok(!matches('splitRight', {ctrlKey: true, code: 'KeyD'}));
  assert.ok(!matches('splitDown', {ctrlKey: true, shiftKey: true, code: 'KeyD'}));
});

test('new topic uses the platform shortcut and respects rebinding', () => {
  const { defaults, matches, saveShortcuts } = client();
  const event = { metaKey: true, code: 'KeyN' };
  assert.ok(matches('newTopic', event));
  assert.ok(!matches('newTopic', { ...event, shiftKey: true }));
  saveShortcuts({ ...defaults, newTopic: 'Meta+Shift+N' });
  assert.ok(!matches('newTopic', event));
  assert.ok(matches('newTopic', { ...event, shiftKey: true }));
  assert.ok(client('Win32').matches('newTopic', { ctrlKey: true, code: 'KeyN' }));
});

test('dictation matches the physical Option+D key and respects rebinding', () => {
  const { defaults, matches, saveShortcuts } = client();
  const key = { key: '∂', code: 'KeyD', altKey: true };
  assert.ok(matches('dictate', key));
  assert.ok(!matches('dictate', { ...key, altKey: false }));
  saveShortcuts({ ...defaults, dictate: 'Alt+Shift+D' });
  assert.ok(!matches('dictate', key));
  assert.ok(matches('dictate', { ...key, shiftKey: true }));
});
