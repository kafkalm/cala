import assert from 'node:assert/strict';
import {test} from 'node:test';
import {modelChoices,matchingOffers,type SourceCatalog} from '../src/shared/settings/modelChoices.ts';

const subscription:SourceCatalog={
  id:'pool',name:'ChatGPT',api:false,models:[
    {id:'gpt-x',name:'GPT-X',is_default:true,reasoning_efforts:['low','high'],accounts:[
      {id:'one',reasoning_efforts:['low']},{id:'two',reasoning_efforts:['high']},
    ]},
    {id:'pro',name:'Pro',accounts:[{id:'two',reasoning_efforts:[]}]},
  ],
};
const router:SourceCatalog={
  id:'router',name:'Router',api:true,models:[
    {id:'openai/gpt-x',match_id:'gpt-x',name:'GPT-X',reasoning_efforts:['high','xhigh']},
    {id:'other/gpt-x',name:'GPT-X',reasoning_efforts:[]},
  ],
};

test('merge by model identity, keep actual provider IDs and each account’s levels',()=>{
  const all=modelChoices([subscription,router],{one:'Personal',two:'Work'});
  assert.deepEqual(all.map(m=>m.id),['gpt-x','pro','other/gpt-x']);
  assert.deepEqual(all[0].levels,['low','high','xhigh']);
  assert.deepEqual(matchingOffers(all[0],'low').map(o=>o.name),['Personal']);
  assert.deepEqual(matchingOffers(all[0],'high').map(o=>o.name),['Work','Router']);
  assert.deepEqual(matchingOffers(all[0],'xhigh').map(o=>o.model),['openai/gpt-x']);
  assert.deepEqual(matchingOffers(all[1]).map(o=>o.account),['two']);
  assert.deepEqual(matchingOffers(all[1],'high'),[]);
  assert.deepEqual(matchingOffers(undefined),[]);
});

test('one unavailable subscription does not hide API-only models',()=>{
  assert.equal(modelChoices([router],{}).length,2);
  assert.deepEqual(modelChoices([],{}),[]);
});
