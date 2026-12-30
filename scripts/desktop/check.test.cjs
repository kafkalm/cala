// CLI contract only. No builds, Core processes or windows.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const path=require('node:path');
const {execFileSync}=require('node:child_process');
const {plan,capturePassed}=require('./check.cjs');

test('a passing case must open a GPUI window even when no screenshot is requested',()=>{
  const electron='scrollbars overlay=false thin=11';
  const gpui='scrollbars overlay=false mode=Always';
  assert.equal(capturePassed(0,['']),false);
  assert.equal(capturePassed(0,[electron,'PASS board progress']),false);
  assert.equal(capturePassed(0,[electron,gpui]),true);
  assert.equal(capturePassed(0,['scrollbars overlay=true mode=Auto']),true);
  assert.equal(capturePassed(0,[gpui,'ASSERT FAILED state']),false);
  assert.equal(capturePassed(1,[gpui]),false);
});

test('daily checks run explicit GPUI cases and keep their own output directory',()=>{
  const cases=['drafts/topic','drafts/answers','drafts/secret','drafts/scope','drafts/modes','drafts/held','creation/pending','creation/pendingRejected',
    'creation/rejected','creation/taskUpload','creation/raceUpload','creation/uploadRetry','creation/runRetry','creation/replaceFile','side','remote/restore','remote/reconnect'];
  const daily=plan(['--native',...cases],{},'darwin');
  assert.deepEqual(daily.selected,cases);
  assert.equal(daily.profile,'debug');
  assert.equal(daily.env.NATIVE_ONLY,'1');
  assert.equal(daily.env.CALA_TEST_AX,'1');
  assert.equal(daily.target,path.resolve(__dirname,'../../.cala/qa/native'));
  const input={CALA_TEST_OUTPUT:daily.target,PROFILE:'release',CALA_TEST_AX:'0'};
  const comparison=plan(['--compare','creation'],input,'darwin');
  const override=plan(['--native','board'],input,'darwin');
  assert.equal(override.target,path.join(comparison.target,'native'));
  assert.equal(override.env.CALA_TEST_OUTPUT,override.target);
  assert.equal(override.env.PROFILE,'release');
  assert.equal(override.env.CALA_TEST_AX,'0');
  assert.equal(comparison.env.NATIVE_ONLY,undefined);
  assert.ok(comparison.selected.includes('creation/fork'));
  assert.equal(plan(['--compare'],{}).profile,'release');
  assert.deepEqual(plan(cases,{},'darwin'),daily);
  assert.throws(()=>plan([],{}),/explicit cases/);
  assert.throws(()=>plan(['--native','--compare','side'],{}),/mutually exclusive/);
});

test('native checks reject implicit suites, invalid cases and reference workflows',()=>{
  for(const args of [[],['drafts'],['unknown'],['side','--reference'],['scrollbar']]){
    assert.throws(()=>plan(['--native',...args],{}),/explicit|Unknown case|Electron/);
  }
  for(const key of ['REFERENCE','REFERENCE_ONLY','CALA_TEST_BASELINE']){
    assert.throws(()=>plan(['--native','side'],{[key]:'1'}),/Electron/);
  }
  const {env}=plan(['--compare','board'],{REFERENCE:'1',REFERENCE_ONLY:'1',NATIVE_ONLY:'1'});
  for(const key of ['REFERENCE','REFERENCE_ONLY','NATIVE_ONLY'])assert.equal(env[key],undefined);
});

test('post-baseline message cases run only on the native macOS driver',()=>{
  const cases=['fork-turn/case','forward/draft','forward/send','forward/create','forward/excerpt',
    'forward/start','forward/queue','forward/upload','forward-list/many'];
  assert.deepEqual(plan(cases,{},'darwin').selected,cases);
  assert.throws(()=>plan(['forward/send'],{},'linux'),/requires macOS/);
  assert.throws(()=>plan(['--compare','forward/send'],{},'darwin'),/Unknown case/);
  assert.ok(!plan(['--compare'],{},'darwin').selected.some(c=>cases.includes(c)));
});

test('Linux lists and accepts only native cases with portable input and state checks',()=>{
  const {selected,env}=plan(['--native','--list'],{},'linux');
  assert.equal(env.CALA_TEST_AX,undefined);
  for(const id of ['drafts/topic','drafts/scope','creation/pending','creation/runRetry',
    'creation/replaceFile','side','remote/restore','remote/reconnect'])assert.ok(selected.includes(id),id);
  assert.deepEqual(plan(['--native',...selected],{},'linux').selected,selected);
  assert.throws(()=>plan(['--native','creation'],{},'linux'),/explicit case.*creation\/pending/);
});

test('Linux rejects AppKit and screenshot cases before launch without filtering comparisons',()=>{
  const cases=['setup','board','drafts/answers','drafts/secret','drafts/modes','drafts/held',
    'creation/fork','race/recall','preferences/lifecycle','preferences/access','remote/retry'];
  for(const id of cases){
    assert.throws(()=>plan(['--native','side',id],{},'linux'),/macOS/);
    assert.throws(()=>plan(['--native','--list',id],{},'linux'),/macOS/);
  }
  assert.deepEqual(plan(['--native',...cases],{},'darwin').selected,cases);
  assert.deepEqual(plan(['--compare',...cases],{},'linux').selected,cases);
});

test('list selected cases without loading the formal baseline or either app',()=>{
  const cases=['drafts/topic','creation/pending','side'];
  const list=execFileSync(process.execPath,[require.resolve('./check.cjs'),'--native','--list',...cases],
    {encoding:'utf8',env:{}});
  assert.deepEqual(list.trim().split('\n'),cases);
});

test('native helpers load without browser modules and reject accidental Electron launches',async()=>{
  const {electron}=require('./electron.cjs');
  const previous=process.env.NATIVE_ONLY;
  try{
    process.env.NATIVE_ONLY='1';
    await assert.rejects(electron({}),/requires Electron/);
    assert.ok(!Object.keys(require.cache).some(file=>file.includes('/playwright-core/')||file.includes('/node_modules/electron/')));
  }finally{
    if(previous===undefined)delete process.env.NATIVE_ONLY;
    else process.env.NATIVE_ONLY=previous;
  }
});
