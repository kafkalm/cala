const labels=require('../desktop/src/i18n/locales/zh-CN.json');
// Exercise shared features through the controls actually present on each surface.
const assert=require('node:assert/strict');
const {execFileSync}=require('node:child_process');
const path=require('node:path');
const fs=require('node:fs');

// Drop exactly one transport request. All successful operations still hit the real Core.
async function interrupt(p,electron,mobile,pathPart,bodyText='',method=''){
 if(mobile){
   const url='**'+pathPart+'*';
   const handle=async route=>{
     if(method&&route.request().method()!==method)return route.continue();
     if(!(route.request().postData()||'').includes(bodyText))return route.continue();
     await route.abort('failed');await p.unroute(url,handle);
   };
   await p.route(url,handle);
 }else{
   await electron.evaluate((_,{pathPart,bodyText,method})=>{
     const original=globalThis.fetch;
     globalThis.fetch=function(url,init){
       if((!method||init?.method===method)&&String(url).includes(pathPart)&&String(init?.body||'').includes(bodyText)){
         globalThis.fetch=original;
         return Promise.reject(new Error('Connection interrupted'));
       }
       return original.call(this,url,init);
     };
   },{pathPart,bodyText,method});
 }
}

// Hold the transport until the UI has rendered its in-flight state.
async function holdRequest(p,electron,mobile,suffix){
 if(mobile){
   let release;
   const gate=new Promise(resolve=>{release=resolve});
   const url='**'+suffix;
   await p.route(url,async route=>{await gate;await route.continue()},{times:1});
   return release;
 }
 await electron.evaluate((_,suffix)=>{
   const original=globalThis.fetch;
   globalThis.fetch=async function(url,init){
     if(!String(url).endsWith(suffix))return original.call(this,url,init);
     globalThis.fetch=original;
     await new Promise(resolve=>{globalThis.releaseFixtureRequest=resolve});
     return original.call(this,url,init);
   };
 },suffix);
 return ()=>electron.evaluate(()=>{globalThis.releaseFixtureRequest();delete globalThis.releaseFixtureRequest});
}

