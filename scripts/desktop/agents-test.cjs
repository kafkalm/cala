const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {ready,settings,tap,button}=require('./settings-steps.cjs');
const open=[ready,settings.agents,button('Codex · 模型来源',1160)].join(' ');
const advanced=tap('Codex · 高级','1335,233');
const model=tap('Codex · 模型','834,229')+' until=form:true';
const route=tap('Codex · 模型来源','1168,232')+' until=route:true';
const local=tap('添加本地 Agent','1285,570')+' until=advanced:1';
const saved='until=advanced:0,error:false,launch_error:false';
async function components(c){
  const pi=(await c.api('agents/installations')).agents.find(a=>a.id==='pi');
  if(!pi?.installed)return; // The Setup case covers missing tools.
  assert(pi.components.pi&&pi.components['openma-pi-acp']);
  await native(c,(open+' tap=Pi~·~版本与安装 wait=430 move=4,5 expect=error:false agent-components key=enter wait=450').split(' '));
  assert.notEqual((await c.api('agents/installations')).agents.find(a=>a.id==='pi').operation?.status,'running');
}
async function launch(c){
  const record=()=>JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'agents/codex/launch.json')));
  const sequence=[
    open,advanced,'until=advanced:1 click=713,301 text=--check-code',tap('添加变量','717,362'),'button=显示值',
    'text=9BAD',tap('保存','1319,436'),'until=launch_error:true,advanced:1 click=816,358 key=cmd-a',
    'text=CALA_UI_CHECK click=1040,358 text=preserved wait=370 move=5,3 agent-variable-hidden',
    'tap=显示值 wait=340 move=5,3 agent-variable-shown resize=1030,810 wait=570 move=5,3 wait=160 agent-variable-narrow tap=隐藏值 resize=1440,868 wait=650 click=1040,358 key=enter',
    saved,'wait=580',advanced,'until=advanced:1 button=移除~CALA_UI_CHECK move=5,3 agent-saved probe=create',
    'click=723,301 key=cmd-a text=--second',tap('保存','1317,438'),saved,'probe=update',
    advanced,'until=advanced:1 tap=移除~CALA_UI_CHECK wait=380 move=5,3 agent-removed',
    'focus=save key=enter wait=360 button=显示值 click=745,357 text=TEMP wait=200 tap=移除~TEMP wait=350 focus=back',
    tap('保存','1321,401'),saved,'probe=remove'
  ];
  const seen=[];
  await native(c,sequence.join(' ').split(' '),async step=>{
    const current=record();
    assert.equal(current.arguments,step==='create'?'--check-code':'--second');
    assert.deepEqual(current.environment,step==='remove'?{}:{CALA_UI_CHECK:'preserved'});
    seen.push(step);
  });
  assert.deepEqual(seen,['create','update','remove']);
  console.log('Launch form rejected invalid names, retained an omitted value and removed it on request.');
}
async function models(c){
  const defaults=()=>c.api('agents/codex/defaults');
  const policy=()=>c.api('subscriptions/chatgpt/policy');
  const mode=async()=>(await c.api('agents/installations')).agents.find(a=>a.id==='codex').launch.permission_mode;
  const sequence=[
    open,model,'button=fixture-lead move=893,376 until=effort_menu:true',tap('高','1152,522'),
    'until=busy:false,error:false,form:true wait=400 agent-sel key=escape until=form:false',
    route,tap('自动切换','1274,293'),'until=busy:false,route:true,error:false wait=360 agent-switch probe=switch',
    'key=escape until=route:false',model,'tap=请求审批 until=busy:false,form:true,route:false,error:false probe=permission',
    'click=856,338 until=busy:false,error:false,form:true key=escape until=form:false'
  ];
  const seen=[];
  await native(c,sequence.join(' ').split(' '),async step=>{
    const s=(await defaults()).selection;
    assert.equal(s.model,'fixture-lead');
    assert.equal(s.reasoning_effort,'high');
    assert.equal(s.provider_id,'chatgpt-pool');
    assert.equal((await policy()).auto_switch,true);
    if(step==='permission')assert.equal(await mode(),'ask_for_approval');
    seen.push(step);
  });
  assert.deepEqual(seen,['switch','permission']);
  assert.equal((await defaults()).selection,null);
  assert.equal(await mode(),'ask_for_approval');
  console.log('Model, effort, auto switch, approval and reset verified with Core.');
}
async function screens(c){
  await native(c,[
    open,'wait=460 agents',advanced,'until=advanced:1 wait=260 agent-adv',advanced,'until=advanced:0',
    model,'wait=420 agent-model key=escape until=form:false',
    route,'wait=380 agent-route key=escape until=route:false',
    tap('可安装','588,573'),'until=available:true wait=350 agent-available',local,'wait=390 agent-local',
  ].join(' ').split(' '));
}
function localCommand(c){
  // Reuse the repository ACP peer under its "pi" fixture name. This is not on PATH.
  const command=path.join(c.dir,'pi');
  fs.symlinkSync(path.join(c.root,'scripts/fixtures/other_agent.py'),command);
  return command;
}
async function unavailableLocal(c) {
  const command=localCommand(c);
  const name='LocalCheck';
  const {id}=await c.api('agents/registrations',{source:'local',name,command,arguments:'',environment:{}});
  const current=async()=> (await c.api('agents/installations?refresh=true')).agents.find(a=>a.id===id);
  assert.equal((await current())?.installed,true);
  fs.renameSync(command,command+'.moved');
  const entry=await current();
  assert.equal(entry?.custom,true);
  assert.equal(entry.installed,false);
  return {current,name};
}
async function unavailable(c){
  const {current,name}=await unavailableLocal(c);
  await native(c,[open,'click=1122,570 until=available:true text='+name,
    'move=5,3 button=移除~'+name+' wait=420 agent-unavailable resize=1030,810 wait=690 agent-unavailable-narrow',
    'resize=1440,868 wait=640 tap=移除~'+name+' until=removal:true wait=350 agent-unavailable-remove',
    'key=escape until=removal:false probe=cancel',
    'tap=移除~'+name+' until=removal:true tap=移除 until=removal:false,busy:false,error:false wait=900 agent-unregistered',
  ].join(' ').split(' '),async step=>{
    if(step==='cancel')assert.equal((await current()).installed,false);
  });
  assert.equal(await current(),undefined);
  console.log('PASS unavailable local Agent focus, filter, cancel and removal');
}
async function registration(c){
  const command=localCommand(c);
  const installed=async()=>(await c.api('agents/installations')).agents.filter(a=>a.custom&&a.name==='LocalCheck');
  assert.equal((await installed()).length,0);
  const remove=tap('移除 LocalCheck','545,746')+' until=removal:true';
  const sequence=[open,local,'move=1268,573 wait=460 agent-new text=LocalCheck',
    'click=820,655 text='+command+' wait=470 agent-registration',tap('检测并添加','1302,829'),
    saved,button('LocalCheck · 高级',1750),'wait=560 agent-registered',
    'expect=error:false,advanced:0 probe=added',
    'scroll=14,910,350 wait=450',tap('LocalCheck · 高级','1332,566'),'until=advanced:1 wait=340 agent-extra',
    remove,'wait=340 agent-warning key=escape until=removal:false',
    remove,tap('移除','696,461'),'until=removal:false,busy:false,error:false'
  ];
  await native(c,sequence.join(' ').split(' '),async step=>{
    if(step==='added'){
      const [row]=await installed();
      assert.equal(row.installed,true);
      assert.equal(row.launch.arguments,'');
    }
  });
  assert.equal((await installed()).length,0);
  console.log("Verified local ACP registration, cancel and removal.");
}
async function withProvider(c,run){
  const http=require('node:http');
  const {once}=require('node:events');
  const server=http.createServer((req,res)=>{
    if(!req.url.endsWith('/models'))return res.writeHead(404).end();
    res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify({data:[{id:'fixture-lead'},{id:'native-qa'}]}));
  });
  server.listen(0,'127.0.0.1');await once(server,'listening');
  try{
    const base='http://127.0.0.1:'+server.address().port+'/v1';
    const items=async()=>(await c.api('providers')).providers.filter(p=>p.kind==='api');
    return await run({base,items});
  } finally {server.close();server.closeAllConnections()}
}
async function narrowService(c, test) {
  await withProvider(c,async({base,items})=>{
    const name='Local-compatibility-provider';
    await c.api('providers',{kind:'api',source:'custom',protocol:'openai-responses',name,base_url:base,api_key:'local-only'});
    await test(name);
    assert.equal((await items())[0].name,name);
  });
}
async function compact(c) {
  await narrowService(c,async name=>{
    await native(c,[
      open,'resize=1030,810 wait=670 scroll=-36,850,679 move=5,3 wait=770 api-narrow',
      'resize=900,810 wait=700 scroll=-20,820,680 move=5,3 wait=720 api-tight',
      'tap=移除~·~'+name+' until=remove_provider:true wait=250 move=5,3 api-tight-remove key=escape until=remove_provider:false',
      'key=enter until=remove_provider:true key=escape until=remove_provider:false',
    ].join(' ').split(' '));
  });
}
async function provider(c){
  await withProvider(c,async({base,items})=>{
    const sequence=[open,'scroll=-14,1168,628 wait=670 api-area click=1328,707 wait=460 api-form click=732,430 wait=400 api-list click=718,636 wait=430 api-custom click=758,432 wait=450 api-protocol',
      'click=741,484 wait=345 click=732,327 wait=220 text=Loopback click=752,481 wait=220 text=bad-url',
      'click=741,539 wait=240 text=local-only wait=220 key=enter until=form:true,error:true,busy:false probe=invalid-url',
      'key=cmd-a text='+base+' until=form:true,error:false click=881,617 until=form:false,error:false button=编辑~·~Loopback wait=420 api-saved probe=created',
      'tap=编辑~·~Loopback until=form:true wait=420 api-edit key=cmd-a text=Renamed wait=220 click=750,458 key=cmd-a text='+base+'/other wait=220 key=enter wait=350 expect=form:true,error:false,busy:false api-url-changed probe=changed-url',
      'key=cmd-a text='+base+' wait=220 api-url-restored click=870,584 until=form:false,error:false button=移除~·~Renamed probe=renamed',
      'tap=移除~·~Renamed until=remove_provider:true,removal:false wait=300 move=5,3 api-confirm focus=save key=escape until=remove_provider:false focus=back key=enter until=remove_provider:true key=tab wait=150 key=enter until=remove_provider:false,error:false wait=520 api-removed'
    ];
    await native(c,sequence.join(' ').split(' '),async step=>{
      const rows=await items();
      if(step==='invalid-url')assert.equal(rows.length,0);
      if(step==='changed-url'){assert.equal(rows[0].name,'Loopback');assert.equal(rows[0].base_url,base)}
      if(step==='renamed'){assert.equal(rows[0].name,'Renamed');assert.equal(rows[0].base_url,base)}
      if(step==='created'){
        assert.equal(rows.length,1);
        assert.equal(rows[0].name,'Loopback');
        assert.equal(rows[0].protocol,'openai-responses');
        assert.equal(rows[0].base_url,base);
      }
    });
    assert.equal((await items()).length,0);
    require('node:child_process').execFileSync('python3',['-c',[
      'from PIL import Image',
      'def dots(step):',
      ' with Image.open("native-api-"+step+".png") as im:',
      '  scale=im.width/1440',
      '  box=tuple(round(n*scale) for n in (633,510,718,527))',
      '  return im.crop(box).convert("L").getextrema()[0] < 210',
      'assert [dots(key) for key in ("edit","url-changed","url-restored")] == [True,False,True]',
    ].join('\n')],{cwd:c.out});
    console.log('PASS key placeholder followed the saved API endpoint.');
    console.log('Verified loopback API creation, rename and deletion.');
  });
}
async function accounts(c){
  const route='subscriptions/chatgpt/accounts';
  for(const name of ['工作空间','备用'])await c.api(route,{name});
  const items=async()=>(await c.api(route)).accounts;
  const original=await items();
  assert.equal(original.length,3);
  const sequence=[open,'tap=ChatGPT~订阅 wait=550 move=4,3 account-list resize=1030,810 wait=700 move=4,3 account-list-narrow resize=1440,868 wait=680',
    'tap=添加账号~·~ChatGPT wait=470 move=4,3 expect=account:true account-add text=不保存 key=enter wait=250 expect=account:true key=escape wait=320 expect=account:false probe=cancel',
    'tap=编辑别名~·~工作空间 wait=420 move=4,3 account-alias key=escape wait=340 tap=删除账号~·~工作空间 wait=310 move=5,3 expect=remove_account:true account-remove focus=save key=escape wait=270 expect=remove_account:false focus=back',
    'key=enter wait=230 expect=remove_account:true key=enter wait=290 expect=remove_account:false focus=back',
    // When AppKit suspends display-link ticks, the first draw after the
    // Core response starts the row transition. Draw again after its 290 ms.
    'tap=上移~工作空间 wait=600 wait=420 move=5,3 account-up probe=up key=enter wait=530 wait=370 probe=reverse',
    'tap=上移~工作空间 wait=530 wait=370 probe=up drag_button=下移~工作空间:540,802 wait=600 wait=400 probe=drag',
    'tap=编辑别名~·~工作空间 wait=460 key=cmd-a text=新别名 key=enter until=account:false,error:false wait=940 probe=alias',
    'tap=删除账号~·~新别名 wait=380 button=删除~·~新别名 key=tab wait=160 key=enter until=remove_account:false,error:false wait=710 probe=removed account-removed',
    'key=enter wait=380 expect=account:true account-reenter key=escape wait=380 expect=account:false',
    'resize=1030,810 wait=730 until=quota_count:2 account-narrow'];
  const seen=[];
  await native(c,sequence.join(' ').split(' '),async step=>{
    const list=await items();
    const expected=step==='removed'?[original[0],original[2]]:step==='up'?[original[1],original[0],original[2]]:original;
    assert.deepEqual(list.map(x=>x.id),expected.map(x=>x.id),step);
    if(step==='alias')assert.equal(list[1].name,'新别名');
    seen.push(step);
  });
  assert.deepEqual(seen,['cancel','up','reverse','up','drag','alias','removed']);
  console.log('Isolated subscription order, draft cancellation, rename, drag, and removal confirmed by Core.');
}
async function offers(ctx){
  const http=require('node:http');
  const {once}=require('node:events');
  const server=http.createServer((req,res)=>{
    if(!req.url.endsWith('/models'))return res.writeHead(404).end();
    res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify({data:[{id:'fixture-lead'},{id:'listed-only'}]}));
  });
  server.listen(0,'127.0.0.1');await once(server,'listening');
  try{
    for(const name of ['Aster','Birch'])await ctx.api('providers',{kind:'api',source:'custom',protocol:'openai-responses',name,base_url:'http://127.0.0.1:'+server.address().port+'/'+name+'/v1',api_key:'loopback-only'});
    const sources=(await ctx.api('providers')).providers.filter(p=>p.kind==='api');
    if(sources.length!==2)throw Error('Expected two local sources');
    const sequence=[
      open,model,'button=fixture-lead wait=350 move=5,3 agent-sources text=team-fast wait=400 agent-manual',
      'tap=使用~team-fast~·~Birch until=busy:false,form:true,error:false wait=790 move=5,3 agent-explicit probe=Birch key=escape until=form:false',
      model,'text=team-fast wait=400 key=enter wait=350 expect=form:true key=down key=enter until=busy:false,error:false,form:true wait=590 probe=Aster key=escape until=form:false',
    ];
    const read=async name=>{
      const value=(await ctx.api('agents/codex/defaults')).selection;
      assert.equal(value.model,'team-fast');
      assert.equal(value.provider_id,sources.find(p=>p.name===name).id);
    };
    await native(ctx,sequence.join(' ').split(' '),read);
    await read('Aster');
    console.log('Manual entry through either local API saved the requested provider.');
  }finally{server.close();server.closeAllConnections()}
}
async function tiers(c) {
  const events=[];
  const ready='until=busy:false,error:false,form:true wait=560 move=5,3';
  await native(c,[
    open,model,'tap=fixture-worker until=effort_menu:true tap=高',ready,
    'tap=Fast',ready,'agent-tier probe=priority',
    'tap=请求审批',ready,'agent-access probe=approval',
    'tap=Ultrafast',ready,'probe=ultrafast',
    'tap=fixture-lead until=effort_menu:true tap=高',ready,'probe=reset key=escape until=form:false',
  ].join(' ').split(' '),async marker=>{
    const {selection}=await c.api('agents/codex/defaults');
    assert.equal(selection.reasoning_effort,'high');
    assert.equal(selection.model,marker==='reset'?'fixture-lead':'fixture-worker');
    if(marker==='reset')assert.ok(!selection.service_tier);
    else assert.equal(selection.service_tier,marker==='ultrafast'?'ultrafast':'priority');
    if(marker!=='priority'){
      const {agents}=await c.api('agents/installations');
      assert.equal(agents.find(a=>a.id==='codex').launch.permission_mode,'ask_for_approval');
    }
    events.push(marker);
  });
  assert.deepEqual(events,['priority','approval','ultrafast','reset']);
  console.log('Verified model, reasoning, tiers, access and incompatible tier reset in a single popover.');
}
const scenarios={components,offers,launch,models,tiers,screens,registration,unavailable,provider,accounts,compact};
module.exports={withProvider,localCommand,unavailableLocal,narrowService};
if(require.main===module)(async()=>{for(const name of process.argv.length>2?process.argv.slice(2):Object.keys(scenarios)){
  if(name==='tiers')process.env.CALA_TEST_DESKTOP_TIERS='tiers';
  else delete process.env.CALA_TEST_DESKTOP_TIERS;
  await withCore(scenarios[name]);
}})().catch(e=>{console.error(e);process.exitCode=1});
