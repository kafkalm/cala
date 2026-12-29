// Drive the same isolated Core and checkout in main and GPUI.
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const open=['wait=600','wait=1950','click=65,354','wait=360','click=1150,302','wait=720','anchor=end','session',
  'tap=展开会话','until=session_full:true,rail_width:240'];
const enter=[...open,'until=tools:true,files:true','wait=650'];
const menu=['tap=工具|bottom','until=tool_menu:true','wait=220'];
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
withCore({rail,tools,preferences,display,reference}[process.argv[2]||'rail']).catch(e=>{console.error(e);process.exitCode=1});
