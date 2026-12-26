const {test}=require('node:test');const assert=require('node:assert/strict');
require('../src/i18n/catalog.cjs').selectLocale('zh-CN');
const {remoteOperation}=require('../remote-operation.cjs');
test('lost response resolves from server receipt without replay',async()=>{
 const calls=[];const api=async(path,method,payload,key)=>{calls.push({path,method,key});if(method==='POST')throw Object.assign(Error('lost'),{status:502});return {state:'finished',status:200,result:{id:'created'}}};
 assert.deepEqual(await remoteOperation(api,{target:'/v1/hosts/a/topics/start',method:'POST',payload:{title:'x'},hostId:'a'}),{id:'created'});assert.equal(calls.filter(c=>c.method==='POST').length,1);assert.ok(calls[1].path.endsWith(calls[0].key));
});
test('manual retry after uncertain receipt retains operation key',async()=>{
 const keys=[];let round=0;const api=async(path,method,payload,key)=>{if(method==='POST'){keys.push(key);if(round++)return {ok:true};throw Error('lost')}return {state:'delivery_unknown'}};
 const input={target:'/v1/hosts/b/tasks/t/reply',method:'POST',payload:{prompt:'x'},hostId:'b'};
 await assert.rejects(remoteOperation(api,input),/执行结果待确认/);await remoteOperation(api,input);assert.equal(keys[0],keys[1]);
});

test('accepted pending or unknown delivery retains the original operation key',async()=>{
 for(const state of ['pending','delivery_unknown']){
  const keys=[];const api=async(path,method,payload,id)=>{
   if(method==='POST'){keys.push(id);return keys.length===1?{operation_id:id,state}:{ok:true}}
   return {state};
  };
  const input={target:'/v1/hosts/b/tasks/t/reply',method:'POST',payload:{prompt:state},hostId:'b'};
  await assert.rejects(remoteOperation(api,input),/执行结果待确认/);
  assert.deepEqual(await remoteOperation(api,input),{ok:true});assert.equal(keys[0],keys[1]);
 }
});

test('local session delivery confirms pending and lost replies without replay',async()=>{
 for(const action of ['reply','steer']){
  const calls=[];
  const key=crypto.randomUUID();
  const api=async(path,method,payload,id)=>{
   calls.push(path);
   if(method==='POST'){
    assert.equal(id,key);
    if(action==='steer')throw Error('lost');
    return {operation_id:key,state:'pending'};
   }
   return {state:'finished',status:200,result:{start:42}};
  };
  const target='/v1/tasks/t/'+action;
  assert.deepEqual(await remoteOperation(api,{target,method:'POST',payload:{prompt:'x'},key}),{start:42});
  assert.deepEqual(calls,[target,'/v1/operations/'+key]);
 }
});
test('ambiguous local delivery and unavailable receipts stay unconfirmed',async()=>{
 const key=crypto.randomUUID();
 for(const state of ['pending','delivery_unknown','unreachable']){
  const api=async(path,method)=>{
   if(method==='POST')return {operation_id:key,state:'pending'};
   if(state==='unreachable')throw Object.assign(Error('HTTP 403'),{status:403});
   return {state};
  };
  await assert.rejects(remoteOperation(api,{target:'/v1/tasks/t/reply',method:'POST',key}),/执行结果待确认/);
 }
});
test('automatic file probes use existing_only while explicit reads can restore',()=>{
 const {operations}=require('../workspace-routes.cjs');
 for(const op of ['sessionFiles','sessionFile','sessionChanges']){
  const input={id:'t',path:'a b'};
  assert.doesNotMatch(operations[op](input)[0],/existing_only/);
  assert.match(operations[op]({...input,existing_only:true})[0],/[?&]existing_only=true/);
 }
});