async function settingsJourney(p,mobile,project,api,electron,dir){
 const button=name=>p.getByRole('button',{name,exact:true});
 if(mobile)await button('设置').click();
 else {
   await button('新建项目分组').click();
   const group=p.getByRole('dialog');
   await group.locator('input[name=group-name]').fill('Interaction group');
   await group.locator('.emoji-trigger').click();
   await p.locator('.emoji-grid button').nth(2).click();
   await group.locator('button[type=submit]').click();
   await button('Interaction group').click();
   const navProject=p.locator('[data-project-nav="'+project.id+'"]:visible');
   await navProject.press('Shift+F10');
   await p.getByRole('menuitem',{name:'移动到分组'}).press('ArrowRight');
   await p.keyboard.press('Escape');
   await p.getByRole('menuitem',{name:'移动到分组'}).waitFor();
   await p.keyboard.press('Escape');
   await navProject.press('Shift+F10');
   await p.getByRole('menuitem',{name:'移动到分组'}).press('ArrowRight');
   await p.getByRole('menuitemradio',{name:/Interaction group/}).click();
   await p.waitForFunction(id=>document.activeElement?.dataset.projectNav===id,project.id);
   assert.equal(await button('Interaction group').getAttribute('aria-expanded'),'true');
   await navProject.press('Enter');
   await button('Interaction group').press('Space');
   await navProject.waitFor({state:'hidden'});
   assert.equal(await button('Interaction group').getAttribute('data-current'),'true');
   await button('Interaction group').press('Enter');
   await navProject.waitFor();
   assert.equal(await navProject.getAttribute('aria-current'),'page');
   const collapse=p.locator('.project-toggle');
   await collapse.press('Space');
   assert.equal(await collapse.getAttribute('aria-expanded'),'false');
   assert.ok(await collapse.evaluate(el=>el===document.activeElement));
   await collapse.press('Space');
   await p.locator('.project-move-notice button').click();
   await p.waitForFunction(id=>document.activeElement?.dataset.projectNav===id,project.id);
   assert.equal(await navProject.evaluate(el=>el.closest('.project-group')===null),true);
   const db=path.join(dir,'core','cala.sqlite');
   const radar=p.locator('.board-radar:visible');
   assert.equal(await radar.getAttribute('aria-label'),labels.radarLabel);
   assert.equal(await radar.innerText(),'');
   const iconBefore=await radar.locator('svg').boundingBox();
   execFileSync('sqlite3',[db,`WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<85)
     INSERT INTO radar_findings(id,project,title,kind,auto_start) SELECT 'review-'||i,'${project.id}','Review finding '||i,'issue',0 FROM n`]);
   await radar.getByText('85',{exact:true}).waitFor();
   assert.deepEqual(await radar.locator('svg').boundingBox(),iconBefore);
   await navProject.press('Shift+F10');
   await p.getByRole('menuitem',{name:labels.radarLabel,exact:true}).click();
   const findings=p.locator('.radar-list-pane .radar-scroll');
   await findings.getByText('Review finding 85',{exact:true}).waitFor();
   await findings.evaluate(node=>node.scrollTop=node.scrollHeight);
   await p.waitForFunction(()=>document.querySelector('.radar-list-pane .radar-scroll').scrollHeight>5000);
   await findings.evaluate(node=>node.scrollTop=4100);
   const finding=findings.getByText('Review finding 33',{exact:true});
   await finding.click();
   const listOffset=await findings.evaluate(node=>node.scrollTop);
   const pendingCount=p.locator('.radar-tabs [aria-selected=true] span');
   assert.equal(await pendingCount.innerText(),'85');
   const releaseArchive=await holdRequest(p,electron,false,'/findings/review-33/archive');
   try{
     await p.locator('.radar-detail').getByRole('button',{name:'归档',exact:true}).click();
     await findings.getByText('Review finding 32',{exact:true}).click();
   }finally{await releaseArchive()}
   await finding.waitFor({state:'detached'});
   await p.locator('.radar-detail').getByRole('heading',{name:'Review finding 32',exact:true}).waitFor();
   assert.equal(await pendingCount.innerText(),'84');
   await p.screenshot({path:path.join(dir,'radar-archive.png'),animations:'disabled',scale:'css'});
   assert.ok(Math.abs(await findings.evaluate(node=>node.scrollTop)-listOffset)<90);
   await button('撤销归档').click();
   await finding.waitFor();
   assert.equal(await pendingCount.innerText(),'85');
   assert.ok(Math.abs(await findings.evaluate(node=>node.scrollTop)-listOffset)<90);
   await findings.getByText('Review finding 32',{exact:true}).click();
   await p.locator('.radar-detail').getByRole('button',{name:'启动 Topic',exact:true}).click();
   await p.locator('.goto-located').filter({hasText:'Review finding 32'}).waitFor();
   await radar.getByText('84',{exact:true}).waitFor();
   console.log('desktop Radar archive, restore and open Topic on second page');
   await p.locator('.new-project-pill').click();
   const form=p.locator('.project-setup');
   await form.getByText(labels.cloneFromUrl).click();
   await form.getByText(labels.parentFolder,{exact:true}).waitFor();
   await form.locator('#project-url').fill('git@github.com:owner/atlas.git');
   assert.equal(await form.locator('#new-project-name').inputValue(),'atlas');
   await form.locator('#project-url').fill('invalid-url');
   await form.locator('footer .settings-primary').click();
   await form.getByText(labels.invalidRepository).waitFor();
   assert.equal(await form.locator('#project-url').inputValue(),'invalid-url');
   await form.getByText(labels.extensionDirectory).click();
   await form.locator('#new-project-name').fill('Cala Test 2');
   await form.locator('.emoji-trigger').click();
   const emojis=p.locator('.emoji-grid button');
   const before=await emojis.count();
   await p.locator('.emoji-results').evaluate(node=>node.scrollTop=node.scrollHeight);
   await p.waitForFunction(n=>document.querySelectorAll('.emoji-grid button').length>n,before);
   const icon=await emojis.nth(3).innerText();
   await emojis.nth(3).click();
   // Core returns the saved project. A failed list refresh must not invite a duplicate submission.
   await interrupt(p,electron,false,'/snapshot');
   await form.locator('footer .settings-primary').click();
   const created=p.locator('[data-project-nav]:visible').filter({hasText:'Cala Test 2'});
   await created.and(p.locator('[aria-current=page]:focus')).waitFor();
   assert.ok((await created.innerText()).includes(icon),'new project should retain its chosen icon');
   await p.locator('.sidebar-user-settings').click();
 }
 await p.getByRole('button',{name:/运行中发送/}).click();
 await p.getByRole('menuitemradio',{name:labels.queueAfterThisTurn}).click();
 if(mobile){
   const settings=p.locator('.settings-preferences');
   assert.equal(await settings.getByText(labels.terminalTheme).count(),0);
   assert.equal(await settings.getByText(labels.cardExtensions).count(),0);
   const advanced=settings.locator('.settings-advanced');
   assert.equal(await advanced.evaluate(el=>el.open),false);
   await p.screenshot({path:path.join(dir,'mobile-preferences.png'),animations:'disabled',scale:'css'});
   await advanced.locator('summary').tap();
   await p.screenshot({path:path.join(dir,'mobile-preferences-expanded.png'),animations:'disabled',scale:'css'});
   await advanced.getByRole('button',{name:labels.connections,exact:true}).tap();
   const connections=p.locator('.connections-page');
   await connections.locator('.connector-card .settings-identity').first().waitFor();
   const extensions=await api('/v1/extensions');
   for(const [i,service] of ['feishu','slack'].entries()){
     const card=connections.locator('.connector-card').nth(i);
     await card.getByText(labels.installed,{exact:true}).waitFor();
     assert.equal(await card.getByText(extensions[service].current,{exact:true}).count(),0);
     assert.equal(await card.locator('.connector-remove,.connector-toggle,.am-add-button,.am-source-title,.install-actions button').count(),0);
   }
   const size=p.viewportSize();
   for(const width of [320,1180]){
     await p.setViewportSize({width,height:size.height});
     assert.ok(await connections.evaluate(el=>el.scrollWidth<=el.clientWidth));
     assert.equal(await connections.locator('.connector-remove,.connector-toggle,.am-add-button,.am-source-title,.install-actions button').count(),0);
   }
   await p.setViewportSize(size);
   await connections.locator('.settings-refresh').tap();
   await p.screenshot({path:path.join(dir,'mobile-connection-status.png'),animations:'disabled',scale:'css'});
   await p.locator('.settings-back').click();
   await advanced.getByRole('button',{name:labels.projects,exact:true}).click();
   const list=p.locator('.settings-project-list');
   await p.locator('.settings-project-search input').fill(project.name);
   await list.locator('.project-summary').filter({hasText:project.name,hasNotText:'Cala Test 2'}).first().waitFor();
   assert.equal(await list.locator('button').count(),0);
   await p.locator('.settings-back').click();
   await p.locator('.settings-back').click();
   return;
 }
 const nav=p.locator('.settings-navigation');
 await nav.getByRole('button',{name:'Space',exact:true}).click();
 const details=p.getByRole('form',{name:'Space 基本信息'});
 const spaceIcon=details.locator('.emoji-trigger');
 const switcherIcon=p.locator('.space-switcher .space-icon');
 assert.equal(await spaceIcon.innerText(),await switcherIcon.innerText());
 await spaceIcon.click();
 const chosen=p.locator('.emoji-grid button').nth(4),symbol=await chosen.innerText();
 await chosen.click();
 assert.equal(await details.locator('button[type=submit]').count(),0);
 await switcherIcon.filter({hasText:symbol}).waitFor();
 await details.locator('input').fill('Unsaved name');
 await button('选择继承').click();
 await p.getByRole('button',{name:labels.choose,pressed:true}).waitFor();
 assert.equal(await p.getByText('连接已更新',{exact:true}).count(),0);
 assert.equal(await details.locator('input').inputValue(),'Unsaved name');
 assert.equal(await details.getByRole('status').count(),0);
 await button('全部继承').click();
 await nav.getByRole('button',{name:'设备',exact:true}).click();
 await p.locator('.device-git-row[aria-busy=false]').getByText('Git',{exact:true}).waitFor();
 if(process.platform==='darwin')await p.getByText('cua-driver',{exact:true}).waitFor();
 const worktrees=p.locator('.worktree-settings');
 const rootField=worktrees.locator('#worktree-root');
 const originalRoot=await rootField.inputValue();
 await rootField.fill('relative/folder');
 await rootField.press('Enter');
 await worktrees.locator('form').getByRole('alert').filter({hasText:labels.enterAnAbsolutePath}).waitFor();
 assert.equal(await rootField.getAttribute('aria-invalid'),'true');
 assert.equal(await rootField.inputValue(),'relative/folder');
 await rootField.press('Escape');
 assert.equal(await rootField.inputValue(),originalRoot);
 const fetchToggle=worktrees.getByRole('switch');
 const beforeFetch=await fetchToggle.isChecked();
 const confirmFetch=await holdRequest(p,electron,false,'/v1/git/worktrees');
 await fetchToggle.press('Space');
 try{
   await fetchToggle.and(p.locator('[aria-busy=true]:focus')).waitFor();
   assert.equal(await fetchToggle.isChecked(),beforeFetch);
   await p.keyboard.press('Space');
 }finally{await confirmFetch()}
 await fetchToggle.and(p.locator('[aria-checked="'+!beforeFetch+'"]:focus')).waitFor();
 await fetchToggle.press('Space');
 await fetchToggle.and(p.locator('[aria-checked="'+beforeFetch+'"]:focus')).waitFor();
 const cleanup=worktrees.locator('.worktree-cleanup');
 await cleanup.getByText(labels.cleanupSnapshot,{exact:true}).waitFor();
 const policy=await api('/v1/git/worktrees');
 const picker=cleanup.locator('.agent-picker-trigger');
 const originalPolicy=await picker.innerText();
 await picker.click();
 await p.getByRole('menuitemradio',{name:labels.cleanupArchiveOnly}).click();
 await worktrees.locator('.worktree-cleanup[aria-busy=false]').waitFor();
 assert.equal((await api('/v1/git/worktrees')).cleanup_minutes,0);
 await picker.click();
 await p.getByRole('menuitemradio',{name:originalPolicy,exact:true}).click();
 await worktrees.locator('.worktree-cleanup[aria-busy=false]').waitFor();
 assert.equal((await api('/v1/git/worktrees')).cleanup_minutes,policy.cleanup_minutes);
 const summary=worktrees.locator('.worktree-summary');
 await summary.press('Enter');
 await worktrees.locator('.worktree-chart,.worktree-empty').first().waitFor();
 await summary.press('Enter');
 await worktrees.locator('.worktree-summary[aria-expanded=false]').waitFor();
 const sameHost='Checklist dual grant';
 for(let i=0;i<2;i++){
   const invite=await api('/v1/pairing/invites',{local_url:'http://127.0.0.1:43921'});
   await api('/v1/pairing/claim',{code:invite.qr_payload.code,device_name:sameHost,host_id:'447088a3-e707-4f39-8f6d-0c69351f6ff3'});
 }
 const grants=async()=>(await api('/v1/devices')).devices.filter(d=>d.name===sameHost);
 const pair=await grants();
 assert.equal(pair.length,2);
 await button('刷新设备').click();
 await p.locator('.device-map-branch button').filter({hasText:sameHost}).click();
 await button('撤销对方访问').click();
 await interrupt(p,electron,false,'/v1/devices/'+pair[1].id,'','DELETE');
 const revoke=button('撤销对方访问 · '+sameHost);
 await revoke.click();
 await p.locator('.device-selected [role=alert]').waitFor();
 assert.deepEqual((await grants()).map(g=>g.id),[pair[1].id]);
 await revoke.click();
 await p.locator('.device-selected').waitFor({state:'detached'});
 assert.equal((await grants()).length,0);
 console.log('desktop partial revoke and retry');
 await button('重新检测').click();
 const advanced=p.locator('.device-advanced summary');
 await advanced.focus();
 await advanced.press('Space');
 if(process.platform==='darwin'){
   const info=button(labels.aboutKeepAwake);
   const popup=p.getByRole('dialog',{name:labels.aboutKeepAwake});
   const awake=p.getByRole('switch',{name:labels.keepAwake});
   const saved=async()=>(await api('/v1/devices')).keep_awake.enabled;
   await info.press('Enter');
   await popup.waitFor();
   assert.ok(await awake.isChecked());
   await p.keyboard.press('Escape');
   await popup.waitFor({state:'hidden'});
   assert.ok(await info.evaluate(el=>el.matches(':focus')));
   await interrupt(p,electron,false,'/v1/device/keep-awake','','PUT');
   await awake.press('Space');
   const error=p.locator('.keep-awake [role=alert]');
   await error.waitFor();
   assert.ok(await awake.isChecked() && await saved());
   await error.getByRole('button',{name:labels.retry}).click();
   await p.locator('.keep-awake [aria-checked=false][aria-busy=false]').waitFor();
   assert.equal(await saved(),false);
   await awake.click();
   await p.locator('.keep-awake [aria-checked=true][aria-busy=false]').waitFor();
   assert.ok(await saved());
 }else assert.equal(await p.locator('.keep-awake').count(),0);
 const scanner=p.locator('form').filter({has:p.locator('input[name=concurrency]')}).first();
 const value=(await scanner.locator('input').inputValue())==='2'?'3':'2';
 await scanner.locator('input').fill(value);
 await advanced.press('Enter');
 await scanner.waitFor({state:'hidden'});
 await advanced.click();
 assert.equal(await scanner.locator('input').inputValue(),value);
 const column=await scanner.locator('input').evaluate(el=>el.getBoundingClientRect().left);
 assert.equal(await scanner.getByRole('button',{name:'保存'}).count(),0);
 await scanner.locator('.scanner-saved').waitFor();
 assert.equal(await scanner.locator('input').evaluate(el=>el.getBoundingClientRect().left),column);
 await button('添加设备').click();
 await button('通过 SSH 连接').click();
 await p.getByLabel('SSH 主机').fill('invalid option');
 await p.locator('.remote-form .settings-primary').click();
 await p.locator('.remote-connect [role=alert]').waitFor();
 await button('关闭').click();
 const gateway=await api('/v1/providers',{kind:'api',source:'custom',protocol:'openai-responses',
   name:'Offline gateway',base_url:'http://127.0.0.1:43921/no-catalog',api_key:'fixture-only'});
 await nav.getByRole('button',{name:'Agent',exact:true}).click();
 const agentPanel=p.locator('.agent-models-page .am-installed');
 await agentPanel.locator('.am-row').first().waitFor();
 await agentPanel.evaluate(panel=>{
   const rect=el=>el.getBoundingClientRect();
   let column;
   for(const row of panel.querySelectorAll('.am-row')){
     const version=row.querySelector('.agent-version-changes:not(:empty)');
     if(version&&Math.abs(rect(version).left-rect(row.querySelector('.am-brand strong')).left)>1)throw Error('Agent version indent');
     const model=rect(row.querySelector('.combined-agent-trigger'));
     column??=model.left;
     if(Math.abs(model.left-column)>1)throw Error('Model column alignment');
     const route=row.querySelector('.am-route-trigger');
     if(route&&Math.abs(rect(route).left-model.left)>10&&rect(route).top!==model.top)throw Error('Agent picker alignment');
   }
 });
 const codex=agentPanel.locator('.am-agent[aria-label=Codex]');
 const priorDefault=(await api('/v1/agents/codex/defaults')).selection;
 await codex.locator('.combined-agent-trigger').click();
 const menu=p.locator('.combined-agent-panel');
 await menu.locator('.agent-model-search input').fill('fixture-lead');
 await menu.locator('.agent-model-option[aria-haspopup=menu]').filter({hasText:'fixture-lead'}).press('ArrowRight');
 await p.getByRole('menuitemradio',{name:'高',exact:true}).click();
 await p.keyboard.press('Escape');
 await codex.locator('.combined-agent-trigger:enabled').waitFor();
 assert.equal(await codex.locator('button[type=submit]').count(),0);
 const modelDefault=await api('/v1/agents/codex/defaults');
 assert.equal(modelDefault.selection.model,'fixture-lead');
 assert.equal(modelDefault.selection.reasoning_effort,'high');
 await codex.locator('.am-route-trigger').click();
 await p.locator('.am-routing').getByRole('button',{name:/Offline gateway/}).click();
 await codex.locator('.am-route-trigger:enabled').filter({hasText:gateway.name}).waitFor();
 const selected=(await api('/v1/agents/codex/defaults')).selection;
 assert.equal(selected.provider_id,gateway.id);
 assert.equal(selected.model,null);
 assert.equal(selected.reasoning_effort,null);
 await p.keyboard.press('Escape');
 await codex.locator('.combined-agent-trigger').click();
 await menu.locator('.agent-model-search input').fill('fixture-lead');
 await menu.locator('.agent-model-search input').press('Enter');
 await codex.locator('.combined-agent-trigger:enabled').filter({hasText:'fixture-lead'}).waitFor();
 const manual=(await api('/v1/agents/codex/defaults')).selection;
 assert.equal(manual.provider_id,gateway.id);
 assert.equal(manual.model,'fixture-lead');
 await p.keyboard.press('Escape');
 await api('/v1/agents/codex/defaults',priorDefault??undefined,priorDefault?'PUT':'DELETE');
 await api('/v1/providers/'+gateway.id,undefined,'DELETE');
 const plan=p.locator('.am-subscription').filter({has:p.getByRole('button',{name:/ChatGPT|Codex|OpenAI/i})}).first();

 if(await plan.locator('.am-source-title').getAttribute('aria-expanded')==='false')await plan.locator('.am-source-title').click();
 const editor=p.locator('.provider-dialog');
 for(const name of ['Review A','Review B']){
   await plan.locator('.am-add-button').click();
   await editor.locator('input[name=name]').fill(name);
   const save=editor.locator('button[type=submit]');
   assert.ok(await save.isDisabled());
   await editor.getByRole('button',{name:'登录'}).click();
   await editor.locator('button[type=submit]:enabled').waitFor();
   assert.equal(await plan.locator('.am-account').filter({hasText:name}).count(),0);
   await save.click();
   await plan.locator('.am-account').filter({hasText:name}).waitFor();
 }
 const account=plan.locator('.am-account').filter({hasText:'Review B'});
 assert.equal(await plan.getByText(/^(未登录|Signed out)$/).count(),0);
 for(const selector of ['.am-order svg','.am-identity strong','.am-login .settings-button','.am-remove','.am-window:first-child meter']){
   const left=await plan.locator(selector).evaluateAll(items=>items.map(el=>el.getBoundingClientRect().left));
   if(left.length>1)assert.ok(Math.max(...left)-Math.min(...left)<1,selector+' must align across accounts');
 }
 await account.getByRole('button',{name:/上移/}).click();
 await account.getByRole('button',{name:/上移/}).click();
 await p.waitForFunction(()=>document.activeElement?.closest('.am-account')?.textContent.includes('Review B'));
 await account.getByRole('button',{name:'编辑别名 · Review B'}).click();
 await editor.locator('input[name=name]').fill('Review Studio');
 await editor.locator('button[type=submit]').click();
 const renamed=plan.locator('.am-account').filter({hasText:'Review Studio'});
 await renamed.getByRole('button',{name:'删除账号 · Review Studio'}).click();
 await renamed.getByRole('button',{name:'取消',exact:true}).click();
 await renamed.getByRole('button',{name:'删除账号 · Review Studio'}).click();
 await renamed.getByRole('button',{name:'删除 · Review Studio'}).click();
 await renamed.waitFor({state:'detached'});
 const providers=p.locator('.providers-section');
 await p.locator('#model-sources').getByRole('button',{name:'添加 API'}).click();
 await editor.locator('.settings-form > :first-child input[name=name]').waitFor();
 await editor.getByRole('button',{name:/连接/}).click();
 await p.getByRole('menuitemradio',{name:'Anthropic API'}).click();
 await editor.locator('input[name=name]').fill('Review local');
 await editor.locator('input[name=api_key]').fill('fixture-only');
 await editor.getByRole('button',{name:'保存'}).click();
 const row=providers.locator('.settings-row').filter({hasText:'Review local'});
 await row.getByText('api.anthropic.com').waitFor();
 await row.getByRole('button',{name:'编辑 · Review local'}).click();
 assert.equal(await editor.locator('input[name=base_url]').count(),0);
 assert.equal(await editor.locator('input[name=api_key]').inputValue(),'');
 await editor.getByRole('button',{name:'取消',exact:true}).click();
 const remove=row.locator('.am-remove');
 await remove.click();
 await row.getByRole('button',{name:'取消'}).press('Escape');
 await remove.click();
 await row.locator('.settings-destructive').click();
 await row.waitFor({state:'detached'});
 await api('/v1/connectors/feishu/install',{});
 await api('/v1/connectors/slack/install',{});
 await nav.getByRole('button',{name:'连接',exact:true}).click();
 const addBots=p.locator('.connector-heading').getByRole('button',{name:'添加机器人',exact:true});
 await addBots.nth(1).waitFor();
 assert.equal(await addBots.count(),2);
 assert.equal(await p.locator('.connector-accounts .am-add-button,.connector-heading .install-actions,.connector-heading .agent-version-changes').count(),0);
 assert.equal(await button('添加连接').count(),0);
 await interrupt(p,electron,false,'/v1/connectors/feishu/setup?draft=','','POST');
 await addBots.first().click();
 await p.getByRole('menuitem',{name:'飞书',exact:true}).click();
 const dialog=p.locator('.connector-dialog');
 await dialog.getByRole('alert').waitFor();
 assert.equal(await dialog.locator('footer button').count(),1);
 assert.equal(await dialog.locator('input[name=name]').count(),0);
 await p.keyboard.press('Escape');
 await dialog.waitFor({state:'detached'});
 await addBots.nth(1).click();
 await dialog.locator('input[name=owner_id]').fill('Review draft');
 await p.keyboard.press('Escape');
 await dialog.waitFor({state:'detached'});
 await addBots.nth(1).click();
 const slack=dialog.locator('form.settings-form');
 for(const [field,value] of Object.entries({app_token:'xapp-review',bot_token:'xoxb-review',owner_id:'UREVIEW'})){
   await slack.locator('input[name='+field+']').fill(value);
 }
 const start='/v1/connectors/slack/setup?account=';
 await interrupt(p,electron,false,start,'','POST');
 await slack.locator('button[type=submit]').click();
 const connection=p.locator('.settings-row').filter({hasText:'Slack'});
 await connection.getByRole('alert').waitFor();
 await interrupt(p,electron,false,start,'','POST');
 await connection.getByRole('button',{name:'连接',exact:true}).click();
 await connection.getByRole('alert').waitFor();
 assert.equal(await connection.count(),1);
 const slackTitle=p.locator('.connector-heading .am-source-title').filter({hasText:'Slack'});
 await slackTitle.click();
 await connection.waitFor({state:'hidden'});
 await addBots.nth(1).click();
 await slack.locator('input[name=app_token]').waitFor();
 await button('取消').click();
 await dialog.waitFor({state:'detached'});
 assert.equal(await slackTitle.getAttribute('aria-expanded'),'false');
 await slackTitle.click();
 await interrupt(p,electron,false,'/v1/connectors/feishu/setup','','POST');
 await electron.evaluate(({Menu,BrowserWindow})=>{
   const item=Menu.getApplicationMenu().items.find(item=>item.label==='飞书 / Lark').submenu.items.find(item=>item.label==='连接飞书…');
   item.click(undefined,BrowserWindow.getAllWindows()[0]);
 });
 await dialog.getByRole('heading',{name:'连接飞书'}).waitFor();
 await dialog.getByRole('alert').waitFor();
 await p.keyboard.press('Escape');
 await dialog.waitFor({state:'detached'});
 await connection.getByRole('button',{name:'连接',exact:true}).waitFor();
 const service=p.locator('.connections-page .settings-section').filter({hasText:'Slack'});
 await button('卸载飞书 / Lark 连接器').waitFor();
 const uninstall=service.getByRole('button',{name:'卸载 Slack 连接器',exact:true});
 const confirm=p.locator('.connector-confirm');
 const before=await connection.boundingBox();
 await uninstall.click();
 await confirm.getByRole('heading',{name:'卸载 Slack 连接器',exact:true}).waitFor();
 assert.deepEqual(await connection.boundingBox(),before);
 await p.keyboard.press('Escape');
 await confirm.waitFor({state:'detached'});
 await uninstall.click();
 await confirm.getByRole('button',{name:'卸载',exact:true}).click();
 await service.getByRole('button',{name:'安装',exact:true}).waitFor();
 assert.equal(await connection.count(),1);
 assert.equal(await connection.getByRole('button').count(),0);
 await service.getByRole('button',{name:'安装',exact:true}).click();
 await connection.getByRole('button',{name:'连接',exact:true}).waitFor();
 await p.locator('.settings-back').click();
 console.log('desktop Space drafts, device settings, SSH failure, account order, source remove/cancel and connection draft');
}

