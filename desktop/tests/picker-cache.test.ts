import assert from 'node:assert/strict';
import {test} from 'node:test';
import {pickerModels,pickerProviders,invalidatePicker} from '../src/api/pickerCache.ts';

const catalog={status:'available',models:[{id:'m',name:'Model'}]};

test('pickers share pending and completed reads until expiry',async t=>{
  t.mock.timers.enable({apis:['Date'],now:1000});
  let calls=0;
  const load=async()=>{calls++;return catalog};
  const first=pickerModels.read('host-a',load);
  assert.equal(pickerModels.read('host-a',load).request,first.request);
  await first.request;
  assert.equal(pickerModels.read('host-a',load).value,catalog);
  assert.equal(calls,1);
  await pickerModels.read('host-b',load).request;
  assert.equal(calls,2);
  t.mock.timers.tick(5*60_000);
  await pickerModels.read('host-a',load).request;
  assert.equal(calls,3);
});

test('failed and empty reads retry the next time the picker opens',async()=>{
  await assert.rejects(pickerModels.read('retry',async()=>{throw Error('offline')}).request);
  await pickerModels.read('retry',async()=>({...catalog,models:[]})).request;
  assert.equal(await pickerModels.read('retry',async()=>catalog).request,catalog);
});

test('updating a provider invalidates accounts and models even during a read',async()=>{
  const key='provider';
  await pickerProviders.read(key,async()=>[{id:key,name:'Old'}]).request;
  const pending=pickerModels.read(key,async()=>{throw Error('late error')});
  invalidatePicker('updateProvider');
  const next=pickerModels.read(key,async()=>catalog);
  await assert.rejects(pending.request);
  await next.request;
  assert.equal(pickerModels.read(key,async()=>catalog).value,catalog);
  const fresh=await pickerProviders.read(key,async()=>[{id:key,name:'New'}]).request;
  assert.equal(fresh[0].name,'New');
});
