const {test}=require('node:test');
const assert=require('node:assert/strict');
const esbuild=require('esbuild');
const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/shared/topics/raceDraft.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};
new Function('module','exports',code)(loaded,loaded.exports);
const {entriesFor,entryLabel,taskHeading,raceDefaults}=loaded.exports;

test('race labels match Core from A through T and beyond Z',()=>{
  assert.deepEqual([0,9,19,25,26,51,52,701,702].map(entryLabel),['A','J','T','Z','AA','AZ','BA','ZZ','AAA']);
});

test('changing the second commander preserves both teams’ worker selections',()=>{
  const worker={agent:'codex',model:'custom',permission_mode:'ask_for_approval'};
  const commander={agent:'claude'};
  const [a,b]=entriesFor(worker,commander,['claude','codex']);
  assert.deepEqual(a,{agent:commander,worker});
  assert.deepEqual(b,{agent:{agent:'codex'},worker});
  const solo=entriesFor(worker,null,['codex']);
  assert.deepEqual(solo[1].agent,worker);
});

test('the last adopted main result determines the next mode and agent on the same executor',()=>{
  const tasks=[
    {id:'["host","lead"]',orchestrate:true,session:{agent:'claude'},worker_config:{agent:'codex',model:'worker'}},
    {id:'["host","solo"]',session:{agent:'codex',effective_config:{agent:'pi',model:'chosen',provider_id:'account-2'}}},
  ];
  const races=[{kind:'team',decision:'lead'},{kind:'individual',decision:'solo'},
    {kind:'worker',commander:'lead',decision:'child'},{kind:'team',decision:'original'}];
  const next=raceDefaults(tasks,races,true);
  assert.equal(next.orchestrate,false);
  assert.equal(next.agent.agent,'pi');
  assert.equal(next.agent.provider_id,'account-2');
  const team=raceDefaults(tasks,races.slice(0,1),false);
  assert.equal(team.orchestrate,true);
  assert.equal(team.lead.agent,'claude');
  assert.equal(team.agent.model,'worker');
  assert.equal(raceDefaults(tasks,races,true,'lead').agent.model,'worker');
});

test('round names reflect the request while distinct ordinary task titles survive',()=>{
  assert.equal(taskHeading({title:'A · Deploy',prompt:'Check permissions\nDetails'},0),'Check permissions');
  const topic={title:'Deploy',entry_task_id:'first'};
  assert.equal(taskHeading({id:'first',title:'Deploy',prompt_heading:'检查部署 🔎'},undefined,topic),'检查部署 🔎');
  assert.equal(taskHeading({title:'A · Deploy',prompt_heading:'Cala attachment: photo.png'},0),'Deploy');
  assert.equal(taskHeading({id:'first',title:'Deploy',prompt:'Prepare accounts'},undefined,topic),'Prepare accounts');
  assert.equal(taskHeading({id:'second',title:'Deploy',prompt:'Different prompt'},undefined,topic),'Deploy');
  assert.equal(taskHeading({id:'first',title:'Review',prompt:'Details'},undefined,topic),'Review');
  assert.equal(taskHeading({title:'AA · Earlier'},26),'Earlier');
});
