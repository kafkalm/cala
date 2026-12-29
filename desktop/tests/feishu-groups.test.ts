import test from 'node:test';
import assert from 'node:assert/strict';
import {groupOptions} from '../src/shared/projects/feishuGroups.ts';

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
