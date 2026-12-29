// Model and permission changes go through the actual session endpoints.
const assert=require('node:assert/strict');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const board=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
async function failedModel(c){
  const {api,until}=c,b=await board(c);
  const t=b.topics.find(t=>t.title.startsWith("排查重复"));
  const task=await api('tasks',{topic_id:t.id,title:'无效模型',prompt:'核对配置',agent:'codex',model:'fixture-handler'});
  const route='tasks/'+task.id;
  await api(route+'/run',{});
  await until(async()=> (await api('snapshot')).tasks.find(t=>t.id===task.id)?.status==='failed');
  return {task,b};
}
async function retry(c){
  const {task,b}=await failedModel(c);
  const {api}=c;
  await native(c,"wait=680 wait=1750 click=61,355 move=5,3 wait=420 failure-board click=382,301 move=5,3 wait=750 failure-session expect=status:failed,config_model:fixture-handler,config_ready:true click=1062,820 move=4,2 wait=760 failure-menu click=1057,472 move=5,3 wait=800 expect=config_model:fixture-worker,config_pending:true,config_error:false key=escape wait=280 failure-ready tap=重试 move=5,3 until=status:completed,error:false,answered_turn:true wait=820 failure-retried".split(" "));
  const after=(await board(c)).tasks.find(t=>t.id===task.id);
  assert.equal(after.status,'completed');
  assert.equal(after.session.model,'fixture-worker');
  assert.equal((await api('snapshot')).tasks.length,b.tasks.length+1);
  console.log('Same task completed after correcting the model in the failed session.');
}
async function keys(c){
  const task=(await board(c)).tasks.find(t=>t.title==='核对退款金额');
  await native(c,('wait=680 wait=1750 click=65,354 wait=360 click=1150,302 wait=870 until=config_ready:true click=1078,822 move=5,3 wait=780 expect=config:true '+
    'marked=fix wait=240 expect-mark=3 move=1323,437 wait=540 expect-mark=3 expect=effort_menu:false move=8,8 commit=fix wait=310 expect-mark=0 '+
    'key=left key=right wait=245 expect=effort_menu:false key=down until=picker_index:0 key=up wait=230 marked=ture wait=310 expect-mark=4 commit=ture wait=300 '+
    'key=down key=right until=effort_menu:true key=down key=down wait=180 expect=picker_index:1 key=left wait=290 expect=effort_menu:false '+
    'key=cmd-a text=lead wait=290 key=down key=right until=effort_menu:true key=end key=up wait=180 expect=picker_index:3 key=enter '+
    'until=config_saving:false,config_model:fixture-lead,config_level:high key=escape wait=350 expect=config:false,error:false').split(' '));
  const config=await c.api('tasks/'+task.id+'/session/config');
  assert.equal(config.selected.model,'fixture-lead');
  assert.equal(config.selected.reasoning_effort,'high');
  console.log('Composition, model and effort keyboard navigation, focus return and Core update OK.');
}
async function change(c){
  const task=(await board(c)).tasks.find(t=>t.title==='核对退款金额');
  await native(c,'wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 expect=config_ready:true,config_access:approve_for_me,config_fallback:false click=1078,822 move=5,3 wait=780 expect=config:true session-config move=1323,437 wait=670 config-effort move=1048,620 wait=330 click=1087,586 move=5,3 wait=890 config-ask expect=config_access:ask_for_approval,config_pending:true click=1380,707 move=5,3 wait=850 config-auto expect=config_fallback:true click=1265,347 move=5,3 wait=450 config-accounts key=escape wait=320 move=1063,436 wait=395 click=866,578 move=5,3 wait=860 config-applied expect=config_model:fixture-lead,config_level:high,error:false,config_error:false key=escape wait=420 config-small'.split(' '));
  const config=await c.api('tasks/'+task.id+'/session/config');
  assert.equal(config.selected.model,'fixture-lead');
  assert.equal(config.selected.reasoning_effort,'high');
  assert.equal(config.selected.permission_mode,'ask_for_approval');
  assert.equal((await board(c)).tasks.find(t=>t.id===task.id).session.auto_switch,true);
  await native(c,('wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 expect=config_access:ask_for_approval,config_level:high,config_fallback:true').split(" "),null,null);
  console.log('Permission, fallback, model, effort confirmed by Core and persisted across relaunch.');
}
async function tiers(c){
  const extended=process.env.CALA_TEST_DESKTOP_TIERS==='extended';
  const task=(await board(c)).tasks.find(t=>t.title==='核对退款金额');
  const route='tasks/'+task.id+'/session/config';
  const marks=extended?'tap=速度 wait=280 tier-drop tap=Flex until=config_tier:flex move=5,3 wait=330 tier-flex probe=flex':
    'tap=Fast until=config_tier:priority move=5,3 wait=350 tier-fast probe=priority tap=Ultrafast until=config_tier:ultrafast move=5,3 wait=330 tier-ultra probe=ultrafast tap=标准 until=config_tier:default move=5,3 wait=320 tier-standard probe=default click=1117,332 text=zzzz-no-hit wait=360 tier-miss key=cmd-a key=backspace wait=240 tap=Fast until=config_tier:priority';
  const start='wait=600 wait=1600 click=65,354 wait=340 click=1150,302 wait=790 until=config_ready:true click=1078,822 wait=740';
  const run=start+' move=1201,471 wait=490 tier-effort tap=高 until=config_level:high,config_model:fixture-worker move=5,3 wait=390 tier-select '+marks+
    ' tap=fixture-lead wait=330 tap=高 until=config_model:fixture-lead,config_level:high,config_saving:false move=5,3 wait=420 tier-reset';
  const inputs=extended?run.replace(/\btier-(select|effort|reset)\b/g,'tier-extended-$1'):run;
  await native(c,inputs.split(' '),async tier=>assert.equal((await c.api(route)).selected.service_tier,tier));
  const {selected}=await c.api(route);
  assert.equal(selected.model,'fixture-lead');
  assert.equal(selected.reasoning_effort,'high');
  assert.ok(!selected.service_tier);
  console.log('Core verified '+(extended?'extended':'three-way')+' tier choice and reset on incompatible model.');
}
async function reviewer(c){
  const project=(await board(c)).projects.find(p=>p.name==='Checkout').id;
  const draft=()=>Object.values(JSON.parse(require('node:fs').readFileSync(
    require('node:path').join(c.env.CALA_DATA_DIR,'desktop.json'),'utf8')).creations)[0];
  const prompt='核对分页导出';
  const before=(await board(c)).tasks.length;
  await native(c,[
    'until=connected:true,scoped:true','key=cmd-n','until=form_kind:Topic','text='+prompt,
    'until=submit:true','tap=竞赛','until=roster:2,racing:true','tap=先讨论验收',
    'button=发送','until=busy:false,error:false','tap=编辑','tap=验收',
    'until=race_picker:4,roster:2','button=fixture-worker','discussion-reviewer',
    'tap=fixture-worker','move=5,3','wait=350','key=escape','until=config:false,roster:2',
    'key=cmd-enter','button=发送','until=busy:false,error:false','key=escape','until=form:false',
  ],null,{project});
  const saved=draft();
  assert.equal(saved.discussion.agent.model,'fixture-worker');
  assert.equal(saved.discussion.context.agent.model,'fixture-worker');
  assert.equal(saved.discussion.history.length,1);
  assert.equal(saved.choices.length,4);
  assert(saved.choices.every(choice=>choice.model!=='fixture-worker'));
  await native(c,[
    'until=connected:true,scoped:true','key=cmd-n','until=racing:true,roster:2','button=继续讨论',
    'tap=继续讨论','button=发送','tap=编辑','tap=关闭验收','button=开始竞赛','key=escape','until=form:false',
  ],null,null);
  assert.equal((await board(c)).tasks.length,before);
}
async function wide(c){
  await native(c,"wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350 click=1400,85 move=5,3 wait=650 config-wide click=622,818 move=5,3 wait=820 config-popup expect=config:true text=worker wait=220 key=down key=enter wait=610 expect=config_model:fixture-worker key=escape wait=360 expect=config:false,error:false".split(' '));
  console.log('Wide control and keyboard model selection OK.');
}
async function tierPicker({page, shot, tap, checkout}, extended) {
  await checkout();
  await tap(1078, 822);
  const prefix=extended?'tier-extended-':'tier-';
  const select=async (model, expanded=false)=>{
    await page.bringToFront();
    await page.locator('.agent-model-option').filter({hasText:model}).hover();
    const effort=page.locator('.agent-effort-menu');
    await effort.waitFor();
    if(expanded) await shot(prefix+'effort',true);
    await effort.getByText('高',{exact:true}).first().click();
  };
  await select('fixture-worker',true);
  await shot(prefix+'select');
  if(extended){
    await page.locator('.model-speed .agent-picker-trigger').click();
    await shot('tier-drop');
    await page.getByRole('menuitemradio').filter({hasText:'Flex'}).first().click();
    await shot('tier-flex');
  }else{
    const speed=name=>page.locator('.speed-option').filter({hasText:new RegExp('^'+name+'$')}).click();
    for(const [label,frame] of [['Fast','fast'],['Ultrafast','ultra'],['标准','standard']]){
      await speed(label);
      await shot('tier-'+frame);
    }
    const search=page.locator('.agent-model-search input');
    await search.fill('zzzz-no-hit');
    await shot('tier-miss');
    await search.fill('');
    await speed('Fast');
  }
  await select('fixture-lead');
  await shot(prefix+'reset');
}
module.exports={
  tier:{env:{CALA_TEST_DESKTOP_TIERS:'tiers'},run:c=>tierPicker(c,false)},
  extendedTier:{env:{CALA_TEST_DESKTOP_TIERS:'extended'},run:c=>tierPicker(c,true)},
  retryModel:{
    seed:failedModel,
    run:async({ctx,page,tap,esc,shot})=>{
      await tap(61,355);
      await shot('failure-board');
      await tap(382,301);
      await shot('failure-session');
      await tap(1062,820);
      await shot('failure-menu');
      await page.locator('.agent-model-option').filter({hasText:'fixture-worker'}).first().click();
      await page.waitForTimeout(750);
      await esc();
      await shot('failure-ready');
      await page.getByRole('button',{name:'重试',exact:true}).first().click();
      await ctx.until(async()=> (await board(ctx)).tasks.find(t=>t.title==='无效模型')?.status==='completed');
      await page.getByText('Fixture completed',{exact:true}).first().waitFor();
      await shot('failure-retried');
    }
  }
};
if(require.main===module)(async()=>{
  const tests={change,retry,wide,keys};
  if(process.platform==='darwin')tests.reviewer=reviewer;
  for(const [name,test] of Object.entries({...tests,tiers,extended:tiers})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    if(test===tiers)process.env.CALA_TEST_DESKTOP_TIERS=name;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

