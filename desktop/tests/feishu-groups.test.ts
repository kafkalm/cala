import test from 'node:test';
import assert from 'node:assert/strict';
import {groupOptions, saveGroups, toggleGroups} from '../src/shared/projects/feishuGroups.ts';

const groups=[
  {target:'oc_a',name:'发布群'},
  {target:'oc_b',name:'Cala Design'},
  {target:'oc_c',name:'发布群'},
];

test('project groups lead, matching names stay distinct, existing bindings are omitted',()=>{
  assert.deepEqual(groupOptions(groups,'',['oc_c'],[]).map(g=>g.target),['oc_c','oc_a','oc_b']);
  const result=groupOptions(groups,'发布',[],['oc_a']);
  assert.equal(result.length,1);
  assert.equal(result[0].target,'oc_c');
  assert.equal(result[0].duplicate,true);
  assert.deepEqual(groupOptions(groups,'不存在',[],[]),[]);
});

test('name and ID searches find the last item in a large list',()=>{
  const many=Array.from({length:2000},(_,i)=>({target:'oc_'+i,name:'Cala – Team '+i}));
  for(const q of [' TEAM 1999 ','oc_1999']) {
    assert.deepEqual(groupOptions(many,q,[],[]).map(g=>g.target),['oc_1999']);
  }
});

test('multiple searches and duplicate names keep independent selections by chat ID',()=>{
  let selected=toggleGroups([],groupOptions(groups,'发布',[],[]).slice(0,1));
  selected=toggleGroups(selected,groupOptions(groups,'Design',[],[]));
  selected=toggleGroups(selected,groupOptions(groups,'发布',[],[]));
  assert.deepEqual(selected.map(g=>g.target),['oc_a','oc_b','oc_c']);
  assert.deepEqual(toggleGroups(selected,[{target:'oc_a',name:'renamed'}]).map(g=>g.target),['oc_b','oc_c']);
});

test('toggle all project groups keeps other groups and allows individual changes',()=>{
  const projects=[groups[0],groups[2]];
  const selected=toggleGroups([groups[0],groups[1]],projects);
  assert.deepEqual(selected,groups);
  assert.deepEqual(toggleGroups(selected,[groups[0]]),groups.slice(1));
  assert.deepEqual(toggleGroups(selected,projects),[groups[1]]);
});

test('a failed binding leaves only that group selected for retry and later writes still run',async()=>{
  const calls:string[]=[];
  const failure=new Error('offline');
  const result=await saveGroups(groups,async target=>{
    calls.push(target);
    if(target==='oc_b')throw failure;
  });
  assert.equal(result.error,failure);
  assert.deepEqual(result.saved,[groups[0],groups[2]]);
  assert.deepEqual(result.failed,[groups[1]]);
  const retry=await saveGroups(result.failed,async target=>calls.push(target));
  assert.deepEqual(retry.failed,[]);
  assert.deepEqual(calls,['oc_a','oc_b','oc_c','oc_b']);
});