async function checkBoardIcons(page){
 const buttons=page.locator('.board-context .board-icon-button:visible');
 await buttons.first().waitFor();
 const offCenter=await buttons.evaluateAll(rows=>rows.filter(button=>{
   const box=button.getBoundingClientRect(),icon=button.querySelector('svg').getBoundingClientRect();
   return Math.abs(box.x+box.width/2-icon.x-icon.width/2)>1||Math.abs(box.y+box.height/2-icon.y-icon.height/2)>1;
 }).map(button=>button.getAttribute('aria-label')));
 assert.deepEqual(offCenter,[],'board icons should stay centered inside their buttons');
}

async function checkMobileControls(page,action){
 const tabs=page.locator('.mobile-tabs');
 const [dock,control,bot]=await Promise.all([tabs.boundingBox(),page.locator(action).boundingBox(),
   page.locator('.cala-mobile-dock .bot-trigger').boundingBox()]);
 assert.ok(dock&&control&&bot,'navigation, action and Cala Bot should be visible');
 assert.equal(await tabs.locator('button:last-child'+action).count(),1,'the action occupies the fourth slot');
 if(dock.width>dock.height){
   assert.ok(control.x+control.width<=dock.x+dock.width && dock.x+dock.width<bot.x);
   assert.ok(Math.abs(dock.y+dock.height/2-bot.y-bot.height/2)<1);
 }else{
   assert.ok(control.y+control.height<=dock.y+dock.height && bot.y+bot.height<dock.y);
   assert.ok(Math.abs(dock.x+dock.width/2-bot.x-bot.width/2)<1);
   const meter=page.locator('.mobile-usage-trigger'),gear=page.getByRole('button',{name:'设置',exact:true});
   await Promise.all([meter.waitFor(),gear.waitFor()]);
   // Switching between Drawer and Popover replaces the usage trigger on resize.
   // Measure both live controls in the same frame.
   const [usage,settings]=await page.locator('.cala-mobile-header').evaluate(header=>
     ['.mobile-usage-trigger','.mobile-settings'].map(selector=>header.querySelector(selector).getBoundingClientRect().toJSON()));
   assert.ok(usage.width>0&&usage.height>0);
   const gap=settings.x-usage.x-usage.width;
   assert.ok(gap>=0&&gap<=12&&Math.abs(settings.y-usage.y)<1,'Settings sits next to usage in the Duo header');
   assert.ok(settings.width>=44&&settings.height>=44);
 }
 const buttons=await tabs.locator('[data-tab]').all();
 const boxes=[...await Promise.all(buttons.map(button=>button.boundingBox())),control,bot];
 for(const [i,b] of boxes.entries()){
   assert.ok(b.width>=44&&b.height>=44,'mobile touch target is too small');
   for(const other of boxes.slice(0,i))assert.ok(b.x+b.width<=other.x||other.x+other.width<=b.x||
           b.y+b.height<=other.y||other.y+other.height<=b.y,'mobile controls overlap');
 }
}

