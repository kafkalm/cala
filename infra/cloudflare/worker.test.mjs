import test from 'node:test';
import assert from 'node:assert/strict';
import worker from './worker.mjs';
import {CalaPair} from './pair.mjs';

test('worker serves only the invitation registry', async () => {
  const health = await worker.fetch(new Request('https://pair.example/v1/pair/health'), {});
  assert.deepEqual(await health.json(), {service:'Cala Pair'});
  for (const path of ['region', 'tunnel']) {
    const req = new Request('https://pair.example/v1/connect/'+path, {method:path === 'region' ? 'GET' : 'POST'});
    assert.equal((await worker.fetch(req, {})).status, 404);
  }
});

test('pair cleanup pages expired keys and preserves live invitations', async () => {
  const now=Math.floor(Date.now()/1000);
  const entries=new Map(Array.from({length:300}, (_,i)=>[String(i).padStart(3,'0'),{expires_at:now-1}]));
  entries.set('100',{expires_at:now+60});
  const storage={
    transaction:fn=>fn(storage),
    list:({limit,startAfter})=>new Map([...entries].filter(([key])=>!startAfter||key>startAfter).slice(0,limit)),
    delete:keys=>{assert.ok(keys.length<=128);for(const key of keys) entries.delete(key);},
    setAlarm:when=>assert.ok(when>now*1000)
  };
  await new CalaPair({storage}).alarm();
  assert.deepEqual([...entries.keys()],['100']);
});
