// Real GPUI window + private Core. Exercise native preferences beyond their labels.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {withCore}=require('./core.cjs');
const {native}=require('./native.cjs');
const {ready,settings,tap,primary}=require('./settings-steps.cjs');
const open=ready+' ';
const checkout=tap('Checkout','65,354')+' until=scoped:true';
const session=checkout+' '+tap('核对退款金额 · 已完成','1150,302')+' until=session:true,status:completed';
const read=c=>JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
const run=(c,steps,preferences)=>native(c,(open+steps).trim().split(/\s+/),null,preferences);
async function short(c){
  await run(c,[
    settings.general,'resize=1050,402 wait=700 settings-short',
    'scroll=-4,311,282,95 move=5,3 wait=570 settings-short-tail',
    tap('项目','310,353'),'move=5,3 until=settings:6 wait=350 settings-short-projects',
    'scroll=4,310,237,95 move=5,3 wait=530',tap('关闭','310,101'),'until=settings:null,session:false'
  ].join(' '));
}
async function languages(c){
  process.env.CALA_TEST_AX='1';
  const locales=['zh-TW','en','fr','es','ko','ja','zh-CN'];
  const language=(locale,point)=>tap(require('../../desktop/src/i18n/locales/'+locale+'.json').language,point);
  const steps=[settings.general];
  let from='zh-CN';
  for (const code of locales) {
    steps.push(language(from,'1210,553'), 'until=preference:true move=5,3 key=down key=enter until=locale:'+code+',preference:false wait=300 language-'+code);
    from=code;
    if (code==='fr') steps.push('resize=1030,810 wait=550 language-fr-narrow resize=1440,868 wait=600');
  }
  // The short window fits fewer rows than the language menu. The initial
  // selection, both ends and a wrap must all stay fully in its viewport.
  steps.push('resize=1050,488 wait=550 scroll=-1,803,362,320 wait=420 language-short',
    language('zh-CN','869,253'),'until=preference:true,choice_visible:true wait=250 language-current',
    'key=end wait=250 expect=choice_visible:true language-end key=down wait=260 expect=choice_visible:true language-first',
    'key=up wait=220 expect=choice_visible:true key=space until=locale:zh-TW,preference:false',
    language('zh-TW','869,253'),'until=choice_visible:true key=home wait=330 expect=choice_visible:true key=enter until=locale:en,preference:false');
  from='en';
  for (const to of ['fr','es','ko','ja','zh-CN','zh-TW','en']) {
    steps.push(language(from,'869,253'),'until=choice_visible:true key=down wait=220 expect=choice_visible:true key=enter until=locale:'+to+',preference:false');
    from=to;
  }
  await run(c,steps.join(' '));
  assert.equal(read(c).locale,'en');
  await run(c,'expect=locale:en '+settings.general+' '+tap('Language','1210,553')+' until=preference:true',null);
  console.log('Seven live locale changes and off-screen preferences, keyboard wrap and persistence verified.');
}
async function access(c){
  if (process.platform !== 'darwin') throw Error('AppKit required');
  process.env.CALA_TEST_AX='1';
  const {tasks}=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const {id}=tasks.find(t=>t.title==='核对退款金额');
  await run(c,[
    'move=5,3 wait=250 button=新建话题 button=动态 button=前往或开始会话…',
    'native=ax:focus:看板菜单 wait=300 native=ax:focused:看板菜单 key=tab wait=340 ax-create native=ax:focused:新建话题 focus=save',
    'key=enter until=form:true,racing:false wait=420 native=ax:off:竞赛',
    'native=ax:focus:竞赛 wait=290 native=ax:focused:竞赛 key=space until=racing:true wait=420 native=ax:on:竞赛 ax-racing',
    'native=ax:focused:竞赛 key=space until=racing:false wait=350 native=ax:off:竞赛 native=ax:focused:竞赛',
    'native=ax:press:竞赛 until=racing:true wait=350 native=ax:on:竞赛',
    'native=ax:press:竞赛 until=racing:false wait=350 native=ax:off:竞赛',
    'key=escape until=form:false wait=420 focus=back native=ax:focused:新建话题 ax-return',
    'key=shift-tab wait=320 native=ax:focused:看板菜单 key=tab wait=350 key=space until=form:true',
    'key=escape until=form:false wait=420 native=ax:press:新建话题 until=form:true',
    'key=escape until=form:false wait=450 native=ax:press:动态 until=alerts:true',
    'key=escape until=alerts:false wait=370',checkout,'wait=340 move=5,3',
    'native=ax:focus:核对退款金额 wait=380 native=ax:focused:核对退款金额 focus=save',
    `key=enter until=task_id:${id},status:completed until=prediction:true wait=350 key=escape until=prediction:false,session:true key=escape until=session:false`,
    'wait=500 focus=back native=ax:focused:核对退款金额 ax-task',
    `key=space until=task_id:${id},status:completed until=prediction:true wait=350 key=escape until=prediction:false,session:true key=escape until=session:false`,
    'wait=480 focus=back native=ax:focused:核对退款金额 native=ax:press:用户设置 until=settings:0',
    'native=ax:off:跟随系统 native=ax:press:跟随系统 wait=330 native=ax:on:跟随系统'
  ].join(' '));
  assert.equal(read(c).theme,'system');
  console.log('PASS race switch focus after both Space presses');
  console.log('AXPress, switch values, Tab and Shift-Tab, Enter, Space and Escape focus restoration after dialogs and sessions verified.');
}
async function lifecycle(c){
  await run(c,[
    session,'text=未发草稿 expect=scoped:true native=close native=reopen',
    'until=connected:true,session:false,scoped:false,modal:false,error:false',
    session,'expect=session:true,draft:4 key=escape wait=290 key=cmd-w until=session:false,connected:true,modal:false,error:false',
    'native=管理绑定… expect=error:false native=entries expect=error:false native=设置工作区… until=setup:0',
    'native=close native=reopen until=connected:true,setup:-1,scoped:false,error:false wait=420 again',
  ].join(' '));
  console.log('Two clean window lifecycles, pending draft, Core binding menu and Setup verified.');

  // Cmd-Q bypasses the red close button. Quit immediately after typing,
  // then reopen in a new process without replacing its saved preferences.
  const draft='退出前未发草稿🦀';
  const check='expect=draft:'+Array.from(draft).length;
  await run(c,session+' text='+draft+' '+check+' key=cmd-q');
  await run(c,session+' '+check+' expect-input='+draft,null);
  console.log('Verified exact draft after immediate Cmd-Q and process restart.');
}
async function keys(c){
  const modifier=primary==='cmd'?'Meta':'Control';
  const original='key='+primary+'-n';
  const changed='key='+primary+'-shift-n';
  const checkChanged=original+' wait=250 expect=modal:false '+changed+' until=modal:true key=escape until=modal:false';
  const newTopic=(chord='⌘N')=>tap('新建话题 · '+chord,'1140,265')+' until=preference:true';
  const byKey=tap('按键搜索','1279,174');
  await run(c,[
    settings.shortcuts,'expect=bindings:0 shortcuts',newTopic(),'move=5,3 wait=210 shortcut-options key=escape until=preference:false',
    byKey,'until=by_key:true',original,'until=modal:false,recorded:'+modifier+'+N shortcut-key',
    'click=1110,173:'+primary+' until=recorded:'+modifier+'+Click shortcut-mouse',
    'key=escape until=settings:1,recorded:',byKey,'until=by_key:false text=新建话题 wait=290 shortcut-name',
    newTopic(),'wait=150 shortcut-filtered key=down key=enter until=bindings:1,preference:false',
    checkChanged,
  ].join(' '));
  assert.equal(read(c).bindings.newTopic,modifier+'+Shift+N');
  await run(c,[
    checkChanged,
    settings.shortcuts,newTopic('⇧⌘N'),'key=down key=enter until=preference:false',
    original,'wait=200',changed,'wait=200 expect=modal:false,bindings:1',
    tap('恢复默认','1260,114'),'until=bindings:0',original,'until=modal:true key=escape until=modal:false',
  ].join(' '),null);
  assert.deepEqual(read(c).bindings,{});
  console.log('Key and name lookup, mouse chord, reassignment, disabled binding, process restart and reset passed.');
}
async function general(c){
  const hasDock=process.platform==='darwin';
  await run(c,[
    settings.general,'expect=theme:false general',
    // Both the sidebar and settings have a dark-mode switch. Capture the
    // settings switch after its 520 ms sky animation has settled.
    'click=1260,310 wait=530 expect=theme:true general-dark click=1260,312 wait=520 expect=theme:false',
    tap('会话字号','1210,436'),'until=preference:true wait=140 menu-size key=down key=enter until=chat_size:16,preference:false',
    tap('终端配色','1210,498'),'until=preference:true wait=140 menu-palette key=down key=enter until=preference:false',
    tap('运行中发送','1210,614'),'until=preference:true wait=140 menu-mode key=down key=enter until=preference:false',
    ...(hasDock ? ['tap=Dock~图标 until=preference:true wait=140 menu-dock key=down key=enter until=dock:dark,preference:false'] : []),
    tap('界面语言','1210,553'),'until=preference:true wait=140 menu-locale key=down key=down key=enter until=locale:en,preference:false wait=200 general-english',
  ].join(' '));
  const prefs=read(c);
  assert.equal(prefs.terminal_theme,'Tokyo Night');
  assert.equal(prefs.queue_default,true);
  await run(c,'expect=locale:en,chat_size:16 '+settings.general+' general-restored',null);
  if(!hasDock)return;
  assert.equal(prefs.dock,'dark');
  // Force a real atomic-preference-write failure only in the private test directory.
  const changeDock='tap=Dock~Icon until=preference:true key=up key=enter';
  await native(c,[
    ready,settings.general,'expect=dock:dark probe=block',changeDock,
    'until=dock:dark,dock_error:true,preference:false probe=retry',changeDock,
    'until=dock:light,dock_error:false,preference:false',
  ].join(' ').split(' '),(step,pid)=>{
    const tmp=path.join(c.env.CALA_DATA_DIR,'desktop-'+pid+'.tmp');
    if(step==='block')fs.mkdirSync(tmp);
    if(step==='retry'){
      assert.equal(read(c).dock,'dark');
      fs.rmdirSync(tmp);
    }
  },null);
  assert.equal(read(c).dock,'light');
  console.log('Font, terminal palette, language, in-flight delivery, Dock persistence and write retry passed.');
}
async function send(c){
  await run(c,session+' wait=730 native=activate wait=360 click=1365,773 window=state text=🦀 wait=180 expect=draft:1 '+
    'marked=zhongwen wait=150 window=state expect-mark=8 ime-anchor=2,1015,757,1044,779,55 marked=中文 wait=160 window=state expect-mark=2 ime-anchor=2,1015,757,1044,779,23 ime-marked commit=中文 wait=220 expect-mark=0 ime-chinese '+
    'key=enter wait=340 expect=draft:4 text=第二行 wait=160 key=ctrl-enter wait=300 expect=draft:7 key=cmd-enter wait=1800 expect=draft:0,error:false ime-sent',
    {bindings:{send:'Meta+Enter'}});
  let b=await c.api('workspace/spaces/personal/snapshot?cards=true');
  for(const t of b.tasks){
    let log=await c.api('events?task_id='+t.id+'&after=0');
    if(log.events.some(e=>e.payload?.prompt==='🦀中文\n第二行')){
      console.log('Custom send preserved marked Chinese characters, emoji and newline through the Core.');return;
    }
  }
  assert.fail('Expected a single multiline prompt');
}
async function composition(c){
  const board=await c.api('workspace/spaces/personal/snapshot?cards=true');
  const task=board.tasks.find(t=>t.title==='核对退款金额');
  const tail=async()=>await c.api('events?task_id='+task.id+'&tail=true');
  const {next_cursor}=await tail();
  const steps=[ready,...session.split(' '),
    'wait=800','native=activate','wait=370','tap=展开会话','until=session_full:true','wait=600','click=755,767'];
  // Leave the NSWindow itself as first responder while a GPUI field is focused.
  // The next key must restore the view and reach the right field exactly once.
  if(process.platform==='darwin' && process.env.CALA_TEST_BACKGROUND!=='0'){
    const resume=['native=unfocus-view','native=type-k','native=responder'];
    steps.push('wait=180',...resume,'expect=draft:1','key=cmd-k','until=goto:true',
      'wait=220',...resume,'expect-input=k','expect=draft:1','key=escape','until=goto:false',
      'wait=250','native=click:755,767','wait=200',...resume,'expect=draft:2',
      'key=cmd-a','key=backspace','expect=draft:0');
  }
  const rounds=Number(process.env.CALA_IME_ROUNDS||100);
  let expected;
  const check=text=>steps.push('expect=draft:'+Array.from(text).length,'expect-input='+text);
  for(let i=0;i<rounds;i++){
    const suffix='a'.repeat(i%17+1);
    const before='🦀'+i+'\n'+suffix;
    const [spelling,word]=i%2?['shuru','输入']:['zhongwen','中文'];
    const first=i%3===2, index=first?before.indexOf('\n'):before.length;
    expected=before.slice(0,index)+word+before.slice(index);
    if(i)steps.push('key=cmd-a');
    steps.push('text=🦀'+i,'key=shift-enter','text='+suffix);
    check(before);
    if(first)steps.push('key=up','key=cmd-right');
    steps.push('marked='+spelling,'expect-mark='+spelling.length,
      'ime-anchor='+index+',492,724,690,783,'+(i%2?32:51),'ime-ink=1');
    if(i===0)steps.push('ime-spelling');
    steps.push('marked='+word,'expect-mark=2','ime-anchor='+index+',492,724,690,783,25','ime-ink=1');
    if(i===0)steps.push('ime-converted');
    steps.push('commit='+word,'expect-mark=0','key=cmd-z');
    check(before);
    steps.push('key=cmd-shift-z');
    check(expected);
    steps.push('marked=ceshi','expect-mark=5','commit=','expect-mark=0');
    check(expected);
  }
  steps.push('ime-rounds','key=enter','wait=2050','expect=draft:0,error:false','ime-receipt');
  const result=await native({...c,timeout:300000},steps);
  const points=result.composition;
  const lines=result.underlines;
  assert.equal(points.length,rounds*2);
  for(let i=0;i<points.length;i++){
    const [x,y,width,height]=points[i], [u,v,line]=lines[i];
    assert(Math.abs(x-u)<=1&&Math.abs(width-line)<=1&&v>=y&&v<=y+height,
      'AppKit marked rectangle and underline disagree '+JSON.stringify([points[i],lines[i]]));
  }
  const prompts=(await tail()).events.filter(e=>e.id>next_cursor&&e.payload?.prompt);
  assert.deepEqual(prompts.map(e=>e.payload.prompt),[expected]);
  fs.writeFileSync(path.join(c.out,'appkit-ime.json'),JSON.stringify({points,lines}));
  console.log('PASS',rounds,'AppKit marked conversions, undo/redo, cancellation, candidate rectangles and one send');
}
async function panes(c){
  const bindings={newTerminal:'Meta+Shift+T',splitRight:'Meta+Alt+R',splitDown:'Meta+Alt+B',zoomPane:'Meta+Alt+M',close:'Meta+Alt+W'};
  await run(c,session+' key=cmd-t wait=300 expect=tools:false '+
    'key=cmd-shift-t wait=1150 expect=tab:terminal,panes:1 key=cmd-d wait=360 expect=panes:1 '+
    'key=cmd-alt-r wait=650 expect=panes:2 key=cmd-alt-b wait=820 expect=panes:3 key=cmd-alt-m wait=350 expect=panes:1 '+
    'key=cmd-w wait=180 expect=panes:1 key=cmd-alt-w wait=440 expect=panes:2 key=cmd-alt-w wait=370 expect=panes:1 '+
    'key=cmd-alt-w wait=370 expect=tabs:0,tools:false',{bindings});
  console.log('Terminal remap and former defaults verified in three live PTYs.');
}
(async()=>{
  for(const [name,test]of Object.entries({short,general,keys,send,composition,panes,lifecycle,access,languages})){
    if(process.argv.length>2&&!process.argv.includes(name))continue;
    await withCore(test);
  }
})().catch(e=>{console.error(e);process.exitCode=1});
