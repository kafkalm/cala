// X11 smoke and interaction captures. Run under a private Xvfb session only.
// Drive the real binary through X events, not through the macOS capture harness.
const {execFileSync,spawn}=require('node:child_process');
const fs=require('node:fs');
const {once}=require('node:events');
const path=require('node:path');
const http=require('node:http');
const {setTimeout:pause}=require('node:timers/promises');
const {withCore}=require('./core.cjs');
const {prepareStory}=require('./story-test.cjs');
const assert=require('node:assert/strict');
if(!process.env.CALA_X11_TEST_DISPLAY||process.env.CALA_X11_TEST_DISPLAY!==process.env.DISPLAY)throw Error('Set CALA_X11_TEST_DISPLAY to a private test display');
const electron=process.env.CLIENT==='Electron';
const x=(...args)=>execFileSync('xdotool',args.map(String),{encoding:'utf8',timeout:6000,stdio:['ignore','pipe','pipe']}).trim();
// Measure the window manager's menu on this display instead of assuming
// an Electron version, GTK theme or font size. Keep Playwright out of the run.
async function geometry(c){
  await require('./electron.cjs').electron(c,async({page,app})=>{
    await page.locator('.board-new-topic').first().waitFor();
    await page.waitForFunction(()=>innerWidth===1440 && innerHeight===868 && devicePixelRatio===1);
    const win=x('search','--onlyvisible','--pid',app.process().pid).split('\n')[0];
    const outer=Object.fromEntries(x('getwindowgeometry','--shell',win).split('\n').map(line=>line.split('=')));
    const viewport=await page.evaluate(()=>({width:innerWidth,height:innerHeight,scale:devicePixelRatio}));
    const [bounds,content]=await app.evaluate(({BrowserWindow})=>{
      const w=BrowserWindow.getAllWindows()[0];
      return [w.getBounds(),w.getContentBounds()];
    });
    assert.equal(Number(outer.WIDTH),viewport.width);
    assert.equal(Number(outer.HEIGHT),bounds.height);
    assert.equal(content.height,viewport.height);
    const menu=bounds.height-content.height;
    assert.equal(menu,content.y-bounds.y);
    fs.writeFileSync(path.join(c.out,'viewport.json'),JSON.stringify({...viewport,menu,windowHeight:bounds.height})+'\n');
    console.log(menu);
  },1);
}
const boardSnapshot=c=>c.api('workspace/spaces/personal/snapshot?cards=true');
async function pairedTopic(c){
  return withCore(async peer=>{
    const host=await require('./host-test.cjs').pair(c,peer);
    const board=await c.until(async()=>{
      const current=await boardSnapshot(c);
      return current.projects.some(p=>p.hostId===host)&&current;
    });
    const local=board.projects.filter(p=>!p.hostId);
    const opening=local.find(p=>p.name==='Checkout');
    const other=board.projects.find(p=>p.hostId===host);
    assert(opening&&other&&opening.id!==local[0].id);
    console.log('PASS two disposable Cores paired on loopback with distinct projects');
    const counts=data=>[data.topics.length,data.tasks.length];
    const known=new Set(board.topics.map(t=>t.id));
    await run({...c,topic:{host,opening,other,counts,initial:counts(board),known}});
  });
}
async function run(c,steps=process.argv.slice(2),previous){
  const restart=steps.indexOf('relaunch');
  let files=previous?.files;
  const historyRows=[];
  const accounts='subscriptions/chatgpt/accounts';
  if(process.env.CALA_TEST_ACCOUNTS){
    for(const name of ['工作空间','备用'])await c.api(accounts,{name});
  }
  if(steps.includes('connector-present')){
    for(const service of ['slack','feishu']){
      await c.api('extensions/'+service+'/install',{});
      assert.equal((await c.api('extensions'))[service].ready,true);
    }
    console.log('PASS local Slack and Feishu extensions installed');
  }
  if(process.env.CALA_TEST_LONG)await require('./performance.cjs').longSession(c,Number(process.env.CALA_TEST_LONG));
  if(process.env.CALA_TEST_RACE)await require('./race-test.cjs').seedTwenty(c);
  if(process.env.CALA_TEST_SYNTAX)await require('./syntax-fixture.cjs').seed(c);
  const story=process.env.STORY;
  if(story)await prepareStory(c,story);
  const patch=previous?.patch??(process.env.CALA_TEST_PATCH==='1'?await require('./patch-fixture.cjs')(c,true):null);
  const reader=process.env.CALA_TEST_READER==='1'?await require('./patch-fixture.cjs').reader(c):null;
  const extension=process.env.CALA_TEST_EXTENSION?require('./workspace-test.cjs').extensionBundle(c):null;
  if(extension){
    extension.zip=extension.bundle+'.zip';
    execFileSync('python3',['-m','zipfile','-c',extension.zip,'extension.json','app.js'],{cwd:extension.bundle});
  }
  const requests=[];
  const server=http.createServer((req,res)=>{
    requests.push(req.url);
    if(req.url==='/v1/models'&&steps.includes('provider-base')){
      res.writeHead(200,{'Content-Type':'application/json'});
      return res.end(JSON.stringify({data:[{id:'native-qa'}]}));
    }
    res.writeHead(200,{'content-type':'text/html;charset=utf-8'});
    res.end('<!doctype html><title>Checkout</title><style>body{margin:0;font:18px sans-serif}header{background:#2464aa;color:white;padding:16px}button,input{font-size:16px;margin:16px}</style><header>Checkout · 退款测试</header><input oninput="fetch(\'/edit/\'+encodeURIComponent(this.value))"><button onclick="this.textContent=String(4+5)">核对</button>');
  }).listen(0,'127.0.0.1');
  await once(server,'listening');
  const providerBase='http://127.0.0.1:'+server.address().port+'/v1';
  const apiProviders=async()=> (await c.api('providers')).providers.filter(p=>p.kind==='api');
  const env={...c.env,CALA_GLOBAL_SHORTCUTS:process.env.TEST_GLOBAL==='1'?'1':'0'};
  const pure=process.env.CALA_TEST_PURE_WAYLAND==='1';
  const scale=pure?Number(process.env.CALA_TEST_WESTON_SCALE||1):1;
  if(pure){
    assert(!electron&&env.WAYLAND_DISPLAY&&!env.CALA_TEST_WESTON_DISPLAY);
    // Drive only the private outer compositor window. The application and its
    // helpers have no X display to fall back on.
    delete env.DISPLAY;
    console.log('Wayland only',env.WAYLAND_DISPLAY);
  }
  const {out}=c;
  const settings=path.join(env.CALA_DATA_DIR,'desktop.json');
  const preferences=()=>JSON.parse(fs.readFileSync(settings));
  if(!previous)fs.writeFileSync(settings,JSON.stringify({installed:!process.env.SETUP,theme:process.env.THEME||'light',locale:'zh-CN'}));
  let executable=process.env.CALA_X11_TEST_BIN||path.join(c.root,'target',process.env.PROFILE||'debug','cala-desktop');
  const args=[];
  if(electron){
    executable=require('../../desktop/node_modules/electron');
    const profile=path.join(c.dir,'electron');
    fs.mkdirSync(profile,{recursive:true});
    if(!process.env.SETUP)fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
    args.push(path.join(c.root,'desktop'),'--user-data-dir='+profile,'--force-device-scale-factor=1','--lang=zh-CN');
  }
  const app=spawn(executable,args,{env,cwd:c.dir,stdio:['ignore','inherit','inherit']});
  const done=once(app,'close');
  try{
    let win;
    if(pure){
      const variables=fs.readFileSync('/proc/'+app.pid+'/environ','utf8').split('\0');
      assert(!variables.some(v=>v.startsWith('DISPLAY=')));
      assert(variables.includes('WAYLAND_DISPLAY='+env.WAYLAND_DISPLAY));
      console.log('PASS native Wayland process without DISPLAY');
      win=process.env.CALA_TEST_COMPOSITOR_XID || x('search','--onlyvisible','--class','Weston Compositor').split('\n')[0];
    }
    for(let n=0;n<140&&!win;n++){
      if(app.exitCode!==null||app.signalCode)throw Error('app exited '+app.exitCode+' '+app.signalCode);
      try{win=x('search','--onlyvisible','--pid',app.pid).split('\n')[0]}catch{}
      if(!win){try{win=x('search','--onlyvisible','--name','^Cala$').split('\n')[0]}catch{}}
      if(!win)await pause(150);
    }
    if(!win)throw Error('Cala window not found');
    x('windowactivate','--sync',win);
    await pause(320);
    // Openbox shows Electron’s own menu above the document. Keep the
    // content viewport and input coordinates equal in the two windows.
    const menu=Number(process.env.CALA_X11_MENU_HEIGHT||0);
    if(!pure)x('windowsize',win,1440,868+menu);
    await pause(pure?3800:2500);
    const geom=Object.fromEntries(x('getwindowgeometry','--shell',win).split('\n').map(line=>line.split('=')));
    assert.equal(Number(geom.WIDTH),1440*scale);
    assert.equal(Number(geom.HEIGHT),868*scale+menu);
    // Xdotool can count an Openbox decoration twice in window geometry.
    const info=execFileSync('xwininfo',['-id',win],{encoding:'utf8'});
    for(const axis of ['X','Y'])geom[axis]=info.match(new RegExp('Absolute upper-left '+axis+':\\s*(-?\\d+)'))[1];
    console.log('window',geom.WIDTH,geom.HEIGHT,geom.X,geom.Y);
    function readClipboard(){
      const read='import gi;gi.require_version("Gtk","3.0");from gi.repository import Gtk,Gdk;print(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text() or "",end="")';
      return execFileSync('python3',['-c',read],{env,encoding:'utf8',timeout:5000});
    }
    const lastEdit='ReefEdit23';
    const draftText=action=>action==='quit'?'ReefDraft22':'ReefClose22';
    const savedDraft=text=>Object.values(preferences().drafts??{}).includes(text);
    let caret,quit=false;
    async function act(step){
      const [command,value]=step.split('=');
      if(command==='wait')return pause(Number(value));
      if(command==='portal'){
        assert(pure && env.CALA_GLOBAL_SHORTCUTS==='1');
        execFileSync('gdbus',['call','--session','--dest','org.freedesktop.portal.Desktop',
          '--object-path','/org/freedesktop/portal/desktop','--method','org.cala.Test.Emit',value]);
        return;
      }
      if(command==='fast-editor'||command==='fast-quit'||command==='fast-close'){
        const editing=command==='fast-editor';
        quit=command!=='fast-close';
        const payload=editing?lastEdit:draftText(quit?'quit':'close');
        if(editing)assert(fs.readFileSync(patch.file,'utf8').includes('订单 204'));
        else assert(!savedDraft(payload));
        x('key','--clearmodifiers','ctrl+a');
        if(editing)await pause(160);
        // No wait between typing and dispatching Ctrl+W/Q. Measure the
        // whole input sequence against the shorter of the two debounce times.
        const start=performance.now();
        x('type','--clearmodifiers','--delay','4',payload);
        x('key','--clearmodifiers',quit?'ctrl+q':'ctrl+w');
        const elapsed=Math.ceil(performance.now()-start);
        assert(elapsed<350,'Shortcut sent too late');
        if(quit){
          await Promise.race([done,pause(editing?3500:3000)]);
          assert.equal(app.exitCode,0);
        }else{
          await pause(760);
          assert.equal(app.exitCode,null);
        }
        const result=editing?'Ctrl+Q editor exited normally':quit?'Ctrl+Q exited normally':'Ctrl+W kept desktop open';
        console.log('PASS '+result+', shortcut sent within '+elapsed+' ms of first input');
        if(editing){
          assert.equal(fs.readFileSync(patch.file,'utf8'),payload,'File did not contain the last edit at quit');
          console.log('PASS file contents matched the last edit at process exit');
        }else{
          const persisted=savedDraft(payload);
          console.log('Persisted',quit?'after-quit':'after-close',persisted);
          assert(persisted,'Missing last draft at close');
        }
        return;
      }
      if(command==='editor-check'||command==='draft-check'){
        const editing=command==='editor-check';
        const payload=editing?lastEdit:draftText(value);
        if(editing)assert.equal(fs.readFileSync(patch.file,'utf8'),payload);
        else assert(savedDraft(payload),'missing exact saved draft for '+value);
        x('key','--clearmodifiers','ctrl+a');await pause(editing?160:140);
        x('key','--clearmodifiers','ctrl+c');await pause(140);
        assert.equal(readClipboard(),payload,'Restored input mismatch');
        if(editing)console.log('PASS last saved edit displayed after relaunch');
        else console.log('PASS exact draft saved and restored in composer after Ctrl+'+(value==='quit'?'Q relaunch':'W reopen'));
        return;
      }
      if(command==='accounts'||command==='alias-saved'){
        const renamed=command==='alias-saved';
        if(renamed)await c.until(async()=> (await c.api(accounts)).accounts.some(row=>row.name==='Reef22'));
        const items=(await c.api(accounts)).accounts;
        assert.equal(items.length,renamed?3:Number(value));
        assert(items[0].is_default);
        assert.deepEqual(items.slice(1).map(a=>a.name),renamed?['Reef22','备用']:value==='3'?['工作空间','备用']:['备用']);
        if(renamed)console.log('PASS alias submitted once, account order and count retained');
        else console.log('PASS isolated accounts',value);
        return;
      }
      if(command==='provider-base'){
        x('type','--clearmodifiers','--delay','9',providerBase);
        return;
      }
      if(command==='provider-none'){
        assert.equal((await apiProviders()).length,0);
        console.log('PASS provider not submitted');
        return;
      }
      if(command==='provider-saved'){
        await c.until(async()=> (await apiProviders()).length===1);
        const [api]=await apiProviders();
        assert.equal(api.name,'Loopback');
        assert.equal(api.base_url,providerBase);
        assert.equal(api.protocol,'openai-responses');
        console.log('PASS custom provider saved to isolated Core, loopback only');
        return;
      }
      if(command==='connector-present'){
        assert.equal((await c.api('extensions')).slack.installed,true);
        console.log('PASS connector still present');
        return;
      }
      if(command==='destination'){
        const {host,opening,other,initial,counts}=c.topic;
        const drafts=Object.values(preferences().creations??{});
        assert.equal(drafts.length,1);
        const [draft]=drafts;
        assert.equal(draft.text.trim(),'ReefTopic24','Topic draft was lost');
        const peer=value==='remote';
        assert.equal(draft.host??'',peer?host:'','Unexpected draft device: '+value);
        assert.equal(draft.project,peer?other.id:opening.id,'Unexpected selected project: '+value);
        assert.deepEqual(counts(await boardSnapshot(c)),initial,'Unexpected Topic or task submission');
        if(value==='modifier')console.log('PASS Ctrl+Shift+Enter kept the draft and did not submit');
        else console.log('PASS Topic device, project and draft matched '+value);
        return;
      }
      if(command==='topic-submitted'){
        const {opening,initial,counts,known}=c.topic;
        const board=await c.until(async()=>{
          const data=await boardSnapshot(c);
          return data.topics.length===initial[0]+1&&data.tasks.length===initial[1]+1&&data;
        });
        assert.deepEqual(counts(board),initial.map(v=>v+1));
        const topic=board.topics.find(t=>!known.has(t.id));
        assert(topic&&topic.project_id===opening.id&&!topic.hostId,'Wrong submitted project');
        const task=board.tasks.find(t=>t.topic_id===topic.id);
        assert(task&&!task.hostId,'Wrong submission host');
        assert.equal((await c.api('tasks/'+task.id)).prompt.trim(),'ReefTopic24','Wrong submitted prompt');
        console.log('PASS Ctrl+Enter created exactly one Topic and one task on the opening local project');
        return;
      }
      if(command==='compose'){
        const total=Number(value);
        const board=await boardSnapshot(c);
        const task=board.tasks.find(t=>t.title==='核对退款金额');
        const tail=async()=>await c.api('events?task_id='+task.id+'&tail=true');
        const {next_cursor}=await tail();
        const expected=execFileSync('python3',[path.join(__dirname,'x11-ime.py'),
          geom.X,Number(geom.Y)+menu,total],{env:process.env,encoding:'utf8',timeout:8000*total+10000});
        assert.equal((await tail()).next_cursor,next_cursor,'Unexpected message during composition');
        await act('ime-final');
        x('key','Return');
        await pause(2000);
        const prompts=(await tail()).events.filter(e=>e.id>next_cursor&&e.payload?.prompt);
        assert.deepEqual(prompts.map(e=>e.payload.prompt),[expected]);
        console.log('PASS',total,'confirmed conversions with undo, redo, candidate position, cancellation and one send');
      }
      else if(command==='caret'){
        const valueX=Number(execFileSync('python3',[path.join(__dirname,'x11-caret.py'),
          geom.X,Number(geom.Y)+menu,value],{encoding:'utf8',timeout:14000}));
        if(value==='idle') caret=valueX;
        else assert(valueX<caret,'Left should move and restart the caret');
        console.log('PASS caret',value,valueX);
      }
      else if(command==='saved'){
        const {original}=require('./syntax-fixture.cjs');
        const text=value==='original'?original:original.replace('= 20;', '= 25;');
        await c.until(()=>fs.readFileSync(c.sourceFile,'utf8')===text);
        console.log('PASS saved code',value,Buffer.byteLength(text));
      }
      else if(command==='motion'){
        const content=execFileSync(process.env.CALA_X11_PROBE,[win,String(menu),'motion'],
          {encoding:'utf8',timeout:12000});
        fs.writeFileSync(path.join(out,'motion-'+value+'.json'),content);
        for(const [name,data] of Object.entries(JSON.parse(content))){
          console.log('motion',name, data.trace.map(([t,w])=>Math.round(t)+'/'+w).join(' '));
        }
      }
      else if(command==='probe'){
        const metrics=require('./x11-metrics.cjs');
        const data=await metrics.measure({win,menu,pid:app.pid,core:c.corePid},value);
        console.log('PASS',value,'CPU ms',data.clientMs,'visible p95',data.p95);
        fs.writeFileSync(path.join(out,'x11-'+value+'.json'),JSON.stringify(data,null,2)+'\n');
      }
      else if(command==='drag'){
        const [x1,y1,x2,y2,hold]=value.split(',').map(Number);
        x('mousemove','--window',win,x1*scale,y1*scale+menu);
        x('mousedown',1);
        try{
          for(let k=1;k<=12;k++){
            x('mousemove','--window',win,Math.round((x1+(x2-x1)*k/12)*scale),menu+Math.round((y1+(y2-y1)*k/12)*scale));
            await pause(16);
          }
          if(hold)await pause(hold);
        } finally { x('mouseup',1); }
      }
      else if(command==='extension'){
        const installed=(await c.api('card-extensions/defaults')).find(r=>r.id===extension.manifest.id);
        if(value==='preview')assert.equal(installed,undefined);
        else {
          assert.equal(installed?.name,extension.manifest.name);
          assert.equal(installed.enabled,false);
        }
        console.log('PASS extension',value);
      }
      else if(command==='dialog'){
        const active=()=>x('getactivewindow');
        const modal=active();
        assert.notEqual(modal,win,'file dialog did not open');
        const dir=path.join(c.dir,'chooser');
        const child=path.join(dir,'project');
        const file=path.join(dir,'example.md');
        fs.mkdirSync(dir,{recursive:true});
        fs.writeFileSync(file,'# test');
        if(value==='cancel'){
          x('key','Escape');
        }else{
          if(extension) {
            // A prior selection opens GTK's Recent virtual folder. Start from
            // a filesystem directory before entering an absolute path.
            x('key','alt+Home');
            await pause(350);
          }
          x('key','ctrl+l');
          await pause(260);
          x('key','ctrl+a');
          const selected=extension ? (value==='zip' ? extension.zip : extension.bundle) : (value==='child'?'project':value==='project'?dir:file);
          x('type','--clearmodifiers','--delay','13',selected);
          await pause(extension?710:460);
          if(extension) {
            // Confirm via GTK's Open control. Return can reach the newly
            // focused source tab in Electron and clear the selected path.
            const {WIDTH,HEIGHT}=Object.fromEntries(x('getwindowgeometry','--shell',modal).split('\n').map(line=>line.split('=')));
            x('mousemove','--window',modal,WIDTH-45,HEIGHT-25);
            await pause(200);
            x('click',1);
          } else x('key','Return');
        }
        await pause(extension?1150:630);
        if(value!=='cancel' && active()===modal){
          x('key','Return');
          await pause(500);
        }
        assert.equal(active(),win,'dialog did not return control');
        if(extension){
          console.log('PASS chooser',value);
          return;
        }
        const prefs=preferences();
        if(value==='attachment'){
          const [entry]=Object.values(prefs.creations);
          assert.deepEqual(entry?.files,[file]);
          assert.equal(prefs.last_workdir,child);
        }else if(value==='cancel'){
          assert.equal(prefs.last_workdir??null,null);
        }else{
          assert.equal(prefs.last_workdir,value==='child'?child:dir);
          if(value==='project')fs.mkdirSync(child);
        }
        console.log('PASS chooser', value);
      }
      else if(command==='paste-draft'){
        // Keep the X selection owner alive until the paste has finished.
        const draft=require('./creation-test.cjs').longDraft;
        const owner=spawn('python3',['-u','-c',
          'import gi,sys;gi.require_version("Gtk","3.0");from gi.repository import Gtk,Gdk;'+
          'board=Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD);board.set_text(sys.argv[1],-1);print("ready");Gtk.main()',draft],
          {env,stdio:['ignore','pipe','inherit']});
        const stopped=once(owner,'close');
        try{
          await Promise.race([once(owner.stdout,'data'),stopped.then(()=>{throw Error('no selection owner')})]);
          x('key','ctrl+v');
          await pause(1040);
        }finally{
          owner.kill();
          await stopped;
        }
      }
      else if(command==='long-title')await require('./topic-test.cjs').extendTitle(c,value==='on');
      else if(command==='copied'){
        const message=['blocks','table','body'].includes(value);
        assert(value==='history'||value==='install'||value==='reflow'||value==='title'||value==='partial'||value==='draft'||((patch||reader||message||value==='path'||value==='cwd'||value==='json')&&!electron));
        const data=readClipboard();
        if(value==='install'){
          const {agents}=await c.api('agents/installations');
          const command=agents.find(a=>a.id==='claude').install_command;
          assert(command);
          assert.equal(data,command);
        }else if(value==='history'){
          assert.match(data,/^[0-9]{3}$/);
          historyRows.push(Number(data));
          console.log('Terminal first row',Number(data));
        }else if(value==='reflow'){
          assert.equal(data,require('./tools-test.cjs').receipt);
        }else if(value==='title'){
          assert.equal(data,'验证局域网设备配对');
        }else if(value==='partial'){
          assert.equal(data,'验证局域');
        }else if(value==='draft'){
          assert.equal(data,require('./creation-test.cjs').longDraft);
        }else if(value==='path'){
          assert.equal(data,'CalaTerminal');
        }else if(message){
          assert.equal(data,require('./selection-fixture.cjs')[value]);
        }else if(value==='cwd'||value==='json'){
          const {requests}=await boardSnapshot(c);
          const {detail}=requests.find(r=>r.interaction.kind==='approval').interaction;
          if(value==='json')assert.equal(data,JSON.stringify(detail,null,2));
          else assert.equal(data,`"command": ${JSON.stringify(detail.command)},
  "cwd": ${JSON.stringify(detail.cwd)},`);
        }else if(reader){
          const expected=value==='word'?'订单':value==='keys'?reader.first+'\r\n':value==='wrap'?reader.first+'\r\n'+reader.second:reader.text;
          // GTK can normalize newlines. Check exact X11 bytes separately.
          const raw='import gi,sys;gi.require_version("Gtk","3.0");from gi.repository import Gtk,Gdk;sys.stdout.buffer.write(Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_contents(Gdk.Atom.intern("UTF8_STRING",False)).get_data())';
          const payload=execFileSync('python3',['-c',raw],{env,encoding:'utf8',timeout:5000});
          assert.equal(payload,expected);
          assert.equal(data.replaceAll('\r\n','\n'),expected.replaceAll('\r\n','\n'));
          console.log('PASS raw bytes',value,Buffer.byteLength(payload));
        }else if(value==='all'){
          assert.equal(data,patch.selection);
        }else if(value==='edge'){
          assert(data.includes(patch.rows[43])&&patch.selection.includes(data));
        }else{
          const expected=value==='lines'?patch.rows[0]+'\n'+patch.rows[1]:patch.rows[1];
          assert.equal(data,expected);
        }
        console.log('PASS clipboard',value,Buffer.byteLength(data),'bytes');
      }
      else if(command==='minimize')x('windowminimize','--sync',win);
      else if(command==='active'){assert.equal(x('getactivewindow'),win);console.log('PASS window active')}
      else if(command==='drop'){
        files??=require('./creation-test.cjs').trayFiles(c);
        const [start,end]=value.split(',').map(Number);
        execFileSync('python3',[path.join(__dirname,'x11-drop.py'),Number(geom.X)+643,Number(geom.Y)+menu+394,...files.slice(start,end)],{env,timeout:8000});
      }
      else if(command==='cancelled'){
        const state=preferences();
        assert.deepEqual(state.creations,{});
        console.log('PASS explicit cancellation cleared draft');
      }
      else if(command==='draft'||command==='remaining'){
        const state=preferences();
        const saved=Object.values(state.creations)[0];
        assert.equal(saved?.files.length,Number(value),'staged paths');
        assert.deepEqual(saved.files,command==='remaining'?files.slice(-Number(value)):files.slice(0,Number(value)));
        console.log('PASS external drop, persisted',value,'files in order');
      }
      else if(command==='match'){
        const [name,position]=value.split(',');
        const code = [
          'from PIL import Image',
          'import sys',
          'r=Image.open(sys.argv[1]).convert("RGB").crop((761,280,1153,847))',
          'def visible(top,bottom):',
          '    box=r.crop((0,top,r.width,bottom))',
          '    return sum(n for n,(R,G,B) in box.getcolors(1<<24) if R>=250 and 175<=G<=185 and 62<=B<=76)>18',
          'print("top" if visible(0,280) else "bottom" if visible(280,r.height) else "none")'
        ].join('\n');
        const actual=execFileSync('python3',['-c',code,path.join(out,'linux-'+name+'.png')],{encoding:'utf8'}).trim();
        assert.equal(actual,position,'visible current result '+name);
        console.log('PASS current result',name,actual);
      }
      else if(command==='selected'){
        const board=await boardSnapshot(c);
        const project=board.projects.find(p=>p.name===value);
        const state=preferences();
        const [draft]=Object.values(state.creations);
        assert.equal(draft?.project,project.id,'Return activates the focused project');
        assert.equal(draft.text,'feedback','Tab moves from the project trigger to the draft');
        console.log('PASS reverse Tab, forward wrap, Return and prompt focus');
      }
      else if(command==='prompt'){
        const board=await boardSnapshot(c);
        const task=board.tasks.find(t=>t.title==='核对退款金额');
        const {events}=await c.api('events?task_id='+task.id+'&tail=true');
        assert.equal(events.filter(e=>e.payload?.prompt===decodeURIComponent(value)).length,1);
        console.log('PASS composed message submitted once');
      }else if(command==='key')x('key','--clearmodifiers',value);
      else if(command==='type')x('type','--clearmodifiers','--delay','18',value==='url'?'http://127.0.0.1:'+server.address().port+'/checkout':decodeURIComponent(value));
      else if(command==='typed'){
        await c.until(()=>requests.includes('/edit/'+encodeURIComponent(value)));
        console.log('PASS embedded page received keyboard input',value||'(empty)');
      }else if(command==='processes'){
        // Check helper ownership independently of the client's /proc reader.
        const names=execFileSync('ps',['--ppid',String(app.pid),'-o','comm='],{encoding:'utf8'});
        assert.match(names,/WebKitWebProces/);
        assert.match(names,/WebKitNetworkPr/);
        console.log('PASS browser and network helpers belong to the test window');
      }else if(command==='chdir'){
        const target=path.join(c.dir,'documents-for-terminal-selection','CalaTerminal');
        fs.mkdirSync(target,{recursive:true});
        x('type','--clearmodifiers','--delay','14',"cd '"+target+"'");
        x('key','Return');
      }else if(command==='hold'||command==='release-early'){
        const modifiers=value==='split'?['ctrl','alt']:['ctrl'];
        const key=value==='split'?'d':'w';
        const early=command==='release-early';
        if(early)x('keydown',...modifiers,key);
        else x('keydown',[...modifiers,key].join('+'));
        try{
          await pause(value==='close'&&!early?1160:1150);
          if(early){
            x('keyup',...modifiers);
            await pause(130);
          }
        }finally{
          if(early){
            x('keyup',key);
            x('keyup',...modifiers);
          }else x('keyup',key,...modifiers.reverse());
        }
        return;
      }else if(command==='alt-init'){
        const probe=path.join(c.dir,'tty-events.py');
        fs.copyFileSync(path.join(__dirname,'x11-tty-events.py'),probe);
        x('type','--clearmodifiers','--delay','9','python3 '+probe);
        x('key','Return');
        return c.until(()=>fs.existsSync(path.join(c.dir,'tty-ready')));
      }else if(command==='alt-check'){
        const report=path.join(c.dir,'tty-result.json');
        await c.until(()=>fs.existsSync(report));
        const {events}=JSON.parse(fs.readFileSync(report));
        assert.deepEqual(events.map(s=>Buffer.from(s,'hex').toString()),['\x1b[A','\x1b[B']);
        console.log('PASS fullscreen PTY got exactly one up and one down arrow');
        return;
      }else if(command==='verify-page'){
        assert.deepEqual(historyRows,[206,171,206]);
        console.log('PASS Shift+PageUp and Shift+PageDown moved 35 rows and returned 206/171/206');
        return;
      }else if(command==='copied-row'){
        assert.equal(readClipboard(),value,'Unexpected offscreen clipboard for row '+value);
        console.log('PASS Ctrl+Shift+C copied selected offscreen row '+value);
        return;
      }else if(command==='copied-extended'){
        const wide=value==='first'||value==='second';
        const expected=wide?(value==='first'?'界':'文'):Array.from({length:35},(_,n)=>String(Number(value)+n)+'\n').join('');
        const data=readClipboard();
        if(data!==expected)console.log('Shape',value,Array.from(data).length,data.split('\n').length,data.endsWith('\n'));
        assert.equal(data,expected,'Unexpected clipboard during Shift click, '+value);
        if(wide)console.log('PASS Shift click on second cell copied exactly one wide character '+value);
        else console.log('PASS Shift click copied exactly 35 hard lines starting at '+value+' including the final newline');
        return;
      }else if(command==='grid'){
        const file=path.join(c.env.HOME,'grid-'+value);
        fs.rmSync(file,{force:true});
        const [rows,cols]={single:[36,53],half:[36,24],third:[35,23]}[value];
        x('type','--clearmodifiers','--delay','18','stty size > ~/grid-'+value);
        x('key','Return');
        await c.until(()=>fs.existsSync(file)&&fs.readFileSync(file,'utf8').trim());
        const result=fs.readFileSync(file,'utf8').trim().split(/\s+/).map(Number);
        console.log('PTY',value,...result);
        assert.deepEqual(result,[rows,cols],value);
        console.log('PASS PTY',value,...result);
      }else if(command==='receipt'||command==='wide'){
        // Send the actual UTF-8 bytes through the shell without changing the
        // keyboard layout of this X11 display.
        const bytes=Buffer.from(command==='wide'?'界文A':require('./tools-test.cjs').receipt);
        const escaped=Array.from(bytes,b=>'\\x'+b.toString(16).padStart(2,'0')).join('');
        x('type','--clearmodifiers','--delay',command==='wide'?10:5,"printf '\\e[3J\\e[2J\\e[H"+escaped+"\\n'");
        x('key','Return');
      }else if(command==='history'){
        x('type','--clearmodifiers','--delay','14',"printf '\\e[3J\\e[2J\\e[H'; for i in {001..240}; do echo $i; done");
        x('key','Return');
      }else if(command==='shell'){
        const file=path.join(c.dir,'terminal-receipt');
        assert(!fs.existsSync(file));
        x('type','--clearmodifiers','--delay','14',"printf '01234i_W\\n' | tee '"+file+"'");
        x('key','Return');
        await c.until(()=>fs.existsSync(file)&&fs.readFileSync(file,'utf8')==='01234i_W\n');
        x('key','ctrl+l');
        console.log('PASS terminal command and exact output');
      }else if(command==='click'||command==='shift-click'||command==='move'||command==='wheel'||command==='double'){
        const [a,b,d]=value.split(',');
        x('mousemove','--window',win,a*scale,b*scale+menu);
        if(command==='click')x('click','1');
        if(command==='shift-click'){
          x('keydown','Shift_L');
          try{x('click','1')}finally{x('keyup','Shift_L')}
          return pause(360);
        }
        if(command==='double')x('click','--repeat','2','--delay','70','1');
        if(command==='wheel')x('click','--repeat',Math.abs(Number(d)),'--delay','34',Number(d)>0?'4':'5')
      }else if(command==='served')assert(requests.includes('/checkout'),'page path was not requested');
      else{
        assert.match(command,/^[\w-]+$/);
        await pause(330);
        const file=path.join(out,(electron?'linux-electron-':'linux-')+command+'.png');
        let screen=pure?process.env.DISPLAY:env.DISPLAY;
        let left=+geom.X,top=+geom.Y+menu;
        if(env.CALA_TEST_WESTON_DISPLAY){
          // XWayland is rootless. Include child views in the nested compositor output.
          screen=env.CALA_TEST_WESTON_DISPLAY;
          const parent=execFileSync('xdotool',['search','--onlyvisible','--class','Weston Compositor'],{encoding:'utf8',env:{...env,DISPLAY:screen}}).trim().split('\n')[0];
          const pos=execFileSync('xwininfo',['-display',screen,'-id',parent],{encoding:'utf8'});
          left+=Number(pos.match(/Absolute upper-left X:\s*(-?\d+)/)[1]);
          top+=Number(pos.match(/Absolute upper-left Y:\s*(-?\d+)/)[1]);
        }
        execFileSync('python3',['-c','from PIL import ImageGrab; import sys; x,y,w,h=map(int,sys.argv[1:5]);ImageGrab.grab(bbox=(x,y,x+w,y+h),xdisplay=sys.argv[5]).save(sys.argv[6])',left,top,geom.WIDTH,+geom.HEIGHT-menu,screen,file]);
        console.log(['draft-return','term-start','term-end','race-check'].includes(command)?'checkpoint':'scene',command)
      }
      await pause(140)
    }
    for(const step of restart===-1?steps:steps.slice(0,restart))await act(step);
    if(restart!==-1&&!quit)assert(files);
    assert.equal(app.exitCode,quit?0:null);
    if(process.argv.includes('served'))console.log('PASS real Core port preview');
  }finally{
    if(app.exitCode===null&&app.signalCode===null){
      try{x('key','ctrl+q')}catch{}
      await Promise.race([pause(1000),done]);
      if(app.exitCode===null&&app.signalCode===null)app.kill();
      await done;
    }
    server.closeAllConnections();server.close()
  }
  if(restart!==-1){
    await run(c,steps.slice(restart+1),{files,patch});
    console.log('PASS restored after relaunch');
  }
}
process.env.CALA_DESKTOP_BENCH='1';
async function measureStream(c) {
  const {proxyFor}=require('./stream.cjs');
  const task=(await boardSnapshot(c)).tasks.find(t=>t.title==='核对退款金额');
  const {server,result}=proxyFor(c,task.id);
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  try{
    const env={...c.env,CALA_URL:'http://127.0.0.1:'+server.address().port};
    await run({...c,env});
    const sample=result();
    console.log('PASS Linux stream',sample.p50,sample.p95,sample.resume,sample.requests.length);
    fs.writeFileSync(path.join(c.out,electron?'linux-electron-stream.json':'linux-stream.json'),JSON.stringify(sample,null,2)+'\n');
  }finally{
    server.close();server.closeAllConnections();
  }
}
withCore(process.argv.includes('topic-submitted')?pairedTopic:process.argv[2]==='geometry'?geometry:process.env.CALA_TEST_STREAM?measureStream:run).catch(e=>{console.error(e);process.exitCode=1});

