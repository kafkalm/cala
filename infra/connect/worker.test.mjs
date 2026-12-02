import test from 'node:test';
import assert from 'node:assert/strict';
import worker from './worker.mjs';
import {createHash} from 'node:crypto';

test('recognize client country and reconcile one tunnel per authorized executor', async t => {
  const proof = '1'.repeat(64);
  const digest = createHash('sha256').update(proof).digest('hex');
  const env = {EXECUTOR_DIGESTS:digest, ACCOUNT_ID:'account', ZONE_ID:'zone', CF_TUNNEL_API_TOKEN:'operator'};
  const endpoint = 'https://cala.now/v1/connect/';
  const region = new Request(endpoint+'region');
  Object.defineProperty(region,'cf',{value:{country:'HK'}});
  assert.equal((await (await worker.fetch(region,env)).json()).country,'HK');
  assert.equal((await worker.fetch(new Request(endpoint+'tunnel',{method:'POST'}),env)).status,401);
  const tunnels = [], records = [];
  t.mock.method(globalThis,'fetch',async (input, init) => {
    assert.equal(init.headers.Authorization,'Bearer operator');
    const url = new URL(input);
    const body = init.body && JSON.parse(init.body);
    let result;
    if (url.pathname.endsWith('/cfd_tunnel')) {
      if (init.method === 'POST') { result = {id:'owned',name:body.name}; tunnels.push(result); }
      else result = tunnels;
    } else if (url.pathname.endsWith('/dns_records')) {
      if (init.method === 'POST') records.push(body);
      result = records;
    } else if (url.pathname.endsWith('/configurations')) {
      assert.deepEqual(body.config.ingress.map(r=>r.service),['http://127.0.0.1:4318','http_status:404']);
      assert.equal(body.config.ingress[0].path,'^/v1/pairing/channel$');
    } else if (url.pathname.endsWith('/token')) result='executor-only';
    else assert.fail(url.pathname);
    return Response.json({result});
  });
  for (let i=0;i<2;i++) {
    const req = new Request(endpoint+'tunnel',{method:'POST',headers:{Authorization:'Bearer '+proof},body:JSON.stringify({port:4318})});
    const response = await worker.fetch(req,env);
    assert.deepEqual(await response.json(),{token:'executor-only',hostname:'core-'+digest.slice(0,32)+'.cala.now'});
  }
  assert.equal(tunnels.length,1);
  assert.equal(records.length,1);
});