module.exports=async function journeys({win,phone,space,project,api,dir,electron}){
 await electron.evaluate(({BrowserWindow})=>BrowserWindow.getAllWindows()[0].setSize(1440,960));
 // The paired phone predates the new Space. It should find it without a reload.
 const picker=phone.locator('.cala-mobile-header .agent-picker-trigger'),menu=phone.locator('.choice-menu');
 await picker.tap();
 const created=menu.getByRole('menuitemradio',{name:space.name});
 await created.waitFor();
 const starts=await menu.locator('.choice-menu-label').evaluateAll(els=>els.map(el=>el.offsetLeft));
 assert.equal(new Set(starts).size,1);
 await phone.keyboard.press('Escape');
 await phone.route('**/v1/spaces',route=>route.abort('failed'),{times:1});
 await picker.tap();
 await menu.getByRole('alert').waitFor();
 await created.tap();
 await picker.filter({hasText:space.name}).waitFor();
 const failures=[];
 for(const [device,p] of [['desktop',win],['mobile',phone]]){
  try{
   const mobile=device==='mobile',button=(name)=>p.getByRole('button',{name,exact:true});
   p.setDefaultTimeout(6500);
   await settingsJourney(p,mobile,project,api,electron,dir);
   if(mobile){
     await p.locator('.cala-mobile-dock').getByRole('button',{name:'项目',exact:true}).click();
     const icon=p.locator('.mobile-project').filter({hasText:'Cala Test 2'}).locator('.mobile-project-icon');
     await icon.waitFor();
     const portrait=p.viewportSize();
     for(const [width,height] of [[382,618],[594,368],[466,678],[678,466],[669,867],[951,585],[382,618]]){
       await p.setViewportSize({width,height});
       await checkMobileControls(p,'.duo-goto-trigger');
       assert.equal(await p.locator('.cala-wordmark,.brand-theme').count(),0);
       const rail=await p.locator('.mobile-tabs').boundingBox();
       const card=await p.locator('.mobile-project').first().boundingBox();
       assert.ok(Math.abs(rail.y+rail.height/2-height/2)<1,'Duo tabs should center vertically');
       const second=await p.locator('.mobile-project').nth(1).boundingBox();
       assert.equal(second.y===card.y,width>height||width>=640,'roomy views fit multiple projects per row');
       const last=second.y===card.y?second:card;
       assert.ok(last.x+last.width<rail.x,'project cards should clear the rail');
     }
     await p.setViewportSize(portrait);
     await checkMobileControls(p,'.duo-goto-trigger');
     assert.ok(await p.locator('.workspace-layout').evaluate(el=>el.scrollHeight<=el.clientHeight+1),'navigation must stay inside the viewport on rotation');
     assert.ok((await icon.innerText()).trim(),'desktop project icon must reach mobile');
     const projects=(await api('/v1/workspace/spaces/'+space.id+'/snapshot')).projects;
     const other=projects.find(row=>row.name==='Cala Test 2');
     const sample=await api('/v1/topics',{project_id:other.id,title:'跨项目看板测试'});
     const tabs=p.locator('.mobile-tabs');
     await tabs.getByRole('button',{name:'看板',exact:true}).click();
     await checkMobileControls(p,'.duo-goto-trigger');
     assert.equal(await tabs.locator('[aria-current=page]').getAttribute('aria-label'),'看板');
     await p.locator('.mobile-stages [data-stage=EXECUTING]').click();
     const source=p.locator('[id="topic-'+sample.id+'"] .topic-project');
     await source.waitFor();
     assert.ok((await source.innerText()).includes(other.icon));
     await p.locator('.topic-project').filter({hasText:project.name,hasNotText:'Cala Test 2'}).first().waitFor();
     await checkBoardIcons(p);
     await p.screenshot({path:path.join(dir,'mobile-kanban.png'),animations:'disabled',scale:'css'});
     await tabs.getByRole('button',{name:'项目',exact:true}).click();
     await icon.waitFor();
   }
   if(!mobile)await p.locator('[data-project-nav="'+project.id+'"]:visible').click();
   // Core returns topics in creation order. Put the desktop target beyond the initial rows.
   const scrollTopics=[];
   for(let n=0;n<64;n++)scrollTopics.push(await api('/v1/topics',{project_id:project.id,title:device+' scroll check '+n}));
   const topic=await api('/v1/topics',{project_id:project.id,title:device+' checklist'});
   await api('/v1/topics',{project_id:project.id,title:device+' checklist A'});
   // Insert all source excerpts together while the local Core is polling.
   const db=path.join(dir,'core','cala.sqlite');
   const excerpts=[];
   for(let n=1;n<=24;n++){
     const key=device+'-quote-'+n;
     const excerpt=n===2?'Reading passage 2 '+('Long quotation. '.repeat(55)):n===1?'Reading passage 1':'Additional source '+n;
     excerpts.push(`('${key}','${topic.id}','feishu','Feedback ${n}','${key}','${excerpt}','chat')`);
   }
   execFileSync('sqlite3',['-cmd','.timeout 5000',db,
     'INSERT INTO topic_links(id,topic_id,platform,label,target_key,excerpt,origin) VALUES '+excerpts.join(',')]);
   if(mobile)await p.locator('.duo-goto-trigger').click();
   const search=p.getByRole('combobox');
   await search.fill(device+' scroll check');
   const results=p.locator('.goto-results');
   await results.locator('[role=option][aria-setsize="'+(mobile?64:65)+'"]').first().waitFor();
   assert.ok(await results.getByRole('option').count()<40);
   if(mobile)assert.equal(await results.evaluate(el=>getComputedStyle(el).scrollbarWidth),'none');
   await search.press('ArrowUp');
   await p.waitForFunction(()=>document.querySelector('.goto-results').scrollTop>0);
   await results.getByText(device+' scroll check 9',{exact:true}).waitFor();
   assert.ok(await search.evaluate(input=>{
     const active=document.getElementById(input.getAttribute('aria-activedescendant'));
     const list=active.closest('.goto-results').getBoundingClientRect(),row=active.getBoundingClientRect();
     return active.getAttribute('aria-selected')==='true'&&row.top>=list.top-1&&row.bottom<=list.bottom+1;
   }));
   await search.press('ArrowDown');
   await p.waitForFunction(()=>document.querySelector('.goto-results').scrollTop===0);
   await p.screenshot({path:path.join(dir,device+'-search.png'),animations:'disabled',scale:'css'});
   await search.fill('unmatched-search');
   await search.fill(topic.title.slice(0,-1));
   const option=p.getByRole('option').filter({has:p.getByText(topic.title,{exact:true})});
   await option.waitFor();
   await search.press('ArrowDown');
   for(let step=0;step<3&&await option.getAttribute('aria-selected')!=='true';step++)await search.press('ArrowDown');
   assert.equal(await option.getAttribute('aria-selected'),'true');
   const late=await api('/v1/topics',{project_id:project.id,title:topic.title.slice(0,-1)});
   await p.getByRole('option').filter({has:p.getByText(late.title,{exact:true})}).waitFor();
   assert.equal(await option.getAttribute('aria-selected'),'true');
   const card=p.locator('[id="topic-'+topic.id+'"]');
   if(!mobile)assert.equal(await card.count(),0,'a distant card is mounted only after Go To');
   await search.press('Enter');
   await card.locator('.execution-title').waitFor();
   await checkBoardIcons(p);
   if(!mobile)await p.waitForFunction(id=>{
     const row=document.getElementById('topic-'+id);
     const viewport=row.closest('.stage-cards').getBoundingClientRect();
     const bounds=row.getBoundingClientRect();
     return document.activeElement===row&&bounds.top>=viewport.top&&bounds.bottom<=viewport.bottom;
   },topic.id);
   if(mobile){
     await checkMobileControls(p,'.cala-mobile-create');
     const radar=p.locator('.board-radar:visible');
     await radar.click();
     const feedback=p.locator('.radar-page');
     await feedback.locator('.radar-list-pane').getByText('Review finding 85',{exact:true}).waitFor();
     assert.equal(await feedback.locator('.radar-navigation,.radar-add,.radar-policy,.radar-source-list').count(),0);
     await p.screenshot({path:path.join(dir,'mobile-radar.png'),animations:'disabled',scale:'css'});
     const state=feedback.locator('.radar-running');
     const previousSize=p.viewportSize();
     await p.setViewportSize({width:320,height:568});
     await p.screenshot({path:path.join(dir,'mobile-radar-small.png'),animations:'disabled',scale:'css'});
     assert.ok(await feedback.locator('.radar-controls').evaluate(el=>el.scrollWidth<=el.clientWidth));
     await p.setViewportSize(previousSize);
     const wasRunning=(await state.getAttribute('data-running'))==='true';
     for(const running of [!wasRunning,wasRunning]){
       await feedback.getByRole('button',{name:labels.actions,exact:true}).tap();
       await p.getByRole('menuitem',{name:running?labels.resumeRadar:labels.pauseRadar}).tap();
       await feedback.locator('.radar-running[data-running="'+running+'"]').waitFor();
     }
     await feedback.locator('.radar-back').tap();
     const stages=p.locator('.mobile-stages button');
     assert.equal(await stages.count(),3);
     const grid=p.locator('.stage-grid'),phoneSize=p.viewportSize();
     const expectStage=async id=>p.waitForFunction(id=>{
       const current=document.querySelector('.stage-column[data-current=true]');
       const selected=document.querySelector('.mobile-stages [aria-pressed=true]');
       return selected?.dataset.stage===id&&current?.dataset.stage===id&&Math.abs(current.offsetLeft-current.parentElement.scrollLeft)<2;
     },id);
     await expectStage('EXECUTING');
     await grid.evaluate(el=>el.scrollTo({left:el.scrollWidth,behavior:'instant'}));
     await expectStage('SHIPPED');
     for(const [width,height,lanes] of [[678,466,2],[466,678,1],[669,867,2],[951,585,3],[669,867,2],[382,618,1]]){
       await p.setViewportSize({width,height});
       if(width>=940){
         const rail=await p.locator('.mobile-tabs').boundingBox();
         assert.ok(Math.abs(rail.y+rail.height/2-height/2)<1,'Wide tabs stay centered without the island');
         assert.equal(await p.locator('.brand-theme').count(),0);
       }
       await p.waitForFunction(lanes=>{
         const grid=document.querySelector('.stage-grid'),bounds=grid.getBoundingClientRect();
         const visible=[...grid.querySelectorAll('.stage-column')].filter(el=>{
           const rect=el.getBoundingClientRect();
           return rect.left>=bounds.left-1&&rect.right<=bounds.right+1;
         });
         return visible.length===lanes&&visible.some(el=>el.dataset.stage==='SHIPPED'&&el.dataset.current==='true');
       },lanes);
     }
     await expectStage('SHIPPED');
     await stages.nth(0).click();
     await expectStage('HITL');
     await stages.nth(1).click();
     await expectStage('EXECUTING');
     await p.setViewportSize(phoneSize);
     assert.ok(await stages.evaluateAll(rows=>rows.every(el=>el.offsetHeight>=44&&el.scrollWidth<=el.clientWidth)));
     for(const button of await card.locator('.execution-add,.topic-more').all()){
       const bounds=await button.boundingBox();
       assert.ok(bounds.width>=44&&bounds.height>=44);
     }
   }
   // Fold an ordinary card outside the initial viewport and leave it behind.
   // Its neighbours may be recycled, but returning must retain the disclosure.
   const lane=p.locator('[data-stage=EXECUTING] .stage-cards');
   async function scrollToTopic(row){
     // Scroll as a user would. Offscreen rows have no DOM placeholder.
     await lane.evaluate(el=>el.scrollTop=el.scrollHeight);
     for(let step=0;step<60;step++){
       await lane.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
       if(await row.count())break;
       if(!await lane.evaluate(el=>{if(el.scrollTop<=0)return false;el.scrollTop-=el.clientHeight;return true}))break;
     }
     await row.scrollIntoViewIfNeeded();
   }
   const middle=p.locator('[id="topic-'+scrollTopics[23].id+'"]');
   await scrollToTopic(middle);
   await middle.locator('summary').first().click();
   await middle.locator('details:not([open])').first().waitFor({state:'attached'});
   await middle.evaluate(row=>row.parentElement.scrollTop=0);
   await lane.locator('[data-index="0"] summary').first().focus();
   await middle.waitFor({state:'detached'});
   await scrollToTopic(middle);
   assert.equal(await middle.locator('details').first().evaluate(el=>el.open),false);
   await scrollToTopic(card);
   console.log(device,'Go To and long board navigation');
   await card.locator('.topic-more').click();
   await p.getByRole('menuitem',{name:'重命名'}).click();
   const rename=p.getByRole('dialog');
   await rename.getByRole('textbox').fill(topic.title+' updated');
   await interrupt(p,electron,mobile,'/v1/topics/'+topic.id,'','PATCH');
   await rename.getByRole('textbox').click();
   const nameY=(await rename.getByRole('textbox').boundingBox()).y;
   await rename.getByRole('textbox').press('Enter');
   await rename.getByRole('alert').waitFor();
   assert.equal(await rename.getByRole('textbox').inputValue(),topic.title+' updated');
   assert.ok(Math.abs((await rename.getByRole('textbox').boundingBox()).y-nameY)<1);
   await rename.getByRole('button',{name:'保存'}).click();
   await card.getByText(topic.title+' updated',{exact:true}).waitFor();
   await p.waitForFunction(id=>document.getElementById('topic-'+id).querySelector('.topic-more')===document.activeElement,topic.id);
   await card.locator('.topic-more').click();
   await p.getByRole('menuitem',{name:'关联来源'}).click();
   const sources=p.getByRole('dialog');
   for(const quote of ['Reading passage 1','Reading passage 2']){
     const row=sources.locator('article').filter({hasText:quote});
     if(quote==='Reading passage 2'){
       const expand=row.getByRole('button',{name:'展开原文'});
       await expand.scrollIntoViewIfNeeded();
       const at=await sources.locator('.topic-sources-list').evaluate(el=>el.scrollTop);
       await expand.click();
       assert.equal(await row.locator('blockquote').getAttribute('data-expanded'),'true');
       assert.ok(Math.abs(await sources.locator('.topic-sources-list').evaluate(el=>el.scrollTop)-at)<4,'expanded quote moved its list');
       await p.evaluate(()=>{const original=navigator.clipboard.writeText.bind(navigator.clipboard);navigator.clipboard.writeText=async text=>{navigator.clipboard.writeText=original;throw new DOMException('Copy denied','NotAllowedError')}});
       await row.getByRole('button',{name:'复制原文'}).click();
       await row.getByText('复制失败，重试',{exact:true}).waitFor();
     }
     await row.getByRole('button',{name:'复制原文'}).click();
     await row.getByText('已复制',{exact:true}).waitFor();
   }
   await sources.getByRole('button',{name:'关闭'}).click();
   console.log(device,'rename and source copies');
   const boardMenu=()=>p.locator('.board-overflow-trigger:visible').first().click();
   await card.locator('.topic-more').click();
   await p.getByRole('menuitem',{name:'归档',exact:true}).click();
   const receipt=p.locator('.archive-topic-row').filter({hasText:topic.title});
   await receipt.getByRole('button',{name:'关闭'}).press('Enter');
   await p.waitForFunction(()=>document.activeElement?.matches('.board-overflow-trigger'));
   await boardMenu();
   await p.getByRole('menuitem',{name:'已归档'}).click();
   await p.locator('.archive-search input').fill(topic.title);
   await p.locator('.archive-restore').click();
   await p.waitForFunction(()=>document.activeElement?.matches('.archive-search input'),null,{timeout:5000}).catch(async e=>{throw Error(e+' '+(await p.locator('main.topic-archive-page').innerText())+' focus='+await p.evaluate(()=>document.activeElement?.outerHTML.slice(0,140)))});
   await button('返回看板').click();
   await boardMenu();
   await p.getByRole('menuitem',{name:'Token 统计'}).click();
   await p.locator('.token-filter').last().click();
   await p.locator('.token-presets').getByText('去年',{exact:true}).click();
   await p.locator('.token-range .settings-primary').click();
   await p.locator('.token-day:enabled').first().click();
   assert.equal(await p.locator('.token-summary dd').count(),4);
   assert.equal(await p.getByText('明细',{exact:true}).count(),0);
   assert.equal(await p.locator('.token-legend i').count(),5);
   assert.equal(await p.locator('.token-day[data-partial]').count(),0);
   assert.doesNotMatch(await p.locator('.token-content').innerText(),/部分|不完整|\*/);
   await p.locator('.token-distribution').getByText('模型',{exact:true}).click();
   await p.locator('.token-distribution button[aria-pressed=true]').filter({hasText:'模型'}).waitFor();
   if(mobile){
     await p.locator('.token-day-detail').scrollIntoViewIfNeeded();
     await p.screenshot({path:path.join(dir,'mobile-token-detail.png'),animations:'disabled',scale:'css'});
   }
   await p.locator('.token-content[aria-busy=false]').waitFor();
   const previous=await p.locator('.token-summary').innerText();
   await interrupt(p,electron,mobile,'/token-activity');
   await button('刷新统计').click();
   await p.locator('.token-error').waitFor();
   assert.equal(await p.locator('.token-summary').innerText(),previous);
   await p.locator('.token-error button').click();
   await p.locator('.token-error').waitFor({state:'detached'});
   await p.locator('.token-content[aria-busy=false]').waitFor();
   const scopePicker=p.locator('.token-filter').first();
   await scopePicker.click();
   await interrupt(p,electron,mobile,'/token-activity');
   await p.locator('.token-options').getByRole('button',{name:/Cala Test 2/}).click();
   await p.locator('.token-error').waitFor();
   assert.ok((await p.locator('.token-summary dd').allTextContents()).every(v=>v==='—'));
   await scopePicker.click();
   await p.locator('.token-options').getByRole('button',{name:project.name}).filter({hasNotText:'Cala Test 2'}).click();
   await p.locator('.token-content[aria-busy=false]').waitFor();
   await p.locator('.token-back').click();
   console.log(device,'archive restore focus and statistics');
   await scrollToTopic(card);
   await card.locator('.execution-add').click();
   const form=p.locator('.topic-create-dialog');
   await form.getByRole('heading',{name:'新建会话',exact:true}).waitFor();
   await form.locator('.task-destination').getByText(topic.title+' updated',{exact:true}).waitFor();
   const taskDraft=form.locator('textarea'),originalSize=p.viewportSize();
   fs.writeFileSync(path.join(dir,'project','session-brief.md'),'Notes');
   await taskDraft.fill('@session-brief');
   await form.page().locator('.compose-suggestions [role=option]').first().waitFor();
   await taskDraft.press('Tab');
   assert.equal(await taskDraft.inputValue(),'@session-brief.md ');
   const endOfDraft=()=>taskDraft.evaluate(el=>[el.clientWidth,el.selectionEnd,el.scrollHeight-el.clientHeight-el.scrollTop]);
   if(mobile)await p.setViewportSize({width:320,height:568});
   await taskDraft.fill(mobile?'Inspect the attachment list\n'.repeat(29)+'Final line':'multi');
   await taskDraft.press('End');
   const beforeFiles=await endOfDraft();
   const files=[1,2].map(n=>({name:'note-'+n+'.txt',mimeType:'text/plain',buffer:Buffer.from('note '+n)}));
   const extra=Array.from({length:6},(_,n)=>({...files[0],name:'Release notes '+n+'.md'}));
   await form.locator('input[type=file]').setInputFiles([...files,...extra]);
   await p.waitForFunction(()=>{
     const tray=document.querySelector('.topic-create-dialog .topic-attachment-tray');
     return tray.scrollWidth-tray.clientWidth-tray.scrollLeft<1;
   });
   if(mobile){
     const [width,caret,remaining]=await endOfDraft();
     assert.equal(width,beforeFiles[0]);
     assert.equal(caret,beforeFiles[1]);
     assert.ok(remaining<=2,'Attaching files keeps the last line in view on short screens');
     await taskDraft.fill('multi');
     await p.setViewportSize(originalSize);
   }
   const captions=form.locator('.attachment-name');
   assert.deepEqual(await captions.allTextContents(),[...files,...extra].map(file=>file.name));
   // Revision numbers must fit even when the shared prefix is clipped.
   assert.ok(await captions.last().evaluate(el=>{
     const text=el.lastElementChild.firstChild,index=text.textContent.indexOf('5');
     const range=document.createRange();
     range.setStart(text,index);range.setEnd(text,index+1);
     return range.getBoundingClientRect().right<=el.getBoundingClientRect().right;
   }));
   if(mobile){
     const remove=form.locator('.creation-attachment button').nth(4);
     await remove.focus();
     await remove.evaluate(button=>button.parentElement.scrollIntoView({inline:'start',block:'nearest',behavior:'instant'}));
     await p.keyboard.press('Enter');
     await p.waitForFunction(()=>document.querySelectorAll('.topic-create-dialog .creation-attachment').length===7);
     assert.ok(await remove.evaluate(button=>{
       const tray=button.closest('.topic-attachment-tray').getBoundingClientRect(),box=button.getBoundingClientRect();
       return button===document.activeElement&&box.left>=tray.left&&box.right<=tray.right;
     }),'Removing a file keeps keyboard focus inside the visible tray');
     await form.locator('input[type=file]').setInputFiles(extra[2]);
   }
   const submitTask=form.locator('footer .settings-primary');
   const taskPlacement=await submitTask.boundingBox();
   assert.ok(taskPlacement.y+taskPlacement.height<=await p.evaluate(()=>innerHeight));
   await interrupt(p,electron,mobile,'/v1/attachments','note-2.txt');
   await submitTask.click();
   await form.getByRole('alert').waitFor();
   assert.equal(await form.locator('textarea').inputValue(),'multi');
   assert.equal(await form.locator('.creation-attachment').count(),8);
   assert.ok(Math.abs((await submitTask.boundingBox()).y-taskPlacement.y)<1);
   await interrupt(p,electron,mobile,'/run','','POST');
   await form.locator('footer .settings-primary').click();
   const session=p.locator('.session-page'),composer=session.locator('textarea').first();
   await session.getByRole('heading',{name:'multi',exact:true}).waitFor();
   await session.locator('.chat-run').click();
   assert.equal(execFileSync('sqlite3',[db,"SELECT COUNT(*) FROM tasks WHERE topic_id='"+topic.id+"'"]).toString().trim(),'1');
   await session.locator('.session-transcript').getByText('Fixture completed',{exact:true}).first().waitFor();
   const taskKey=execFileSync('sqlite3',[db,"SELECT id FROM tasks WHERE topic_id='"+topic.id+"'"]).toString().trim();
   const {root}=await api('/v1/tasks/'+taskKey+'/files?path=');
   const skill=path.join(root.path,'.agents','skills','cala-review');
   fs.mkdirSync(skill,{recursive:true});
   fs.writeFileSync(path.join(skill,'SKILL.md'),'---\nname: cala-review\ndescription: >-\n  Review changes\n---\nCheck the diff.');
   fs.writeFileSync(path.join(root.path,'cala-notes.md'),'Notes');
   const suggestion=p.locator('.compose-suggestions [role=option]').first();
   await composer.fill('$cala-review');
   await suggestion.waitFor();
   await composer.press('Escape');
   await suggestion.waitFor({state:'hidden'});
   await composer.fill('/cala-review');
   await suggestion.waitFor();
   if(mobile)await suggestion.tap();else await composer.press('Enter');
   assert.equal(await composer.inputValue(),'$cala-review ');
   await composer.fill('Read @cala-notes');
   await suggestion.waitFor();
   await composer.press('Tab');
   assert.equal(await composer.inputValue(),'Read @cala-notes.md ');
   const ghost=session.locator('.compose-tail');
   await composer.fill('');
   await ghost.waitFor();
   assert.equal(await composer.inputValue(),'');
   assert.equal(await composer.getAttribute('placeholder'),null);
   await composer.press('Tab');
   assert.equal(await composer.inputValue(),'帮我检查这次提交的改动');
   await composer.fill('帮我检查');
   await ghost.waitFor();
   if(mobile)await ghost.tap();else await composer.press('ArrowRight');
   assert.equal(await composer.inputValue(),'帮我检查这次提交的改动');
   await composer.fill('multi');
   const buttonColors=el=>[getComputedStyle(el).color,getComputedStyle(el).backgroundColor];
   const sendColors=mobile?await session.locator('.chat-send').evaluate(buttonColors):null;
   // Use a tap so WebKit keeps the keyboard open while Send turns into Stop.
   if(mobile)await session.locator('.chat-send').tap();else await session.locator('.chat-send').click();
   await session.locator('.session-request').first().waitFor();
   const primary=session.locator('.session-send-actions > button');
   const stop=session.locator('.session-send-actions > .chat-stop');
   await stop.waitFor();
   assert.equal(await primary.count(),1);
   const stopBox=await primary.boundingBox();
   await composer.fill('   ');
   await composer.press('Enter');
   assert.ok(await stop.isEnabled(),'Enter with an empty draft never stops the turn');
   await composer.fill('补充说明');
   await session.getByRole('button',{name:labels.queue,exact:true}).waitFor();
   assert.equal(await primary.count(),1);
   assert.deepEqual(await primary.boundingBox(),stopBox);
   await p.waitForFunction(()=>{
     const button=document.querySelector('.session-send-actions > .chat-send');
     return button&&parseFloat(getComputedStyle(button).borderRadius)>=button.offsetHeight/2&&
       getComputedStyle(button.querySelector('.lucide-arrow-up')).opacity==='1'&&
       getComputedStyle(button.querySelector('.lucide-square')).opacity==='0';
   });
   await composer.fill('');
   await stop.waitFor();
   await stop.evaluate(async button=>{
     await Promise.all(button.getAnimations({subtree:true}).map(animation=>animation.finished));
   });
   assert.deepEqual(await primary.boundingBox(),stopBox);
   if(!mobile){
     assert.ok((await session.boundingBox()).width>=380);
     await session.locator('.session-model-control').waitFor();
     const controls=session.locator('.session-attach,.session-model-control,.session-context-meter,.session-send-actions > button');
     const centers=await controls.evaluateAll(nodes=>nodes.map(n=>{const r=n.getBoundingClientRect();return r.top+r.height/2}));
     assert.equal(centers.length,4);
     assert.ok(Math.max(...centers)-Math.min(...centers)<1,'Composer actions should share a single baseline');
   }
   if(mobile){
     const approval=session.locator('.session-request button[data-decision=accept]').first();
     await approval.waitFor();
     await p.waitForFunction(()=>document.querySelector('.session-status')?.dataset.status==='waiting_for_approval');
     const colors=await approval.evaluate(buttonColors);
     assert.deepEqual(colors,await session.locator('.session-status').evaluate(buttonColors),'approval should match Needs You');
     assert.notDeepEqual(colors,sendColors,'approval and ordinary send must be distinct');
     const decline=await session.locator('.session-request button[value=decline]').first().evaluate(buttonColors);
     assert.equal(decline[0],(await session.locator('.session-send-actions > .chat-stop').evaluate(buttonColors))[0],'decline uses the stop action red');
     const decisions=session.locator('.session-request').first().locator('.chat-review-actions button');
     assert.deepEqual(await decisions.evaluateAll(buttons=>buttons.map(button=>button.value)),['accept','decline']);
     const [allowBox,denyBox]=await decisions.evaluateAll(buttons=>buttons.map(button=>button.getBoundingClientRect().toJSON()));
     assert.ok(allowBox.height>=44&&allowBox.y+allowBox.height<=denyBox.y&&Math.abs(allowBox.width-denyBox.width)<1);
     assert.ok(await session.locator('.session-request .chat-review-actions button').evaluateAll(buttons=>buttons.every(button=>{
       const style=getComputedStyle(button);
       return style.backgroundImage==='none'&&style.boxShadow==='none';
     })),'mobile request buttons use flat surfaces');
     assert.ok(await session.locator('.mobile-session-heading h1').evaluate(el=>{
       const style=getComputedStyle(el);
       return el.clientHeight<=Math.ceil(parseFloat(style.lineHeight))&&style.textOverflow==='ellipsis';
     }),'mobile session titles stay on one line');
     const toolbar=session.locator('.session-compose-actions');
     const controls=await toolbar.locator('button:visible').evaluateAll(buttons=>buttons.map(button=>button.getBoundingClientRect().toJSON()));
     assert.ok(controls.length>=5&&controls.every(b=>b.width>=44&&b.height>=44&&b.y===controls[0].y),'mobile composer keeps a single row of touch targets');
     const inputHeight=await composer.evaluate(el=>el.clientHeight);
     await composer.fill('第一行\n第二行\n第三行');
     assert.ok(await composer.evaluate(el=>el.clientHeight)>inputHeight);
     await composer.fill('');
     assert.equal(await composer.evaluate(el=>el.clientHeight),inputHeight);
     const original=p.viewportSize();
     await composer.fill('旋转后保留草稿');
     await session.locator('input[type=file]').first().setInputFiles(files[0]);
     await composer.focus();
     for(const [width,height] of [[678,466],[466,678],[594,368],[669,867],[951,585],[382,618]]){
       await p.setViewportSize({width,height});
       assert.equal(await composer.inputValue(),'旋转后保留草稿');
       assert.ok(await composer.evaluate(el=>el===document.activeElement));
       await session.locator('.session-attachment').waitFor();
       const input=await composer.boundingBox(),send=await session.locator('.chat-send').boundingBox();
       assert.equal(Math.abs(input.y-send.y)<4,width>height,'wide composer shares one row');
       assert.ok(send.y+send.height<=height&&input.width>=140);
     }
     await p.setViewportSize({width:669,height:951});
     const requests=session.locator('.session-requests');
     const actions=requests.locator('.chat-review-actions button');
     const values=()=>actions.evaluateAll(buttons=>buttons.map(button=>button.value));
     const beforeFold=await values();
     for(const folded of [true,false,true,false]){
       await p.evaluate(active=>{
         const root=document.documentElement;
         root.toggleAttribute('data-tabletop',active);
         root.style.setProperty('--fold-start',active?'458px':'');
         root.style.setProperty('--fold-end',active?'493px':'');
       },folded);
       assert.equal(await composer.inputValue(),'旋转后保留草稿');
       assert.ok(await composer.evaluate(el=>el===document.activeElement));
       assert.ok(await session.locator('.session-attachment').isVisible());
       assert.deepEqual(await values(),beforeFold);
       const history=await session.locator('.session-scroll').boundingBox();
       const footer=await session.locator('.session-compose-wrap').boundingBox();
       if(folded){
         const deck=await requests.boundingBox();
         assert.ok(Math.abs(history.y+history.height-458)<1&&Math.abs(deck.y-493)<1,'clear the horizontal fold');
         assert.ok(deck.y+deck.height<=footer.y+1,'requests stop above the draft');
         await actions.last().click({trial:true});
       }else{
         assert.ok(Math.abs(history.y+history.height-footer.y)<1,'unfolding restores the full transcript');
       }
     }
     await session.locator('.session-attachment button').click();
     await p.keyboard.press('Control+Backquote');
     assert.equal(await session.locator('.session-tools:visible').count(),0);
     await session.getByRole('button',{name:labels.sessionActions}).click();
     assert.equal(await p.getByRole('menuitem',{name:labels.terminal,exact:true}).count(),0);
     await p.getByRole('menuitem',{name:labels.openTools,exact:true}).click();
     for(const [width,height] of [[951,585],[669,867],[951,585],[466,678]]){
       await p.setViewportSize({width,height});
       assert.equal(await composer.isVisible(),width>height,'wide tools share the session');
       assert.equal(await composer.inputValue(),'旋转后保留草稿');
       assert.ok(await session.locator('.session-tools').isVisible());
     }
     await p.setViewportSize(original);
   }
   else{await session.locator('.session-expand').click();await session.getByRole('button',{name:'显示工具区'}).click()}
   if(!mobile){
     assert.ok(await session.locator('.session-topic-title').evaluate(title=>{
       const header=title.closest('header').getBoundingClientRect(),text=document.createRange();
       text.selectNodeContents(title);
       const rect=text.getBoundingClientRect();
       return Math.abs(rect.left+rect.width/2-header.left-header.width/2)<1;
     }),'Expanded title is centered across the full header');
     const divider=session.locator('.session-divider');
     const equalPanes=()=>session.evaluate(el=>{
       const width=selector=>el.querySelector(selector).getBoundingClientRect().width;
       return Math.abs(width('.session-chat-pane')-width('.tool-tabs-root'))<1;
     });
     assert.ok(await equalPanes(),'Chat and the active tool split the space left by the explorer');
     const start=Number(await divider.getAttribute('aria-valuenow'));
     await divider.press('ArrowRight');
     assert.equal(Number(await divider.getAttribute('aria-valuenow')),start+2);
     await divider.dblclick();
     assert.ok(await equalPanes(),'Double-click restores equal widths');
   }
   const tools=session.locator('.session-tools');
   if(mobile){
     assert.equal(await tools.getByRole('button',{name:labels.newToolTab}).count(),0);
     await tools.locator('.files-row').filter({hasText:'cala-notes.md'}).first().click();
     await tools.locator('.tool-document-bar').waitFor();
     assert.equal(await tools.getByRole('button',{name:labels.edit,exact:true}).count(),0);
     await p.screenshot({path:path.join(dir,'mobile-review.png'),animations:'disabled',scale:'css'});
   }
   async function chooseDocument(){
     if(!mobile)await tools.getByRole('button',{name:'新建工具标签',exact:true}).click();
     const picker=p.waitForEvent('filechooser');
     if(mobile)await tools.getByRole('button',{name:labels.toolsOpenFile,exact:true}).click();
     else await p.locator('.tool-add-menu [role=menuitem]').last().click();
     return picker;
   }
   const choose=await chooseDocument();
   await choose.setFiles({name:'review.md',mimeType:'text/markdown',buffer:Buffer.from('# Reading\n\nA passage for review.')});
   if(mobile)await tools.locator('.tool-tab').filter({hasText:'cala-notes.md'}).locator('.tool-tab-close').click();
   const passage=tools.getByText('A passage for review.',{exact:true});
   const addNote=async target=>{
     assert.equal(await tools.locator('.tool-document-bar').getByRole('button',{name:'添加批注'}).count(),0);
     if(mobile)await tools.getByRole('button',{name:'添加批注'}).tap();
     else{
       await target.click({button:'right',position:{x:32,y:10}});
       const menu=p.locator('.file-context-menu');
       await menu.waitFor();
       assert.equal(await menu.getByRole('menuitem',{name:/剪切|粘贴|查看批注/}).count(),0);
       await menu.getByRole('menuitem',{name:'添加批注'}).click();
     }
   };
   await passage.selectText();
   await addNote(passage);
   await p.getByRole('textbox',{name:'修改意见'}).fill('Keep this note.');
   await button('保存批注').click();
   await p.locator('.markdown-review-dialog').waitFor({state:'detached'});
   await passage.hover();
   const line=await passage.boundingBox();
   await p.mouse.move(line.x+2,line.y+line.height/2);
   await p.mouse.down();
   await p.mouse.move(line.x+80,line.y+line.height/2,{steps:8});
   await p.mouse.up();
   assert.ok(await p.evaluate(()=>getSelection().toString().length>0));
   assert.equal(await p.locator('.markdown-review-dialog').isVisible(),false,'selecting annotated text should not edit it');
   const position={x:24,y:line.height/2};
   if(mobile)await passage.tap({position});else await passage.click({position});
   assert.equal(await p.getByRole('textbox',{name:'修改意见'}).inputValue(),'Keep this note.');
   await p.locator('.markdown-review-close').click();
   const notes=tools.locator('.tool-document-bar').getByRole('button',{name:/批注/});
   assert.equal(await notes.locator('.item-count').innerText(),'1');
   await notes.click();
   await button('移除').click();await button('撤销移除').click();
   await p.getByText('Keep this note.',{exact:true}).waitFor();
   await p.locator('.markdown-review-close').click();
   const codeFile=await chooseDocument();
   await codeFile.setFiles({name:'retry.ts',mimeType:'text/plain',buffer:Buffer.from('const delay = 1000;')});
   const codeLine=tools.locator('.cm-content:visible .cm-line').first();
   await codeLine.filter({hasText:'const delay'}).waitFor();
   await codeLine.dblclick({position:{x:12,y:10}});
   await addNote(codeLine);
   assert.match(await p.locator('.markdown-review-dialog blockquote').innerText(),/^const/);
   await p.getByRole('textbox',{name:'修改意见'}).fill('Increase delay');
   await button('保存批注').click();
   await codeLine.locator('.file-note').first().waitFor();
   await tools.locator('.tool-document-bar:visible .file-notes').click();
   await p.getByText('Increase delay',{exact:true}).waitFor();
   await p.locator('.markdown-review-close').click();
   await tools.locator('.tool-tab[data-active=true] .tool-tab-close').click();
   await passage.waitFor();
   await tools.locator('.tool-document-bar:visible .file-notes').waitFor();
   const imageFile=await chooseDocument();
   await imageFile.setFiles({name:'dot.png',mimeType:'image/png',buffer:Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/akcAAAAASUVORK5CYII=','base64')});
   await tools.getByRole('button',{name:'放大图片'}).click();
   await tools.getByRole('button',{name:'重置缩放'}).click();
   await tools.locator('.tool-tab[data-active=true] .tool-tab-close').click();
   await p.waitForFunction(()=>document.activeElement?.getAttribute('role')==='tab');
   await tools.locator('.tool-tab-close').click();
   await p.waitForFunction(()=>document.activeElement?.matches('.session-scroll'));
   console.log(device,'attachments, Markdown annotations and last-tool focus');
   await composer.fill('中文草稿');
   await composer.evaluate(input=>{
     input.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
     if(!input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true})))throw Error('The input method must receive Enter');
     input.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'稿'}));
     input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
   });
   assert.equal(await composer.inputValue(),'中文草稿');
   const selectAttachment=p.waitForEvent('filechooser');
   await session.locator('.session-attach').click();
   await (await selectAttachment).setFiles(files[0]);
   await composer.fill('');
   await session.getByRole('button',{name:labels.queue,exact:true}).dblclick({delay:65});
   await stop.waitFor();
   await session.locator('.session-queue').getByText(files[0].name,{exact:true}).waitFor();
   assert.equal(await session.locator('.session-request').count(),2,'A double click on Queue must not stop the turn');
   await session.getByRole('button',{name:'撤回排队消息'}).click();
   assert.equal(await composer.inputValue(),'');
   await session.locator('.session-attachment').getByText(files[0].name,{exact:true}).waitFor();
   await composer.fill('Deliver queue once');
   await session.getByRole('button',{name:labels.queue,exact:true}).click();
   const releaseDelivery=await holdRequest(p,electron,mobile,'/reply');
   const requests=session.locator('.session-request');
   const remoteId=await requests.first().getAttribute('data-request-id');
   const taskForReview=execFileSync('sqlite3',[db,"SELECT id FROM tasks WHERE topic_id='"+topic.id+"'"]).toString().trim();
   const pending=(await api('/v1/tasks/'+taskForReview+'/requests')).requests;
   const remote=pending.find(r=>r.id===remoteId)||pending[0];
   await api('/v1/tasks/'+taskForReview+'/requests/'+remote.id+'/respond',{response:{kind:'approval',action_id:remote.interaction.actions[0].id}});
   await p.waitForFunction(()=>document.querySelectorAll('.session-request').length===1);

   if(mobile){
     const reject=requests.first().locator('button[value=decline]');
     const height=await reject.evaluate(b=>b.offsetHeight);
     const ink=await reject.evaluate(b=>getComputedStyle(b).color);
     const releaseDecision=await holdRequest(p,electron,mobile,'/respond');
     try{
       await reject.click();
       await reject.locator('.status-spin').waitFor();
       assert.equal(await reject.locator('.status-spin').evaluate(icon=>getComputedStyle(icon).color),ink);
       assert.ok(await reject.isDisabled());
       assert.ok(await requests.first().locator('button[value=accept]').isDisabled());
       assert.equal(await reject.evaluate(b=>b.offsetHeight),height);
     }finally{await releaseDecision()}
   }else await requests.first().locator('.chat-review-actions button').first().click();
   await requests.first().waitFor({state:'detached'});
   await session.getByText('发送中…',{exact:true}).waitFor();
   try{
     assert.ok(await session.getByRole('button',{name:'撤回排队消息'}).isDisabled());
   }finally{await releaseDelivery()}
   await session.locator('.session-transcript').getByText('Deliver queue once',{exact:false}).first().waitFor();
   assert.equal(execFileSync('sqlite3',[db,"SELECT count(*) FROM events WHERE task_id='"+taskForReview+"' AND kind='started' AND json_extract(payload,'$.prompt') LIKE 'Deliver queue once%'"]).toString().trim(),'1');

   await p.getByRole('button',{name:'上下文窗口'}).click();
   await p.getByRole('button',{name:labels.compact,exact:true}).click();
   await p.getByText('已压缩',{exact:true}).waitFor();
   await p.keyboard.press('Escape');
   await session.locator('.session-send-actions > .chat-stop').waitFor({state:'detached'});
   await composer.fill('Review interrupted delivery');
   await interrupt(p,electron,mobile,'/reply');
   await session.locator('.chat-send').click();
   await session.getByText('上次发送结果待确认').waitFor();
   if(mobile)assert.equal(await session.locator('.session-error').innerText(),labels.connectionFailed);
   assert.equal(await composer.inputValue(),'Review interrupted delivery');
   assert.ok(await session.locator('.chat-send').isDisabled());
   await session.getByRole('button',{name:'已核对记录'}).click();
   await session.locator('.session-error').waitFor({state:'hidden'});
   await composer.fill('Follow up '+device);
   const send=session.locator('.chat-send'),sendBox=await send.boundingBox();
   const releaseReply=await holdRequest(p,electron,mobile,'/reply');
   await send.click();
   try {
     await session.locator('.chat-send[aria-busy=true] .spin').waitFor();
     assert.ok(await send.isDisabled());
     // Let pointerup and the iOS keyboard viewport update run before measuring.
     await p.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
     assert.deepEqual(await send.boundingBox(),sendBox,'The active send target stays in place');
     await composer.fill('Next draft');
     await session.locator('.session-scroll').focus();
   } finally {await releaseReply()}
   await session.locator('.chat-send[aria-busy=false]').waitFor();
   assert.equal(await composer.inputValue(),'Next draft');
   assert.ok(await session.locator('.session-scroll').evaluate(el=>el===document.activeElement),'Delivery must not move focus back to the composer');
   await composer.fill('');
   await session.locator('.session-transcript').getByText('Follow up '+device,{exact:true}).first().waitFor();
   const taskId=execFileSync('sqlite3',[db,"SELECT id FROM tasks WHERE topic_id='"+topic.id+"'"]).toString().trim();
   const seed=(from,to)=>execFileSync('sqlite3',[db,`WITH RECURSIVE seq(i) AS (VALUES(${from}) UNION ALL SELECT i+1 FROM seq WHERE i<${to}) INSERT INTO events(task_id,kind,payload) SELECT '${taskId}','message.steered',json_object('prompt','Reading marker '||i) FROM seq`]);
   const diagram=JSON.stringify({prompt:'~~~mermaid\nflowchart LR\n A-->B\n~~~'});
   execFileSync('sqlite3',['-cmd','.timeout 5000',db,"INSERT INTO events(task_id,kind,payload) VALUES ('"+taskId+"','message.steered','"+diagram+"')"]);
   await session.locator('.embedded-diagram svg .node').first().waitFor();
   assert.equal(await p.locator('#cala-mermaid').count(),0,'release the compressed diagram bundle after first use');
   await session.locator('.diagram-trigger').first().click();
   const diagramPreview=p.locator('.session-picture');
   const canvas=diagramPreview.locator('.diagram-viewport');
   await canvas.locator('img').evaluate(img=>img.decode());
   assert.equal(await canvas.evaluate(el=>getComputedStyle(el).backgroundColor),'rgba(0, 0, 0, 0)');
   await diagramPreview.getByText('100%',{exact:true}).waitFor();
   await diagramPreview.getByRole('button',{name:labels.zoomIn}).click();
   await diagramPreview.getByText('125%',{exact:true}).waitFor();
   await diagramPreview.getByRole('button',{name:labels.resetZoom}).click();
   await diagramPreview.getByText('100%',{exact:true}).waitFor();
   await diagramPreview.getByRole('button',{name:labels.dismissProject}).click();
   await diagramPreview.waitFor({state:'hidden'});
   seed(1,95);
   const scroll=session.locator('.session-scroll');
   await session.getByText('Reading marker 95',{exact:true}).waitFor();
   if(!mobile){
     await composer.fill('Keep my draft');
     await composer.press('Meta+f');
     const find=session.locator('.session-find input');
     await find.fill('reading marker');
     await session.locator('.session-find output').getByText('1/95',{exact:true}).waitFor();
     await find.press('Enter');
     await session.locator('.chat-message:has(.session-find-current)').filter({hasText:'Reading marker 94'}).waitFor();
     await find.press('Shift+Enter');
     await session.locator('.chat-message:has(.session-find-current)').filter({hasText:'Reading marker 95'}).waitFor();
     await find.press('Escape');
     assert.equal(await composer.inputValue(),'Keep my draft');
     assert.ok(await composer.evaluate(el=>el===document.activeElement));
     await composer.fill('');
   }
   const bottom=()=>scroll.evaluate(el=>el.scrollHeight-el.scrollTop-el.clientHeight);
   const layout=()=>p.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
   const longDraft='Check the translations in the sidebar.\n'.repeat(18);
   await scroll.evaluate(el=>el.scrollTop=el.scrollHeight);
   await layout();
   await composer.fill(longDraft);
   await layout();
   assert.ok(Math.abs(await bottom())<=2,'a growing composer hid the latest reply');
   await composer.fill('');
   await layout();
   await scroll.evaluate(el=>el.scrollTop-=42);
   await layout();
   const lastRead=await scroll.evaluate(el=>el.scrollTop);
   await composer.fill(longDraft);
   await layout();
   assert.ok(Math.abs(await scroll.evaluate(el=>el.scrollTop)-lastRead)<=2,'typing interrupted reading near the bottom');
   await composer.fill('');
   const anchor=session.getByText('Reading marker 77',{exact:true});
   await anchor.evaluate(n=>n.scrollIntoView({block:'center'}));
   await layout();
   assert.ok(await anchor.evaluate(n=>{
     const row=n.getBoundingClientRect(),area=n.closest('.session-scroll').getBoundingClientRect();
     return row.top>=area.top&&row.bottom<=area.bottom;
   }),'resizing the composer must not undo a scroll to an earlier message');
   const offset=()=>anchor.evaluate(n=>n.getBoundingClientRect().top-n.closest('.session-scroll').getBoundingClientRect().top);
   const before=await offset();
   seed(96,145);
   await session.getByText('Reading marker 145',{exact:true}).waitFor();
   assert.ok(Math.abs(await offset()-before)<4,'append moved reading anchor: '+before+' -> '+await offset());
   const back=session.locator(mobile?'.mobile-session-heading > .session-back':'.session-toolbar > .session-back').first();
   const picture=await p.locator('.session-compose:visible').screenshot({scale:'css'});
   const report=['|Project|Locale|Revision|Tests|Started|Finished|Status|',
     '|---|---|---|---:|---|---|---|',
     '|North Coast|Français|51d0a9b|100|15:34|16:02|Complete|',
     '', '```ts', 'const locale = "fr";', '```', '', '> ```txt', '> Rapport', '> ```','','![composer.png](data:image/png;base64,'+picture.toString('base64')+')'].join('\n');
   const sibling=await api('/v1/tasks',{topic_id:topic.id,title:'Second reading task',prompt:report});
   await back.click();
   await session.waitFor({state:'hidden'});
   await p.locator('[data-board-task="'+sibling.id+'"]:visible').click();
   const table=session.locator('.chat-user .message-table');
   await table.waitFor();
   const reading=await session.locator('.chat-user .chat-markdown').first().evaluate(el=>{
     const style=getComputedStyle(el);
     return [style.fontSize,parseFloat(style.lineHeight)/parseFloat(style.fontSize),
       getComputedStyle(document.querySelector('.session-compose textarea')).fontSize];
   });
   assert.equal(reading[0],mobile?'17px':'15px');
   assert.equal(reading[2],reading[0]);
   assert.ok(reading[1]>=1.5);
   assert.ok(await table.evaluate(el=>{
     const cell=el.querySelector('td:nth-child(2)');
     return getComputedStyle(el).borderRadius==='12px'&&cell.offsetHeight<60&&el.closest('.session-scroll').scrollWidth===el.closest('.session-scroll').clientWidth;
   }),'Markdown cells wrap within a scrollable table, never the conversation');
   if(mobile){
     await table.press('ArrowRight',{delay:100});
     await p.waitForFunction(()=>document.querySelector('.message-table')?.scrollLeft>0);
   }
   const thumb=session.locator('.chat-user .markdown-image');
   await thumb.locator('img').evaluate(img=>img.decode());
   await thumb.evaluate(el=>el.scrollIntoView({block:'center',behavior:'instant'}));
   await layout();
   // Git metadata can finish loading above the transcript while the viewer is open.
   // Its height changes scrollTop, but the visible image must stay in place.
   const chatState=()=>thumb.evaluate(image=>{
     const {expanded,toolsOpen}=image.closest('.session-page').dataset;
     const {x,y}=image.getBoundingClientRect();
     return {expanded,toolsOpen,x,y};
   });
   const beforePreview=await chatState();
   await thumb.click();
   const viewer=p.locator('.session-picture');
   await viewer.locator('img').evaluate(img=>img.decode());
   assert.ok(await viewer.evaluate(el=>{
     const style=getComputedStyle(el);
     return style.backgroundColor==='rgba(0, 0, 0, 0)'&&style.boxShadow==='none'&&
       el.querySelector('header').getBoundingClientRect().bottom<=el.querySelector('img').getBoundingClientRect().top;
   }),'The preview must leave the image unframed and the controls above it');
   await viewer.getByRole('button',{name:labels.zoomIn}).click();
   await viewer.getByText('125%').waitFor();
   if(mobile)await viewer.getByRole('button',{name:labels.dismissProject}).tap();
   else await p.keyboard.press('Escape');
   await viewer.waitFor({state:'hidden'});
   assert.deepEqual(await chatState(),beforePreview,'The image dialog must preserve the conversation and file tabs');
   const copies=session.locator('.message-code-bar [data-copy-code]');
   for(const copy of [copies.first(),copies.nth(1)]){
     const size=await copy.boundingBox();
     if(mobile)assert.ok(size.height>=44);
     await copy.click();
     await copy.filter({hasText:labels.copied}).waitFor();
     assert.equal((await copy.boundingBox()).width,size.width);
   }
   await back.click();
   await p.locator('[data-board-task="'+taskId+'"]:visible').click();
   await anchor.waitFor();
   assert.ok(Math.abs(await offset()-before)<4,'return moved reading anchor: '+before+' -> '+await offset());
   await scroll.evaluate(n=>n.scrollTop=n.scrollHeight);
   console.log(device,'history append and return');
   await session.locator(mobile?'.mobile-session-heading > .session-back':'.session-toolbar > .session-back').first().click();
   await session.waitFor({state:'hidden'});
   console.log(device,'approvals and follow-up');
   const createTopic=p.locator(mobile?'.cala-mobile-create:visible':'.project-entry:has([aria-current=page]) .project-new-topic:visible');
   await createTopic.click();
   const create=p.locator('.topic-create-dialog');
   await p.waitForFunction(()=>{
     const rect=document.querySelector('.topic-create-dialog')?.getBoundingClientRect();
     // The iOS keyboard and its accessory bar reduce the visible workspace.
     const area=document.querySelector('.workspace-app').getBoundingClientRect();
     return rect&&Math.abs(rect.x+rect.width/2-innerWidth/2)<1&&Math.abs(rect.y+rect.height/2-area.top-area.height/2)<1;
   });
   const topicInput=create.locator('textarea');
   const projectSkill=path.join(dir,'project','.agents','skills','cala-prepare');
   fs.mkdirSync(projectSkill,{recursive:true});
   fs.writeFileSync(path.join(projectSkill,'SKILL.md'),'---\nname: cala-prepare\ndescription: Prepare changes\n---\nRead notes');
   fs.writeFileSync(path.join(dir,'project','cala-brief.md'),'Brief');
   await topicInput.fill('$cala-prepare');
   await suggestion.waitFor();
   await topicInput.press('Escape');
   await suggestion.waitFor({state:'hidden'});
   assert.ok(await create.isVisible());
   await topicInput.fill('/cala-prepare');
   await suggestion.waitFor();
   if(mobile)await suggestion.tap();else await topicInput.press('ArrowRight');
   assert.equal(await topicInput.inputValue(),'$cala-prepare ');
   await topicInput.fill('Read @cala-brief');
   await suggestion.waitFor();
   if(mobile)await suggestion.tap();else await topicInput.press('Enter');
   assert.equal(await topicInput.inputValue(),'Read @cala-brief.md ');
   await topicInput.fill('');
   await create.locator('input[type=file]').setInputFiles(files[0]);
   assert.ok(await topicInput.evaluate(input=>input.checkValidity()));
   assert.ok(await create.locator('button[type=submit]').isEnabled());
   await create.locator('.creation-attachment button').click();
   assert.ok(await create.locator('button[type=submit]').isDisabled());
   if(mobile){
     const mode=create.locator('.mobile-disclosure > summary');
     assert.equal(await create.locator('.execution-options').isVisible(),false);
     await p.screenshot({path:path.join(dir,'mobile-new-topic.png'),animations:'disabled',scale:'css'});
     await mode.tap();
     await create.getByRole('switch',{name:labels.race,exact:true}).click();
     await create.locator('.race-fields').waitFor();
     await p.screenshot({path:path.join(dir,'mobile-new-race.png'),animations:'disabled',scale:'css'});
     await create.getByRole('switch',{name:labels.race,exact:true}).click();
     await mode.tap();
     await create.locator('.combined-agent-trigger').tap();
     const picker=p.locator('.combined-agent-panel');
     await picker.locator('.agent-model-option').filter({hasText:'fixture-lead'}).tap();
     const effort=p.locator('.agent-effort-menu');
     await effort.waitFor();
     assert.ok(await effort.evaluate(menu=>{
       const rect=menu.getBoundingClientRect();
       return rect.left>=0&&rect.right<=innerWidth&&rect.top>=0&&rect.bottom<=innerHeight;
     }),'Touch users can reach every effort level');
     await p.keyboard.press('Escape');
     await effort.waitFor({state:'hidden'});
     await p.keyboard.press('Escape');
     await picker.waitFor({state:'hidden'});
   }
   const prompt='Slow creation '+device;
   await create.locator('textarea').fill(prompt);
   const releaseCreation=await holdRequest(p,electron,mobile,'/v1/topics/start');
   await create.locator('button[type=submit]').click();
   try{
     await p.keyboard.press('Escape');await p.keyboard.press('Enter');await p.keyboard.press('Enter');
     assert.ok(await create.isVisible());
     assert.ok(await create.locator('.sheet-dismiss').isDisabled());
   }finally{await releaseCreation()}
   await session.getByRole('heading',{name:prompt,exact:true}).waitFor();
   assert.equal(execFileSync('sqlite3',[db,"SELECT count(*) FROM topics WHERE title='"+prompt+"'"]).toString().trim(),'1');
   await session.locator('.session-transcript').getByText('Fixture completed',{exact:true}).first().waitFor();
   await back.click();
   await session.waitFor({state:'hidden'});
   const createdCard=p.locator('.execution-card').filter({has:p.locator('.execution-title').getByText(prompt,{exact:true})});
   const direct=createdCard.locator('.execution-task[data-state=done] [data-direct]');
   await direct.and(p.locator(':focus')).waitFor();
   const firstId=await direct.getAttribute('data-board-task');
   assert.equal(await createdCard.getByText(prompt,{exact:true}).evaluateAll(nodes=>nodes.filter(n=>n.getBoundingClientRect().width>1).length),1);
   assert.equal(await createdCard.getByRole('button',{name:new RegExp(prompt)}).and(direct).count(),1);
   const heading=createdCard.locator('summary.execution-heading');
   await heading.press('Enter');
   await p.keyboard.press('Tab');
   assert.ok(!await direct.evaluate(button=>button===document.activeElement),'Tab entered a closing card');
   await direct.waitFor({state:'hidden'});
   await heading.press('Enter');
   await direct.waitFor();
   if(mobile)await p.route('**/v1/agents',route=>route.abort('failed'),{times:1});
   await direct.press('Enter');
   await session.getByRole('heading',{name:prompt,exact:true}).waitFor();
   if(mobile){
     await session.locator('.session-model-control .combined-agent-trigger').click();
     const picker=p.locator('.combined-agent-panel');
     await picker.getByRole('button',{name:labels.reloadAccessOptions}).waitFor();
     await picker.getByText('fixture-worker',{exact:true}).waitFor();
     assert.equal(await picker.getByText(labels.modelListUnavailable).count(),0);
     await picker.getByRole('button',{name:labels.reloadAccessOptions}).click();
     await picker.locator('.agent-access button[aria-pressed=true]').waitFor();
     await p.keyboard.press('Escape');
   }
   await composer.fill('Check attachments');
   // Exercise the shared paste path without writing to the machine's clipboard.
   const shot=(await composer.screenshot({scale:'css'})).toString('base64');
   const paste=await composer.evaluate((input,data)=>{
     const clipboardData=new DataTransfer();
     const image=new File([Uint8Array.from(atob(data),c=>c.charCodeAt(0))],'draft.png',{type:'image/png'});
     clipboardData.items.add(image);
     return input.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData}));
   },shot);
   assert.equal(paste,false);
   await p.waitForFunction(()=>document.querySelector('.session-attachment img')?.naturalWidth>0);
   assert.equal(await composer.inputValue(),'Check attachments');
   await composer.fill('');
   if(mobile)await send.tap();else await composer.press('Enter');
   await session.locator('.chat-user[data-pictures-only]').waitFor({state:'attached'});
   await p.waitForFunction(()=>document.querySelector('.chat-pictures img')?.naturalWidth>0);
   await session.locator('.session-transcript').getByText('Fixture completed',{exact:true}).nth(1).waitFor();
   await composer.fill('Check attachments');
   await session.locator('.session-compose input[type=file]').setInputFiles(files[0]);
   await session.locator('.session-attachment button').press('Enter');
   await session.locator('.session-attach:focus').waitFor();
   await session.locator('.session-compose input[type=file]').setInputFiles(files);
   const uploads=[];
   const trackUpload=request=>{
     if(request.url().endsWith('/v1/attachments'))uploads.push(request.postDataJSON().name);
   };
   if(mobile)p.on('request',trackUpload);
   await interrupt(p,electron,mobile,'/v1/attachments',files[1].name);
   await send.click();
   await session.locator('.session-error').waitFor();
   assert.equal(await session.locator('.session-queue').count(),0);
   await back.click();
   await direct.and(p.locator(':focus')).waitFor();
   await direct.press('Enter');
   await session.locator('.session-attachment').nth(1).waitFor();
   assert.equal(await composer.inputValue(),'Check attachments');
   const finishUpload=await holdRequest(p,electron,mobile,'/reply');
   try{
     await send.click();
     await session.locator('.chat-send[aria-busy=true]').waitFor();
     await back.click();
     await direct.and(p.locator(':focus')).waitFor();
     await direct.press('Enter');
     await session.locator('.chat-send[aria-busy=true]').waitFor();
     assert.equal(await session.locator('.session-attachment').count(),2);
     assert.equal(await session.locator('.session-queue').count(),0);
     await composer.fill('approve');
   }finally{await finishUpload()}
   const sent=session.locator('.chat-user').filter({hasText:'Check attachments'});
   await sent.locator('.chat-attachments').waitFor();
   if(mobile){
     p.off('request',trackUpload);
     assert.deepEqual(uploads.sort(),[files[0].name,files[1].name,files[1].name],'only retry the failed upload');
   }
   assert.deepEqual(await sent.locator('.chat-attachments>span').allTextContents(),files.map(file=>file.name));
   assert.doesNotMatch(await sent.innerText(),/Cala attachment:/);
   await session.locator('.chat-send[aria-busy=false]').waitFor();
   assert.equal(await composer.inputValue(),'approve');
   assert.equal(await session.locator('.session-attachment,.session-queue').count(),0);
   await session.locator('.session-send-actions > .chat-stop').waitFor({state:'hidden'});
   await send.click();
   await session.locator('.session-request').waitFor();
   await back.click();
   await session.waitFor({state:'hidden'});
   const approval=createdCard.locator('.execution-attention[data-board-task="'+firstId+'"]');
   await approval.and(p.locator(':focus')).waitFor();
   await approval.click();
   await session.locator('.session-request:focus-within').waitFor();
   await session.getByRole('button',{name:'停止',exact:true}).click();
   await session.getByRole('button',{name:'继续执行',exact:true}).click();
   await session.getByRole('button',{name:'继续执行',exact:true}).waitFor({state:'detached'});
   await back.click();
   await session.waitFor({state:'hidden'});
   const createdId=await createdCard.evaluate(el=>el.closest('[data-reading-id]').dataset.readingId);
   const duplicate=await api('/v1/tasks',{topic_id:createdId,title:prompt,prompt:'Independent task with the same title'});
   const rows=createdCard.locator('.execution-task-link');
   await rows.nth(1).waitFor();
   assert.equal(await createdCard.locator('[data-direct]').count(),0);
   assert.deepEqual((await rows.evaluateAll(nodes=>nodes.map(el=>el.dataset.boardTask))).sort(),[firstId,duplicate.id].sort());
   console.log(device,'slow Topic submission, direct request, interrupt, resume and two identical titles');
   if(!mobile){
     await rows.nth(1).press('Enter');
     await session.getByRole('heading',{name:prompt,exact:true}).waitFor();
     await p.keyboard.press('Meta+k');
     const destination=device+' scroll check 39';
     await search.fill(destination);
     await results.locator('[aria-selected=true]').getByText(destination,{exact:true}).waitFor();
     await search.press('Enter');
     await session.waitFor({state:'hidden'});
     await p.locator('.goto-located:focus').getByText(destination,{exact:true}).waitFor();
     console.log(device,'Go To from a session keeps focus on the new destination');
   }
  }catch(error){
    failures.push(error);console.error(device,error.message);
    await p.screenshot({path:path.join(dir,device+'-failure.png'),scale:'css'}).catch(()=>{});
  }
 }
 if(failures.length)throw new AggregateError(failures,'Workspace journeys failed');
};
