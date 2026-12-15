import assert from 'node:assert/strict';
import {test} from 'node:test';
import {AutoSave} from '../src/ui/autoSave.ts';

test('typing coalesces, undo before a flush cancels, and blur does not send twice',async()=>{
  const writes:string[]=[];
  const save=new AutoSave('a',async value=>{writes.push(value)},5);
  save.change('b');save.change('a');
  await save.flush();
  assert.deepEqual(writes,[]);
  save.change('c');save.change('d');
  await new Promise(resolve=>setTimeout(resolve,20));
  await save.flush();
  assert.deepEqual(writes,['d']);
  assert.equal(save.snapshot().status,'saved');
});

test('undo during a slow save writes against the acknowledged version',async()=>{
  const writes:string[][]=[];
  let finish!:()=>void;
  const gate=new Promise<void>(resolve=>{finish=resolve});
  const save=new AutoSave('a',async(value,expected)=>{writes.push([value,expected]);await gate});
  save.change('b');
  const pending=save.flush();
  save.change('c');save.change('a');
  assert.equal(save.flush(),pending);
  assert.deepEqual(writes,[['b','a']]);
  finish();
  await pending;
  assert.deepEqual(writes,[['b','a'],['a','b']]);
  assert.equal(save.snapshot().value,'a');
});

test('a conflict preserves the draft and original until explicit retry',async()=>{
  const writes:string[][]=[];
  const save=new AutoSave('base',async(value,expected)=>{
    writes.push([value,expected]);
    if(writes.length===1)throw new Error('file_changed');
  });
  save.change('draft');
  await save.flush();
  await save.flush();
  assert.equal(save.snapshot().status,'error');
  assert.equal(save.snapshot().value,'draft');
  assert.equal(writes.length,1);
  await save.flush(true);
  assert.deepEqual(writes,[['draft','base'],['draft','base']]);
  assert.equal(save.snapshot().status,'saved');
});
