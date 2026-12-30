const {test} = require('node:test');
const assert = require('node:assert/strict');
const {buildSync} = require('esbuild');
const {join} = require('node:path');

const source = buildSync({
  entryPoints: [join(__dirname, '../src/api/host.ts')],
  bundle: true, platform: 'node', packages: 'external', write: false,
}).outputFiles[0].text;
function loadHost(calaMobile) {
  const client = {exports: {}};
  new Function('module', 'require', 'window', 'localStorage', source)(client, require, {calaMobile}, {getItem: () => 'en'});
  return client.exports;
}

test('iOS scans, pairs and adds a second Core through the same native scope', async () => {
  const calls = [];
  const host = loadHost({
    paired: false, scope: '',
    async call(request) {
      calls.push(request);
      if (request.op === 'scanPairingCode') return '12345678';
      if (request.op === 'pastePairingLink') return 'cala://pair#invite';
      return {scope: 'phone'};
    },
  });
  assert.equal(host.connectedToCore(), false);
  await host.pairDevice(await host.scanPairingCode());
  assert.equal(host.connectedToCore(), true);
  assert.equal(host.pairedStorageScope(), 'phone');
  await host.pairDevice(await host.pastePairingLink());
  assert.equal(calls[0].op, 'scanPairingCode');
  assert.deepEqual(calls[1], {op: 'pair', invitation: '12345678', scope: ''});
  assert.deepEqual(calls[2], {op: 'pastePairingLink'});
  assert.deepEqual(calls[3], {op: 'addHost', invitation: 'cala://pair#invite', scope: 'phone'});
  assert.equal(host.canEditTopicSources('peer'), false);
});

test('an old request cannot revoke a new iOS pairing', async () => {
  const pending = Promise.withResolvers();
  const calaMobile = {paired: true, scope: 'one', call: () => pending.promise};
  const host = loadHost(calaMobile);
  const request = host.pairedHost('spaces');
  calaMobile.scope = 'two';
  pending.resolve({status: 401, mime: 'application/json', data: btoa('{}')});
  await assert.rejects(request, /Pairing changed/);
  assert.equal(host.connectedToCore(), true);
  assert.equal(host.pairedStorageScope(), 'two');
});

test('mobile session actions carry attachments and resume on the selected executor', async () => {
  const calls = [];
  const calaMobile = {
    paired: true, scope: 'test',
    async call(request) {
      calls.push(request);
      return {status: 204, mime: 'application/json'};
    },
  };
  const host = loadHost(calaMobile);
  const attachments = [{id: 'uploaded', name: 'review.txt'}];
  for (const action of ['reply', 'steer', 'resume']) {
    await host.pairedHost(action, {id: 'task', hostId: 'peer', prompt: 'review', attachments});
    const request = calls.at(-1);
    assert.equal(request.op, 'request');
    assert.equal(request.path, '/v1/workspace/v2/hosts/peer/tasks/task/' + action);
    assert.equal(request.method, 'POST');
    assert.deepEqual(request.body.attachments, action === 'resume' ? undefined : attachments);
  }
});

test('the WKWebView workspace API reads every authorized Core through the native bridge', async () => {
  const paths = [];
  const targets = ['first', 'second'].map(host_id => ({host_id, paired: true, available: true}));
  const calaMobile = {
    paired: true, scope: 'phone',
    async call({op, scope, path}) {
      assert.equal(op, 'request');
      assert.equal(scope, 'phone');
      paths.push(path);
      const body = path === '/v1/workspace/v2'
        ? {phone: true, host_id: '', default_host: 'first', targets}
        : [{id: 'personal'}, {id: path.includes('/first/') ? 'a' : 'b'}];
      return {status: 200, mime: 'application/json', data: btoa(JSON.stringify(body))};
    },
  };
  const window = {calaMobile};
  const code = buildSync({
    entryPoints: [join(__dirname, '../src/api/workspace.ts')],
    bundle: true, platform: 'node', packages: 'external', write: false,
  }).outputFiles[0].text;
  const storage = new Map();
  new Function('module', 'require', 'window', 'localStorage', code)({exports:{}}, require, window, {
    getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value),
  });
  assert.deepEqual(await window.calaSpaces('spaces'), [{id:'personal'}, {id:'a'}, {id:'b'}]);
  assert.deepEqual(paths, ['/v1/workspace/v2', '/v1/workspace/v2/hosts/first/spaces', '/v1/workspace/v2/hosts/second/spaces']);
});
