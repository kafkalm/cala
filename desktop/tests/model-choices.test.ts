import assert from 'node:assert/strict';
import {test} from 'node:test';
import {projectAgentChoice,topicAgentChoice} from '../src/shared/projects/project.ts';
import {availableWindow,customWindow,windowChoices,windowLabel,availableSpeeds,modelChoices,matchingOffers,switchModelSource,type SourceCatalog} from '../src/shared/settings/modelChoices.ts';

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

test('switch sources before choosing a model or without a matching catalog',()=>{
  const [,pro]=modelChoices([subscription,router],{});
  const defaults={provider_id:'router',model:undefined,reasoning_effort:undefined,service_tier:undefined};
  assert.deepEqual(switchModelSource('router'),defaults);
  assert.deepEqual(switchModelSource('router',pro,'high','priority'),defaults);
  assert.equal(switchModelSource('pool').provider_id,'pool');
});

test('a source switch keeps the matching model alias and supported options only',()=>{
  const [choice]=modelChoices([subscription,router],{});
  assert.deepEqual(switchModelSource('router',choice,'high','priority'),{
    provider_id:'router',model:'openai/gpt-x',reasoning_effort:'high',service_tier:undefined,
  });
  assert.deepEqual(switchModelSource('pool',choice,'xhigh'),{
    provider_id:'pool',model:'gpt-x',reasoning_effort:undefined,service_tier:undefined,
  });
});

test('speed and effort come from a single account, never the merged model or an API alias',()=>{
  const fast={id:'priority',name:'Fast'},ultra={id:'ultrafast',name:'Ultrafast'};
  const model={...subscription.models[0],service_tiers:[fast,ultra],accounts:[
    {id:'one',reasoning_efforts:['high'],service_tiers:[fast]},
    {id:'two',reasoning_efforts:['low'],service_tiers:[fast,ultra],default_service_tier:'priority'},
  ]};
  const [choice]=modelChoices([{...subscription,models:[model]},router],{});
  assert.deepEqual(availableSpeeds(model,'high').service_tiers,[fast]);
  assert.deepEqual(availableSpeeds(model,'low'),{service_tiers:[fast,ultra],default_service_tier:'priority'});
  assert.deepEqual(matchingOffers(choice,'high','ultrafast'),[]);
  assert.deepEqual(matchingOffers(choice,'low','ultrafast').map(o=>o.account),['two']);
  assert.deepEqual(matchingOffers(choice,'high','priority').map(o=>o.account),['one']);
  assert.deepEqual(matchingOffers(choice,'xhigh','priority'),[]);
});

test('new topics use the complete Agent default without copying it into project settings',()=>{
  const project={id:'p',name:'Project',default_agent:'codex',default_provider_id:'chatgpt-pool'};
  const agent_default={provider_id:'native-codex',model:'codex-model',reasoning_effort:'high',service_tier:'ultrafast'};
  const inherited={...project,agent_default};
  assert.deepEqual(topicAgentChoice(inherited),{agent:'codex',...agent_default});
  assert.deepEqual(projectAgentChoice(inherited),projectAgentChoice(project));
  const pinned={...project,default_model:'codex-model',default_service_tier:'default'};
  assert.deepEqual(topicAgentChoice(pinned),projectAgentChoice(pinned));
});

test('window presets use the model standard and the active account limits',()=>{
  const wide={raw:922000,auto_tokens:922000,standard:272000,percent:95};
  const small={raw:200000,auto_tokens:190000,standard:128000,percent:95};
  const model={id:'chat',name:'Chat',accounts:[
    {id:'first',context_options:small,reasoning_efforts:['low']},
    {id:'second',context_options:wide,reasoning_efforts:['high']},
  ]};
  assert.deepEqual(windowChoices(availableWindow(model,'high')),[128000,200000,272000,500000]);
  assert.deepEqual(windowChoices(availableWindow(model,'low')),[128000]);
  assert.equal(availableWindow(model)?.raw,200000);
  assert.equal(availableWindow(model)?.auto_tokens,undefined);
  assert.equal(availableWindow(subscription.models[0]),undefined);
  assert.deepEqual(windowChoices({...wide,standard:wide.raw}),[128000,200000,500000]);
  assert.deepEqual(windowChoices({...wide,raw:1050000}).map(windowLabel),['128k','200k','272k','500k','1M']);
  assert.deepEqual(windowChoices({...wide,raw:1000000,standard:500000}),[128000,200000,500000]);
  assert.deepEqual(windowChoices({...wide,raw:2000000,standard:1000000}),[128000,200000,500000,1000000]);
  assert.deepEqual(windowChoices(),[]);
  assert.equal(windowLabel(258400),'258.4k');
});

test('a custom window is a positive, strictly smaller raw token count',()=>{
  const opts={raw:922000,auto_tokens:922000,percent:95};
  assert.equal(customWindow('272',opts),272000);
  assert.equal(customWindow('201.506',opts),201506);
  assert.equal(customWindow('201,5',opts),201500);
  for(const value of ['', '0','0.001','-128','922','1250','5e1','1.0004','Infinity']){
    assert.equal(customWindow(value,opts),undefined);
  }
});
