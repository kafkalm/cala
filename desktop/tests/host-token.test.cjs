const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const {hostToken} = require('../host-token.cjs');

test('resolve credentials for the local Core selected by the desktop', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'cala-host-token-'));
  t.after(() => fs.rm(root, {recursive:true, force:true}));
  const checkout = path.join(root,'checkout'), home = path.join(root,'home');
  const opts = {checkout, home, env:{}};
  for (const dir of [checkout,home]) await fs.mkdir(path.join(dir,'.cala'),{recursive:true});
  await fs.writeFile(path.join(checkout,'.cala','token'),'repo');
  let active = 'repo';
  const server = http.createServer((req,res) => {
    assert.equal(req.method,'GET');
    assert.equal(req.url,'/v1/agents');
    res.writeHead(req.headers.authorization === 'Bearer '+active ? 200 : 401).end();
  });
  await new Promise(resolve => server.listen(0,'127.0.0.1',resolve));
  t.after(() => new Promise(resolve => server.close(resolve)));
  const base = 'http://127.0.0.1:'+server.address().port;
  assert.equal(await hostToken(base,opts),'repo');
  await assert.rejects(hostToken('https://remote.example',opts),{code:'ENOENT'});
  await assert.rejects(hostToken(base,{...opts,checkout:null}),{code:'ENOENT'});
  await fs.writeFile(path.join(home,'.cala','token'),'home');
  assert.equal(await hostToken(base,opts),'repo');
  active = 'home';
  assert.equal(await hostToken(base,opts),'home');
  assert.equal(await hostToken(base,{...opts,env:{CALA_DATA_DIR:path.join(checkout,'.cala')}}),'repo');
  assert.equal(await hostToken(base,{...opts,env:{CALA_TOKEN:'override'}}),'override');
});
