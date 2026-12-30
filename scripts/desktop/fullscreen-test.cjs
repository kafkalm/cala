// Drive the same isolated Core and checkout in main and GPUI.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const open=['wait=600','wait=1950','click=65,354','wait=360','click=1150,302','wait=720','anchor=end','session',
  'tap=展开会话','until=session_full:true,rail_width:240'];
const enter=[...open,'until=tools:true,files:true','wait=650'];
const menu=['tap=工具|bottom','until=tool_menu:true','wait=220'];
// Keep this topic below the old seven-session search threshold.
async function searchTopic({api,until}){
  const done=(await api('snapshot')).tasks.find(t=>t.title==='核对退款金额');
  async function start(title,prompt,status){
    const task=await api('tasks',{topic_id:done.topic_id,title,prompt,agent:'codex'});
    await api('tasks/'+task.id+'/run',{});
    await until(async()=>(await api('tasks/'+task.id)).status===status);
    return task;
  }
  const working=await start('核对支付回调','排查重复的支付回调','running');
  const attention=await start('确认重试策略','运行订单回归测试','needs_input');
  return {done,working,attention};
}
async function search(ctx){
  const {done,working,attention}=await searchTopic(ctx);
  const zh=require('../../desktop/src/i18n/locales/zh-CN.json');
  const filter=key=>'tap='+zh[key]+'|left';
  const input='click=365,197';
  const state=(filter,results,completed)=>'until=session_full:true,rail_width:240,rail_filter:'+filter+
    ',rail_results:'+results+',rail_done:'+completed;
  const shot=name=>['move=5,3','wait=360','fullscreen-search-'+name];
  await native({...ctx,env:{...ctx.env,CALA_TEST_DISPLAY:''}},[
    'until=connected:true','wait=1950','click=65,354','wait=360',
    'button=核对退款金额~·~已完成','tap=核对退款金额~·~已完成','until=task_id:'+done.id,'wait=720',
    'tap=展开会话',state(0,3,1),'until=tools:true,files:true','button=已完成|left',...shot('all'),
    'right=355,126','until=card_menu:true','key=escape','until=card_menu:false,session_full:true',
    'right=600,87','until=git_menu:true','key=escape','until=git_menu:false,session_full:true',
    filter('sessionsAttention'),state(1,1,1),'button='+attention.title,...shot('attention'),
    filter('boardWorking'),state(2,1,1),'button='+working.title,input,'text=回调',state(2,1,0),
    'right_button='+working.title+'|left','until=git_menu:true,task_id:'+done.id,'key=escape','until=git_menu:false',
    'tap='+working.title+'|left','until=task_id:'+working.id+',status:running',...shot('working'),
    'expect=rail_filter:2,rail_results:1,rail_done:0',
    filter('boardDone'),state(3,0,0),...shot('empty'),
    input,'key=escape',state(3,1,1),'button=核对退款金额|left',...shot('done'),
    'tap=核对退款金额|left','until=task_id:'+done.id+',status:completed',state(3,1,1),
    filter('all'),state(0,3,1),'wait=450',input,'wait=250','marked=zhong','expect-mark=5','key=escape',
    'wait=140','expect-mark=0',state(0,3,1),'key=cmd-a','marked=tuikuan','expect-mark=7',
    'commit=退款','expect-mark=0',state(0,1,1),'click=472,197',state(0,3,1),
    'until=tools:true,files:true','button=文件选项',...shot('cleared'),
    ...(process.env.CALA_TEST_AX==='1'?[
      'native=ax:focus:'+attention.title,'key=up','wait=180','native=ax:focused:'+done.title,
      'key=down','wait=180','native=ax:focused:'+attention.title,
      input,'text=核对',state(0,2,1),'native=ax:focus:'+done.title,'key=down','wait=180',
      'native=ax:focused:'+working.title,'key=enter','until=task_id:'+working.id,state(0,2,1),
    ]:[]),
  ]);
}

async function searchReference(ctx){
  const {done,working,attention}=await searchTopic(ctx);
  const {electron}=require('./electron.cjs');
  await electron(ctx,async({page,open,one,shot})=>{
    await open();
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await one('.board-task-link[data-board-task="'+done.id+'"]').click();
    await one('.session-expand').click();
    const input=one('.topic-rail-search input');
    const tabs=page.locator('.topic-rail-filters button');
    const row=t=>page.locator('[data-rail-task="'+t.id+'"]');
    const capture=name=>shot('fullscreen-search-'+name);
    await input.waitFor();
    await one('.files-row').waitFor();
    await capture('all');
    await tabs.nth(1).click();
    await row(attention).waitFor();
    await capture('attention');
    await tabs.nth(2).click();
    await input.fill('回调');
    await row(working).click();
    await one('[data-rail-task="'+working.id+'"][aria-current=true]').waitFor();
    await capture('working');
    await tabs.nth(3).click();
    await one('.topic-rail-empty').waitFor();
    await capture('empty');
    await input.press('Escape');
    await row(done).waitFor();
    await capture('done');
    await row(done).click();
    await one('[data-rail-task="'+done.id+'"][aria-current=true]').waitFor();
    await tabs.nth(0).click();
    await input.fill('退款');
    await one('.topic-rail-search button').click();
    await row(working).waitFor();
    await capture('cleared');
  });
}

