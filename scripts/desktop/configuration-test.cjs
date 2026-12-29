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
  const mac=process.platform==='darwin';
  const hover=mac?'hover_button=fixture-lead':'move=1130,581';
  await native(c,[
    'wait=600 wait=1550 click=65,354 wait=320 click=1150,302 wait=520 wait=350',
    'until=config_ready:true,config_access:approve_for_me,config_fallback:false',
    'click=1078,822 move=5,3 wait=780 expect=config:true session-config',
    hover,'until=effort_menu:true wait=390 config-effort move=1048,664 wait=330',
    mac?'tap=请求审批':'click=1063,665',
    'move=5,3 until=config_access:ask_for_approval,config_pending:true wait=520 config-ask',
    mac?'tap=账号自动切换':'click=1380,707',
    'move=5,3 until=config_fallback:true wait=520 config-auto',
    mac?'tap=模型账号':'click=1250,451',
    'move=5,3 wait=450 config-accounts key=escape wait=320',hover,
    'until=effort_menu:true wait=320',mac?'tap=高':'click=866,724',
    'move=5,3 until=config_model:fixture-lead,config_level:high,error:false,config_error:false',
    'wait=520 config-applied key=escape wait=420 config-small',
  ].join(' ').split(' '));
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
    'tap=Fast until=config_tier:priority move=5,3 wait=350 tier-fast probe=priority tap=Ultrafast until=config_tier:ultrafast move=5,3 wait=330 tier-ultra probe=ultrafast tap=标准 until=config_tier:default move=5,3 wait=320 tier-standard probe=default click=1117,450 text=zzzz-no-hit wait=360 tier-miss key=cmd-a key=backspace wait=240 tap=Fast until=config_tier:priority';
  const start='wait=600 wait=1600 click=65,354 wait=340 click=1150,302 wait=790 until=config_ready:true click=1078,822 wait=740';
  const run=start+' hover_button=fixture-worker until=effort_menu:true wait=320 tier-effort tap=高 until=config_level:high,config_model:fixture-worker move=5,3 wait=390 tier-select '+marks+
    ' tap=fixture-lead wait=330 tap=高 until=config_model:fixture-lead,config_level:high,config_saving:false move=5,3 wait=420 tier-reset';
  const inputs=extended?run.replace(/\btier-(select|effort|reset)\b/g,'tier-extended-$1'):run;
  await native(c,inputs.split(' '),async tier=>assert.equal((await c.api(route)).selected.service_tier,tier));
  const {selected}=await c.api(route);
  assert.equal(selected.model,'fixture-lead');
  assert.equal(selected.reasoning_effort,'high');
  assert.ok(!selected.service_tier);
  console.log('Core verified '+(extended?'extended':'three-way')+' tier choice and reset on incompatible model.');
}
// The standard Codex fixture doesn't advertise a window. As in agents-test,
// only model discovery is served locally. Core owns all session state.
async function withWindowModel(ctx,run){
  const {once}=require('node:events');
  const model='window-fixture';
  const server=require('node:http').createServer((req,res)=>{
    if(req.method!=='GET'||req.url!=='/v1/models')return res.writeHead(404).end();
    res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify({
      data:[{id:model,context_window:1050000,effective_context_window_percent:95}]
    }));
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  try{
    const {tasks}=await board(ctx);
    const task=tasks.find(t=>t.title==='核对退款金额');
    const other=tasks.find(t=>t.title==='运行订单回归测试');
    assert.equal(task.session.agent,'codex');
    assert.equal(other.session.agent,'codex');
    const otherRoute='tasks/'+other.id+'/session/config';
    const untouched=(await ctx.api(otherRoute)).selected;
    const {id:provider_id}=await ctx.api('providers',{
      kind:'api',source:'custom',protocol:'openai-responses',name:'Window QA',
      base_url:'http://127.0.0.1:'+server.address().port+'/v1',api_key:'local-only'
    });
    const path='tasks/'+task.id,route=path+'/session/config';
    // Seed the connection only. Both window changes must come from the client.
    const initial=await ctx.api(route,{provider_id,model},'PATCH');
    assert.equal(initial.selected.context_window??null,null);
    const catalog=await ctx.api('agents/codex/models?provider_id='+encodeURIComponent(provider_id));
    assert.equal(catalog.models.find(m=>m.id===model)?.context_options?.raw,1050000);
    async function saved(tokens){
      const {selected,pending}=await ctx.api(route);
      assert.equal(pending,true);
      assert.deepEqual(selected,{...initial.selected,context_window:tokens});
      const {session}=await ctx.api(path);
      assert.equal(session.next_config.context_window,tokens);
      assert.equal(session.effective_config?.context_window??null,null);
    }
    await run(task.id,saved);
    await saved(333500);
    assert.deepEqual((await ctx.api(otherRoute)).selected,untouched);
  }finally{
    server.close();
    server.closeAllConnections();
  }
}
async function context(ctx){
  assert.equal(process.platform,'darwin','The native context case uses AppKit accessibility');
  await withWindowModel(ctx,async(id,saved)=>{
    const opened=['wait=600','wait=1600','click=65,354','wait=360','click=1150,302',
      'until=task_id:'+id+',config_ready:true,config_model:window-fixture','wait=420',
      'click=1078,822','move=5,3','until=config:true'];
    const frame=name=>['move=5,3','wait=360','context-window-'+name];
    await native(ctx,[
      ...opened,'button=Auto~·~997.5k','expect=config_window:null',...frame('auto'),
      'tap=Auto','button=1M',...frame('menu'),
      'tap=1M','until=config_saving:false,config_window:1000000,config_error:false',
      'probe=1000000','button=1M~·~可用~950k',...frame('1m'),
      'tap=1M','button=应用',
      // The custom field immediately precedes Apply in the real tab order.
      'native=ax:focus:应用','key=shift-tab','wait=160','text=333.5','wait=150','expect-input=333.5',
      ...frame('input'),'key=enter','until=config_saving:false,config_window:333500,config_error:false',
      'probe=333500','button=333.5k~·~可用~316.825k',...frame('custom'),
      'key=escape','until=config:false,error:false'
    ],tokens=>saved(Number(tokens)));
    await native(ctx,[...opened,'until=config_window:333500','button=333.5k~·~可用~316.825k'],null,null);
  });
}
async function reference(ctx){
  const {electron}=require('./electron.cjs');
  await withWindowModel(ctx,async(_,saved)=>electron(ctx,async({page,one,open,shot})=>{
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await one('.session-model-control .combined-agent-trigger').click();
    const trigger=one('.model-window button');
    const menu=one('.window-menu');
    async function selected(label,frame,tokens){
      const value=trigger.locator('bdi').filter({hasText:label});
      await value.waitFor();
      assert.equal(await value.textContent(),label);
      if(tokens)await saved(tokens);
      await shot('context-window-'+frame);
    }
    await selected('Auto','auto');
    await trigger.click();
    await menu.waitFor();
    assert.deepEqual(await menu.locator('button > span').allTextContents(),['Auto','128k','200k','500k','1M']);
    await shot('context-window-menu');
    await menu.getByText('1M',{exact:true}).click();
    await selected('1M','1m',1000000);
    await trigger.click();
    const input=menu.locator('.window-custom input');
    await input.fill('333.5');
    assert.equal(await input.evaluate(el=>getComputedStyle(el).textAlign),'center');
    await shot('context-window-input');
    await input.press('Enter');
    await selected('333.5k','custom',333500);
  }));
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
  if(process.argv.includes('context'))tests.context=context;
  if(process.argv.includes('reference'))tests.reference=reference;
  if(process.platform==='darwin')tests.reviewer=reviewer;
  for(const [name,test] of Object.entries({...tests,tiers,extended:tiers})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    if(test===tiers)process.env.CALA_TEST_DESKTOP_TIERS=name;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

