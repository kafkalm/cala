const {test} = require('node:test');
const assert = require('node:assert/strict');
const {buildSync} = require('esbuild');
const {join} = require('node:path');

test('mobile session actions carry attachments and resume on the selected executor', async () => {
  const calls = [];
  const calaMobile = {
    paired: true, scope: 'test',
    async call(request) {
      calls.push(request);
      return {status: 204, mime: 'application/json'};
    },
  };
  const source = buildSync({
    entryPoints: [join(__dirname, '../src/api/host.ts')],
    bundle: true, platform: 'node', packages: 'external', write: false,
  }).outputFiles[0].text;
  const client = {exports: {}};
  new Function('module', 'require', 'window', source)(client, require, {calaMobile});

  const attachments = [{id: 'uploaded', name: 'review.txt'}];
  for (const action of ['reply', 'steer', 'resume']) {
    await client.exports.pairedHost(action, {id: 'task', hostId: 'peer', prompt: 'review', attachments});
    const request = calls.at(-1);
    assert.equal(request.op, 'request');
    assert.equal(request.path, '/v1/workspace/v2/hosts/peer/tasks/task/' + action);
    assert.equal(request.method, 'POST');
    assert.deepEqual(request.body.attachments, action === 'resume' ? undefined : attachments);
  }
});