async function rail(ctx){
  await native(ctx,[...enter,'fullscreen',...menu,'fullscreen-menu',
    'tap=收起目录|left','until=tool_menu:false,tools:false,explorer_preferred:false','wait=380','fullscreen-hidden',
    'tap=收起~Topic~侧栏','until=rail_width:0','wait=320','fullscreen-collapsed',
    'tap=展开~Topic~侧栏','until=rail_width:240','wait=360',
    'key=cmd-shift-b','until=tools:true,explorer_preferred:true','wait=550',
    'resize=1170,840','wait=680','until=tools:false,rail_width:240','fullscreen-small',
    'resize=1440,868','wait=680','until=tools:true,files:true,rail_width:240',
    'drag=499,302,575,302','wait=390','until=rail_width:300',
    'drag=559,302,388,302','wait=390','until=rail_width:188',
    'tap=收回会话','until=session_full:false,rail_width:0,tools:false',
    'wait=440','tap=展开会话','until=session_full:true,rail_width:188,tools:true','wait=380',
    'tap=返回看板','wait=550','anchor=closed']);
}

async function tools(ctx){
  await native(ctx,[...enter,'click=1286,205','until=tabs:1,tab:file,tools:true','wait=420','fullscreen-document',
    ...menu,'tap=收起工具区','until=tools:false,explorer_preferred:true,tabs:1','wait=390',
    'key=cmd-shift-b','until=tools:true,explorer_preferred:true,tabs:1,tab:file','wait=530',
    'resize=1230,840','wait=650','until=tools:true,rail_width:0',
    'resize=1440,868','wait=620','until=tools:true,rail_width:240',
    'key=cmd-w','wait=560','until=tabs:0,tools:true,files:true','fullscreen-empty']);
}

async function preferences(ctx) {
  // Body width is the window minus the project sidebar (18%) and 10px inset.
  await native(ctx, [...enter,
    'resize=1231,840','wait=550','until=tools:false,rail_width:240,explorer_preferred:true',
    'resize=1232,840','wait=550','until=tools:true,files:true,rail_width:240',
    ...menu,'tap=收起目录|left','until=tools:false,explorer_preferred:false',
    'resize=1440,868','wait=520','expect=tools:false,rail_width:240']);
  await native(ctx, [...open, 'wait=520','expect=tools:false,explorer_preferred:false',
    'key=cmd-shift-b','until=tools:true,files:true,explorer_preferred:true'],null,null);
  await native(ctx, [...open, 'until=tools:true,files:true,explorer_preferred:true'],null,null);
}
async function display(ctx) {
  await native(ctx, ['until=connected:true','display=lock','expect=display_paused:true',
    'display=sleep','display=wake','expect=display_paused:true',
    'display=unlock','expect=display_paused:false',
    'display=sleep','expect=display_paused:true','display=wake','expect=display_paused:false']);
}
async function reference(ctx){
  const {electron}=require('./electron.cjs');
  await electron(ctx,async({page,one,open,shot,resize})=>{
    const click=selector=>one(selector).click();
    await open();
    await page.waitForTimeout(620);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await click('[data-stage=SHIPPED] .board-task-link');
    await page.waitForTimeout(700);
    await shot('session');
    await click('.session-expand');
    await one('.topic-rail-topbar').waitFor();
    await one('.files-row').waitFor();
    await shot('fullscreen');
    await click('.session-new-tool');
    await shot('fullscreen-menu');
    await click('.tool-add-menu [role="menuitem"]');
    await shot('fullscreen-hidden');
    await click('.session-rail-toggle');
    await shot('fullscreen-collapsed');
    await click('.session-rail-toggle');
    await click('.session-new-tool');
    await click('.tool-add-menu [role="menuitem"]');
    await resize(1170,840);
    await shot('fullscreen-small');
    await resize(1440,868);
    await click('.files-row');
    await shot('fullscreen-document');
  });
}
withCore({rail,tools,preferences,display,reference,search,searchReference}[process.argv[2]||'rail']).catch(e=>{console.error(e);process.exitCode=1});
