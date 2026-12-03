const { test, mock } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const fs = require('node:fs');
const vm = require('node:vm');

test('mobile Session actions carry attachments and resume on the selected executor', async () => {
  const handlers = new Map();
  const desktop = path.resolve(__dirname, '..');
  const electron = {
    Menu: { getApplicationMenu: () => ({ append() {} }), setApplicationMenu() {} },
    MenuItem: class {},
    ipcMain: { handle: (name, fn) => handlers.set(name, fn) },
  };
  const fetch = mock.fn(async () => Response.json({}));
  const sandbox = {
    module: { exports: {} }, __dirname: desktop, fetch, AbortSignal, process: { env: {} },
    require: id => {
      if (id === 'electron') return electron;
      if (id === './host-token.cjs') return { hostToken: async () => 'fixture' };
      return id.startsWith('.') ? require(path.join(desktop, id)) : require(id);
    },
  };
  vm.runInNewContext(fs.readFileSync(path.join(desktop, 'feishu-menu.cjs'), 'utf8'), sandbox);
  sandbox.module.exports.installFeishuMenu();
  const frame = { url: pathToFileURL(path.resolve(desktop, '../docs/design/workspace/preview.html')).href };
  const event = { senderFrame: frame, sender: { mainFrame: frame } };
  const attachments = [{ id: 'uploaded', name: 'review.txt' }];
  for (const action of ['reply', 'steer', 'resume']) {
    await handlers.get('cala:spaces')(event, action, { id: 'task', hostId: 'peer', prompt: 'review', attachments });
    const [url, options] = fetch.mock.calls.at(-1).arguments;
    assert.equal(new URL(url).pathname, '/v1/hosts/peer/tasks/task/' + action);
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body).attachments, action === 'resume' ? undefined : attachments);
  }
});
