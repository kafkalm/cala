const path = require('node:path');
const fs = require('node:fs');
const {withCore,scrollbarArgs} = require('./core.cjs');
async function electron({root,dir,env,out},capture,scale=2) {
  if(process.env.NATIVE_ONLY==='1')throw Error('This case requires Electron. Run it without --native.');
  const { _electron } = require('../../crates/cala-core/browser/node_modules/playwright-core');
  const profile = path.join(dir,'electron');
  fs.mkdirSync(profile,{recursive:true});
  if(!process.env.SETUP) fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
  // A detached reference checkout keeps Electron out of the GPUI product.
  const desktop=path.resolve(process.env.CALA_REFERENCE_DESKTOP || path.join(root,'desktop'));
  const app = await _electron.launch({executablePath:require(path.join(desktop,'node_modules/electron')),args:[desktop,...scrollbarArgs(),'--user-data-dir='+profile,'--force-device-scale-factor='+scale,...(process.platform==='linux'?['--lang=zh-CN']:[])],env});
  try {
    let page=await app.firstWindow();
    // On macOS Chromium can resolve Downloads outside HOME. Keep even
    // attachment clicks inside the temporary profile.
    const downloads=path.join(env.HOME,'Downloads');
    fs.mkdirSync(downloads,{recursive:true});
    await app.evaluate(({app,BrowserWindow},folder)=>{
      app.setPath('downloads',folder);
      const session=BrowserWindow.getAllWindows()[0].webContents.session;
      session.setDownloadPath(folder);
      session.on('will-download',(_event,item)=>{
        item.setSavePath(folder+'/'+item.getFilename().split(/[\\/]/).pop());
      });
    },downloads);
    page.setDefaultTimeout(5000);
    const one=sel=>page.locator(sel).first();
    await page.waitForLoadState('domcontentloaded');
    let size;
    async function resize(width,height){
      size={width,height};
      await app.evaluate(({BrowserWindow},{width,height})=>BrowserWindow.getAllWindows()[0].setContentSize(width,height),size);
      await page.waitForFunction(({width,height})=>innerWidth===width&&innerHeight===height,size);
    }
    // GTK adds its menu while mounting the first window. Wait for a usable
    // window before asking Electron for a particular content height.
    if(process.platform==='linux')await one(process.env.SETUP?'.setup-page':'.board-new-topic').waitFor();
    await resize(1440,868);
    async function open(theme='light'){
      await page.evaluate(theme=>{localStorage.setItem('cala.workspace.locale','zh-CN');localStorage.setItem('cala.workspace.theme',theme)},theme);
      await page.reload();
      await one(process.env.SETUP?'.setup-page':'.board-new-topic').waitFor();
      await page.mouse.move(5,3);
    }
    const shot=async(name,hover=false,settle=650,animations='disabled')=>{
      if(!hover)await page.mouse.move(5,3);
      await page.waitForTimeout(settle);
      const file=path.join(out,'electron-'+name);
      // Match the native scene's physical resolution. Both images use the
      // same 2 x 2 reduction in screen_metrics, including photos and text.
      const pixels = await page.screenshot({path:file+'.png',scale:'device',animations});
      if (pixels.readUInt32BE(16)!==size.width*scale || pixels.readUInt32BE(20)!==size.height*scale)
        throw new Error('Unexpected capture size for '+name);
      const tree=await page.evaluate(()=>Array.from(document.querySelectorAll('body *')).flatMap(el=>{
        const {x,y,width,height}=el.getBoundingClientRect(),s=getComputedStyle(el);
        if(!width||!height||y>innerHeight||x>innerWidth||el.closest('svg')&&el.tagName!='svg')return [];
        return [[el.tagName,el.getAttribute('class')?.slice(0,85), ...[x,y,width,height].map(Math.round), el.getAttribute('aria-label')||el.title||el.innerText?.slice(0,38),s.fontSize,s.fontWeight,s.color,s.backgroundColor,s.padding,s.borderRadius,[x,y,width,height],s.lineHeight,s.borderColor]]
      }));
      fs.writeFileSync(file+'.json',JSON.stringify(tree));
      // Measure after the screenshot, since the system decision can change
      // when the user switches pointing device between launches.
      const gutter=await page.evaluate(()=>{
        const probe=document.createElement('div');
        probe.style.cssText='position:fixed;visibility:hidden;width:100px;height:100px;overflow:scroll;scrollbar-width:thin;border:0';
        document.body.append(probe);
        const pixels=probe.offsetWidth-probe.clientWidth;
        probe.remove();
        return pixels;
      });
      console.log('scrollbars overlay='+(gutter===0)+' thin='+gutter);
      console.log('captured',name);
    };
    async function reopen() {
      const closed = page.waitForEvent('close');
      await app.evaluate(({BrowserWindow}) => BrowserWindow.getAllWindows()[0].close());
      await closed;
      const opened = app.waitForEvent('window', {timeout:10000});
      // Use the same activate listener as a click on the Mac Dock icon.
      await app.evaluate(({app}) => app.emit('activate'));
      page = await opened;
      page.setDefaultTimeout(5000);
      await one('.board-new-topic').waitFor({timeout:12000});
      await resize(size.width,size.height);
      return page;
    }
    await capture({app,page,one,open,shot,resize,reopen});
  } finally { await app.close() }
}
async function reference({page,one,open,shot}) {
  for(const theme of ['light','dark']){
    await open(theme);
    await shot((process.env.SETUP?'setup-':process.env.EMPTY?'empty-':'board-')+theme);
  }
  if(process.env.SETUP||process.env.EMPTY)return;
  await open();
  const click=async(s)=>one(s).click();
  const esc=async()=>{await page.keyboard.press('Escape');await page.waitForTimeout(350)};
  for(const [sel,key] of [['.board-new-topic','topic'],['.notification-trigger','notifications'],['.bot-trigger','bot'],['.sidebar-user-settings','settings']]){
    await click(sel);await shot(key);
    if(key==='settings'){
      for(let i=2;i<=7;i++){
        await page.locator('.settings-navigation button').nth(i).click();
        if(i===5)await page.locator('.am-installed .am-detect[aria-busy=false]').waitFor();
        await shot('settings-'+i);
      }
      await click('.settings-back');
    }else await esc();
  }
  await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
  await shot('project');
  await click('[data-stage=SHIPPED] .board-task-link');
  await shot('session');
  await click('.session-back');
  // Match the GPUI sequence. Wait for session focus restoration before ⌘K.
  await page.waitForTimeout(420);
  await page.keyboard.press('Meta+k');
  await shot('search');
  if (!await page.evaluate(()=>document.activeElement?.tagName==='INPUT'))
    throw Error('Workspace search lost keyboard focus');
}
module.exports={electron,reference};
if(require.main===module) withCore(async opts=>{
  const data=await opts.api('workspace/spaces/personal/snapshot?cards=true');
  for(const [name,value] of Object.entries({board:data,spaces:await opts.api('spaces')}))
    fs.writeFileSync(path.join(opts.out,name+'.json'),JSON.stringify(value,null,2));
  await electron(opts,reference)
}).catch(e=>{console.error(e);process.exitCode=1});
