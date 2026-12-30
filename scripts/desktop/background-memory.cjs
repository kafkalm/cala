// Measure ordered-out macOS windows without Playwright focus emulation.
// The reference is the unmodified Electron app in CALA_REFERENCE_DESKTOP.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {once} = require('node:events');
const {spawn} = require('node:child_process');
const {createInterface} = require('node:readline');
const {setTimeout: wait} = require('node:timers/promises');
const desktop = process.env.CALA_REFERENCE_DESKTOP;
const turns = Number(process.env.TURNS || 120);
const idle = 5000;

async function reference() {
  const {app} = require('electron');
  const loaded = once(app, 'browser-window-created');
  require(path.join(desktop, 'main.cjs'));
  const [, win] = await loaded;
  const web = win.webContents;
  win.setContentSize(1440, 868);
  await once(web, 'did-finish-load');
  await web.executeJavaScript("localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme','light')");
  const ready = once(web, 'did-finish-load');
  web.reload();
  await ready;
  await wait(2100);
  await web.executeJavaScript("[...document.querySelectorAll('.project-name')].find(e=>e.textContent.trim()==='Checkout').click()");
  await wait(400);
  await web.executeJavaScript("document.querySelector('[data-stage=SHIPPED] .board-task-link').click()");
  await wait(2100);
  const last = JSON.stringify('核对退款记录 #'+turns);
  assert.ok(await web.executeJavaScript("document.querySelector('.session-scroll').innerText.includes("+last+")"));
  win.hide();
  await wait(idle);
  // The renderer can still report visible for a hidden BrowserWindow on
  // a locked Mac. Preserve both observations rather than inferring either.
  const page = await web.executeJavaScript("({active:document.hasFocus(),visible:document.visibilityState==='visible'})");
  const window = {active:win.isFocused(), visible:win.isVisible(), page};
  const processes = app.getAppMetrics().map(p=>[p.pid,p.type]);
  console.log('hidden '+JSON.stringify({window,processes}));
  await wait(1800);
  app.quit();
}

async function run(ctx) {
  const {longSession,sample} = require('./performance.cjs');
  const {scrollbarArgs} = require('./core.cjs');
  const task = await longSession(ctx, turns);
  for (let trial=1; trial<=Number(process.env.TRIALS||3); trial++) {
    for (const client of trial%2 ? ['GPUI','Electron'] : ['Electron','GPUI']) {
      const gpui = client==='GPUI';
      const profile = fs.mkdtempSync(path.join(ctx.dir,'profile-'));
      const env = {...ctx.env, CALA_REFERENCE_DESKTOP:desktop, TURNS:String(turns)};
      if (gpui) {
        fs.writeFileSync(path.join(env.CALA_DATA_DIR,'desktop.json'),JSON.stringify({installed:true,theme:'light',locale:'zh-CN'}));
      } else fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
      const bin = gpui ? path.join(ctx.root,'target/release/examples/capture') : require(path.join(desktop,'node_modules/electron'));
      const args = gpui ? ['wait=650','wait=1450','click=68,350','wait=400','click=1152,300','wait=420','wait=1680',
        'until=task_id:'+task.id,'anchor=end','native=hide','idle='+idle,'window=state','probe=hidden'] :
        [__filename,'--user-data-dir='+profile,'--force-device-scale-factor=2'];
      const child = spawn(bin,[...args,...scrollbarArgs()],{env,cwd:ctx.dir,stdio:['ignore','pipe','inherit'],timeout:45000});
      const close = once(child,'close');
      let reading;
      try {
        for await (const line of createInterface({input:child.stdout})) {
          if (line.startsWith('ASSERT FAILED')) throw Error(line.split(', view ')[0]);
          if (gpui && line.startsWith('active ')) {
            reading={window:{active:line.includes('active true'),visible:line.includes('visible true')},processes:[[child.pid,client]]};
          }
          if (!gpui && line.startsWith('hidden ')) reading=JSON.parse(line.slice(7));
          if (gpui ? line==='probe hidden' : line.startsWith('hidden ')) {
            assert.equal(reading.window.active,false);
            assert.equal(reading.window.visible,false);
            assert.ok(reading.processes.length >= (gpui ? 1 : 3));
            sample({...ctx,trial,client},'hidden',reading.processes.filter(([pid])=>pid!==ctx.corePid),reading.window);
          }
        }
        assert.equal((await close)[0],0);
        assert.ok(reading);
      } finally {
        if(child.exitCode===null&&child.signalCode===null){child.kill();await close}
      }
    }
  }
}
if(process.versions.electron) {
  reference().catch(e=>{console.error(e);require('electron').app.exit(1)});
} else {
  assert.equal(process.platform,'darwin');
  assert.ok(path.isAbsolute(desktop),'Set CALA_REFERENCE_DESKTOP to an absolute path');
  process.env.PROFILE='release';
  process.env.CALA_DESKTOP_BENCH='1';
  require('./core.cjs').withCore(run).catch(e=>{console.error(e);process.exitCode=1});
}
