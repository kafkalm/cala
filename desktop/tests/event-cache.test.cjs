const { test } = require('node:test');
const assert = require('node:assert/strict');
const { buildSync } = require('esbuild');
const path = require('node:path');

const code = buildSync({
  entryPoints: [path.join(__dirname, '../src/api/offline.ts')],
  bundle: true, platform: 'node', format: 'cjs', write: false,
}).outputFiles[0].text;
const loaded = { exports: {} };
new Function('module', 'exports', 'window', 'navigator', 'require', code)(loaded, loaded.exports, {calaMobile: {scope: ''}}, {language: 'en'}, require);
const { sessionHistory } = loaded.exports;
const event = (id, task_id = 'a') => ({ id, task_id, kind: 'file.opened', payload: {path: 'report.pdf'} });

test('opening an uncached session reads just its tail and follows its own cursor', async () => {
  const calls = [];
  let shown, older;
  const history = sessionHistory('a', async (op, query) => {
    assert.equal(op, 'events');
    assert.equal(query.task_id, 'a');
    calls.push(query);
    const rows = query.tail ? Array.from({length:100}, (_,i) => event(99901+i))
      : query.before ? [event(99900)] : [event(100001)];
    return {events:rows, task_id:'a', next_cursor:rows.at(-1).id};
  }, rows => { shown = rows; }, () => true, value => { older = value; });
  await history.hydrate();
  await history.refresh();
  assert.deepEqual(calls,[{task_id:'a',tail:true}]);
  assert.equal(shown.length,100);
  assert.equal(shown[0].payload.path,'report.pdf');
  assert.equal(older,true);
  await Promise.all([history.earlier(),history.earlier()]);
  assert.equal(older,false);
  await history.refresh();
  assert.deepEqual(calls.slice(1),[{task_id:'a',before:99901},{task_id:'a',after:100000}]);
  assert.equal(shown.length,102);
  assert.deepEqual([shown[0].id,shown.at(-1).id],[99900,100001]);
});

test('failed reads retain their cursor and reset restarts at the tail', async () => {
  const calls=[];
  let shown;
  const history=sessionHistory('a',async (_,query)=>{
    calls.push(query);
    if(calls.length===2) throw Error('offline');
    if(calls.length===3)return {task_id:'a',events:[],reset:true,next_cursor:100};
    const id=calls.length===1?100:1;
    return {task_id:'a',events:[event(id)],next_cursor:id};
  },rows=>{shown=rows},()=>true);
  await history.refresh();
  await assert.rejects(history.refresh(),/offline/);
  assert.equal(shown[0].id,100);
  await history.refresh();
  assert.deepEqual(calls[1],calls[2]);
  assert.deepEqual(calls[3],{task_id:'a',tail:true});
  assert.deepEqual(shown,[event(1)]);
});

test('a late response cannot replace the newly selected task or leak events across executors',async()=>{
  const old=Promise.withResolvers();
  let active=true, shown;
  const a=sessionHistory('a',()=>old.promise,()=>assert.fail('stale session'),()=>active);
  const pending=a.refresh();
  active=false;
  const b=sessionHistory('b',async()=>({task_id:'b',events:[event(2,'b'),event(3)],next_cursor:3}),rows=>{shown=rows},()=>true);
  await b.refresh();
  old.resolve({task_id:'a',events:[event(1)],next_cursor:1});
  await pending;
  assert.deepEqual(shown,[event(2,'b')]);
});

test('an approval snapshot is only requested on the leading page of a poll', async () => {
  const calls = [], approvals = [];
  const history = sessionHistory('a', async (_, query) => {
    calls.push(query);
    const rows = query.tail ? [event(1)] : query.after === 1
      ? Array.from({length:100}, (_,i) => event(2+i)) : [event(102)];
    return {task_id:'a', events:rows, next_cursor:rows.at(-1).id, requests:[{id:query.after || 0}]};
  }, ()=>{}, ()=>true);
  await history.refresh(rows=>approvals.push(rows));
  await history.refresh(rows=>approvals.push(rows));
  assert.deepEqual(calls, [
    {task_id:'a', tail:true, requests:true},
    {task_id:'a', after:1, requests:true},
    {task_id:'a', after:101},
  ]);
  assert.deepEqual(approvals,[[{id:0}],[{id:1}]]);
});

test('reset invalidates older-page and detail requests already in flight', async () => {
  const earlier = Promise.withResolvers(), detail = Promise.withResolvers();
  let loaded = false, shown, older;
  const history = sessionHistory('a', async (_, query) => {
    if (query.before) return earlier.promise;
    if (query.after === 119) return detail.promise;
    if (query.after) return {task_id:'a', events:[], next_cursor:query.after, reset:true};
    const events = loaded ? [event(1)] : Array.from({length:100},(_,i)=>event(101+i));
    loaded = true;
    return {task_id:'a', events, next_cursor:events.at(-1).id};
  }, rows=>{shown=rows}, ()=>true, value=>{older=value});
  await history.refresh();
  const pending = Promise.all([history.earlier(), history.detail(120)]);
  await history.refresh();
  earlier.resolve({task_id:'a', events:[event(100)], next_cursor:100});
  detail.resolve({task_id:'a', events:[event(120)], next_cursor:120});
  await pending;
  assert.deepEqual(shown,[event(1)]);
  assert.equal(older,false);
});

test('an old search hit appears with its surrounding history in one render', async () => {
  const renders = [];
  let later;
  const history = sessionHistory('a', async (_, query) => {
    const events = query.tail ? [event(500)] : query.before === 151
      ? [event(149), event(150)] : [event(151)];
    return {task_id:'a', events, next_cursor:events.at(-1).id};
  }, rows => renders.push(rows.map(row => row.id)), () => true, undefined, 150, value => { later = value; });
  await history.refresh();
  assert.deepEqual(renders, [[149, 150, 151]]);
  assert.equal(later, true);
});
