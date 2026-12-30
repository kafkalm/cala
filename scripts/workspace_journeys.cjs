const labels=require('../desktop/src/i18n/locales/zh-CN.json');
// Run through smoke_workspace_ui.cjs --journeys with the packaged iOS interface.
const assert=require('node:assert/strict');
const {execFileSync}=require('node:child_process');
const path=require('node:path');
const fs=require('node:fs');

// Drop exactly one transport request. All successful operations still hit the real Core.
async function interrupt(p,pathPart,bodyText='',method=''){
 const url='**'+pathPart+'*';
 const handle=async route=>{
   if(method&&route.request().method()!==method)return route.continue();
   if(!(route.request().postData()||'').includes(bodyText))return route.continue();
   await route.abort('failed');await p.unroute(url,handle);
 };
 await p.route(url,handle);
}

// Hold the transport until the UI has rendered its in-flight state.
async function holdRequest(p,suffix){
 let release;
 const gate=new Promise(resolve=>{release=resolve});
 const url='**'+suffix;
 await p.route(url,async route=>{await gate;await route.continue()},{times:1});
 return release;
}

async function settingsJourney(p,project,api,dir){
 const button=name=>p.getByRole('button',{name,exact:true});
 await button('设置').click();
 await p.getByRole('button',{name:/运行中发送/}).click();
 await p.getByRole('menuitemradio',{name:labels.queueAfterThisTurn}).click();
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
 await connections.locator('.connector-card .connector-heading[data-read-only]').first().waitFor();
 const extensions=await api('/v1/extensions');
 for(const [i,service] of ['feishu','slack'].entries()){
   const card=connections.locator('.connector-card').nth(i);
   const extension=extensions[service];
   const status=extension.external?'systemManaged':extension.ready?'installed':'notInstalled';
   await card.getByText(labels[status],{exact:true}).waitFor();
   if(extension.current)assert.equal(await card.getByText(extension.current,{exact:true}).count(),0);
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

module.exports=async function journeys({phone,space,project,api,dir}){
 try{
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

   const p=phone, device='iOS';
   const layout=()=>p.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
   const button=(name)=>p.getByRole('button',{name,exact:true});
   p.setDefaultTimeout(9000);
   await settingsJourney(p,project,api,dir);
   execFileSync('sqlite3',[path.join(dir,'core','cala.sqlite'),`WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<85)
     INSERT INTO radar_findings(id,project,title,kind,auto_start) SELECT 'review-'||i,'${project.id}','Review finding '||i,'issue',0 FROM n`]);
   {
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
     assert.ok((await icon.innerText()).trim(),'saved project icon must reach mobile');
     const projects=(await api('/v1/workspace/spaces/'+space.id+'/snapshot')).projects;
     const other=projects.find(row=>row.name==='Cala Test 2');
     const sample=await api('/v1/topics',{project_id:other.id,title:'跨项目看板测试'});
     const tabs=p.locator('.mobile-tabs');
     await tabs.getByRole('button',{name:'看板',exact:true}).click();
     await checkMobileControls(p,'.duo-goto-trigger');
     assert.equal(await tabs.locator('[aria-current=page]').getAttribute('aria-label'),'看板');
     await p.locator('.mobile-stages [data-stage=EXECUTING]').click();
     const source=p.locator('[id^="topic-"][id*="'+sample.id+'"] .topic-project');
     await source.waitFor();
     assert.ok((await source.innerText()).includes(other.icon));
     await p.locator('.topic-project').filter({hasText:project.name,hasNotText:'Cala Test 2'}).first().waitFor();
     await checkBoardIcons(p);
     await p.screenshot({path:path.join(dir,'mobile-kanban.png'),animations:'disabled',scale:'css'});
     await tabs.getByRole('button',{name:'项目',exact:true}).click();
     await icon.waitFor();
   }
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
   await p.locator('.duo-goto-trigger').click();
   const search=p.getByRole('combobox');
   await search.fill(device+' scroll check');
   const results=p.locator('.goto-results');
   await results.locator('[role=option][aria-setsize="64"]').first().waitFor();
   assert.ok(await results.getByRole('option').count()<40);
   assert.equal(await results.evaluate(el=>getComputedStyle(el).scrollbarWidth),'none');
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
   await p.locator('.goto-result[title^="'+late.title+' · "]').waitFor();
   assert.equal(await option.getAttribute('aria-selected'),'true');
   const card=p.locator('[id^="topic-"][id*="'+topic.id+'"]');
   await search.press('Enter');
   await card.locator('.execution-title').waitFor();
   await checkBoardIcons(p);
   {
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
   const middle=p.locator('[id^="topic-"][id*="'+scrollTopics[23].id+'"]');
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
   await interrupt(p,'/v1/topics/'+topic.id,'','PATCH');
   await rename.getByRole('textbox').click();
   const nameY=(await rename.getByRole('textbox').boundingBox()).y;
   await rename.getByRole('textbox').press('Enter');
   await rename.getByRole('alert').waitFor();
   assert.equal(await rename.getByRole('textbox').inputValue(),topic.title+' updated');
   assert.ok(Math.abs((await rename.getByRole('textbox').boundingBox()).y-nameY)<1);
   await rename.getByRole('button',{name:'保存'}).click();
   await card.getByText(topic.title+' updated',{exact:true}).waitFor();
   await p.waitForFunction(id=>document.querySelector('[id^="topic-"][id*="'+id+'"]').querySelector('.topic-more')===document.activeElement,topic.id);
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
   {
     await p.locator('.token-day-detail').scrollIntoViewIfNeeded();
     await p.screenshot({path:path.join(dir,'mobile-token-detail.png'),animations:'disabled',scale:'css'});
   }
   await p.locator('.token-content[aria-busy=false]').waitFor();
   const previous=await p.locator('.token-summary').innerText();
   await interrupt(p,'/token-activity');
   await button('刷新统计').click();
   await p.locator('.token-error').waitFor();
   assert.equal(await p.locator('.token-summary').innerText(),previous);
   await p.locator('.token-error button').click();
   await p.locator('.token-error').waitFor({state:'detached'});
   await p.locator('.token-content[aria-busy=false]').waitFor();
   const scopePicker=p.locator('.token-filter').first();
   await scopePicker.click();
   await interrupt(p,'/token-activity');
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
   await p.setViewportSize({width:320,height:568});
   await taskDraft.fill('Inspect the attachment list\n'.repeat(29)+'Final line');
   await taskDraft.press('End');
   const beforeFiles=await endOfDraft();
   const files=[1,2].map(n=>({name:'note-'+n+'.txt',mimeType:'text/plain',buffer:Buffer.from('note '+n)}));
   const extra=Array.from({length:6},(_,n)=>({...files[0],name:'Release notes '+n+'.md'}));
   await form.locator('input[type=file]').setInputFiles([...files,...extra]);
   await p.waitForFunction(()=>{
     const tray=document.querySelector('.topic-create-dialog .topic-attachment-tray');
     return tray.scrollWidth-tray.clientWidth-tray.scrollLeft<1;
   });
   {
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
   {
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
   await interrupt(p,'/v1/attachments','note-2.txt');
   await submitTask.click();
   await form.getByRole('alert').waitFor();
   assert.equal(await form.locator('textarea').inputValue(),'multi');
   assert.equal(await form.locator('.creation-attachment').count(),8);
   assert.ok(Math.abs((await submitTask.boundingBox()).y-taskPlacement.y)<1);
   await interrupt(p,'/run','','POST');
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
   await suggestion.tap();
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
   await ghost.tap();
   assert.equal(await composer.inputValue(),'帮我检查这次提交的改动');
   await composer.fill('multi');
   const buttonColors=el=>[getComputedStyle(el).color,getComputedStyle(el).backgroundColor];
   const sendColors=await session.locator('.chat-send').evaluate(buttonColors);
   // Use a tap so WebKit keeps the keyboard open while Send turns into Stop.
   await session.locator('.chat-send').tap();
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
   {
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
       await layout();
       assert.equal(await composer.inputValue(),'旋转后保留草稿');
       assert.ok(await composer.evaluate(el=>el===document.activeElement));
       await session.locator('.session-attachment').waitFor();
       const input=await composer.boundingBox(),send=await session.locator('.chat-send').boundingBox();
       assert.equal(Math.abs(input.y-send.y)<4,width>height,'wide composer shares one row');
       assert.ok(send.y+send.height<=height&&input.width>=140);
     }
     await p.setViewportSize({width:669,height:951});
     await layout();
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
   const tools=session.locator('.session-tools');
   {
     assert.equal(await tools.getByRole('button',{name:labels.newToolTab}).count(),0);
     await tools.locator('.files-row').filter({hasText:'cala-notes.md'}).first().click();
     await tools.locator('.tool-document-bar').waitFor();
     assert.equal(await tools.getByRole('button',{name:labels.edit,exact:true}).count(),0);
     await p.screenshot({path:path.join(dir,'mobile-review.png'),animations:'disabled',scale:'css'});
   }
   async function chooseDocument(){
     const picker=p.waitForEvent('filechooser');
     await tools.getByRole('button',{name:labels.toolsOpenFile,exact:true}).click();
     return picker;
   }
   const choose=await chooseDocument();
   await choose.setFiles({name:'review.md',mimeType:'text/markdown',buffer:Buffer.from('# Reading\n\nA passage for review.')});
   await tools.locator('.tool-tab').filter({hasText:'cala-notes.md'}).locator('.tool-tab-close').click();
   const passage=tools.getByText('A passage for review.',{exact:true});
   const addNote=async ()=>{
     assert.equal(await tools.locator('.tool-document-bar').getByRole('button',{name:'添加批注'}).count(),0);
     await tools.getByRole('button',{name:'添加批注'}).tap();
   };
   await passage.selectText();
   await addNote();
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
   await passage.tap({position});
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
   const releaseDelivery=await holdRequest(p,'/reply');
   const requests=session.locator('.session-request');
   const remoteId=await requests.first().getAttribute('data-request-id');
   const taskForReview=execFileSync('sqlite3',[db,"SELECT id FROM tasks WHERE topic_id='"+topic.id+"'"]).toString().trim();
   const pending=(await api('/v1/tasks/'+taskForReview+'/requests')).requests;
   const remote=pending.find(r=>r.id===remoteId)||pending[0];
   await api('/v1/tasks/'+taskForReview+'/requests/'+remote.id+'/respond',{response:{kind:'approval',action_id:remote.interaction.actions[0].id}});
   await p.waitForFunction(()=>document.querySelectorAll('.session-request').length===1);

   {
     const reject=requests.first().locator('button[value=decline]');
     const height=await reject.evaluate(b=>b.offsetHeight);
     const ink=await reject.evaluate(b=>getComputedStyle(b).color);
     const releaseDecision=await holdRequest(p,'/respond');
     try{
       await reject.click();
       await reject.locator('.status-spin').waitFor();
       assert.equal(await reject.locator('.status-spin').evaluate(icon=>getComputedStyle(icon).color),ink);
       assert.ok(await reject.isDisabled());
       assert.ok(await requests.first().locator('button[value=accept]').isDisabled());
       assert.equal(await reject.evaluate(b=>b.offsetHeight),height);
     }finally{await releaseDecision()}
   }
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
   await interrupt(p,'/reply');
   const interrupted=p.waitForRequest('**/reply');
   await session.locator('.chat-send').click();
   await session.getByText('上次发送结果待确认').waitFor();
   const operationId=await (await interrupted).headerValue('Idempotency-Key');
   assert.ok(operationId);
   assert.equal(await session.locator('.session-error').innerText(),labels.operationUnknown.replace('{id}',operationId));
   assert.equal(await composer.inputValue(),'Review interrupted delivery');
   assert.ok(await session.locator('.chat-send').isDisabled());
   await session.getByRole('button',{name:'已核对记录'}).click();
   await session.locator('.session-error').waitFor({state:'hidden'});
   await composer.fill('Follow up '+device);
   const send=session.locator('.chat-send'),sendBox=await send.boundingBox();
   const releaseReply=await holdRequest(p,'/reply');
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
   // A new unread result opens at the end instead of restoring a scroll anchor.
   await session.locator('.session-status[data-status=completed]').waitFor();
   await session.locator('.session-scroll').evaluate(node=>node.scrollTop=node.scrollHeight);
   const unread=()=>execFileSync('sqlite3',[db,"SELECT unread_event FROM tasks WHERE id='"+taskId+"'"]).toString().trim();
   for(let i=0;i<100&&unread();i++)await new Promise(done=>setTimeout(done,50));
   assert.equal(unread(),'');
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
   const bottom=()=>scroll.evaluate(el=>el.scrollHeight-el.scrollTop-el.clientHeight);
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
   const back=session.locator('.mobile-session-heading > .session-back').first();
   const picture=await p.locator('.session-compose:visible').screenshot({scale:'css'});
   const report=['|Project|Locale|Revision|Tests|Started|Finished|Status|',
     '|---|---|---|---:|---|---|---|',
     '|North Coast|Français|51d0a9b|100|15:34|16:02|Complete|',
     '', '```ts', 'const locale = "fr";', '```', '', '> ```txt', '> Rapport', '> ```','','![composer.png](data:image/png;base64,'+picture.toString('base64')+')'].join('\n');
   const sibling=await api('/v1/tasks',{topic_id:topic.id,title:'Second reading task',prompt:report});
   await back.click();
   await session.waitFor({state:'hidden'});
   await p.locator('[data-board-task*="'+sibling.id+'"]:visible').click();
   const table=session.locator('.chat-user .message-table');
   await table.waitFor();
   const reading=await session.locator('.chat-user .chat-markdown').first().evaluate(el=>{
     const style=getComputedStyle(el);
     return [style.fontSize,parseFloat(style.lineHeight)/parseFloat(style.fontSize),
       getComputedStyle(document.querySelector('.session-compose textarea')).fontSize];
   });
   assert.equal(reading[0],'17px');
   assert.equal(reading[2],reading[0]);
   assert.ok(reading[1]>=1.5);
   assert.ok(await table.evaluate(el=>{
     const cell=el.querySelector('td:nth-child(2)');
     return getComputedStyle(el).borderRadius==='12px'&&cell.offsetHeight<60&&el.closest('.session-scroll').scrollWidth===el.closest('.session-scroll').clientWidth;
   }),'Markdown cells wrap within a scrollable table, never the conversation');
   {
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
   await viewer.locator('.picture-viewport[aria-busy=true]').waitFor({state:'hidden'});
   await layout();
   assert.ok(await viewer.evaluate(el=>{
     const style=getComputedStyle(el);
     return style.backgroundColor==='rgba(0, 0, 0, 0)'&&style.boxShadow==='none'&&
       el.querySelector('header').getBoundingClientRect().bottom<=el.querySelector('img').getBoundingClientRect().top;
   }),'The preview must leave the image unframed and the controls above it');
   await viewer.getByRole('button',{name:labels.zoomIn}).click();
   await viewer.getByText('125%').waitFor();
   await viewer.getByRole('button',{name:labels.dismissProject}).tap();
   await viewer.waitFor({state:'hidden'});
   assert.deepEqual(await chatState(),beforePreview,'The image dialog must preserve the conversation and file tabs');
   const copies=session.locator('.message-code-bar [data-copy-code]');
   for(const copy of [copies.first(),copies.nth(1)]){
     const size=await copy.boundingBox();
     assert.ok(size.height>=44);
     await copy.click();
     await copy.filter({hasText:labels.copied}).waitFor();
     assert.equal((await copy.boundingBox()).width,size.width);
   }
   await back.click();
   await p.locator('[data-board-task*="'+taskId+'"]:visible').click();
   await anchor.waitFor();
   assert.ok(Math.abs(await offset()-before)<4,'return moved reading anchor: '+before+' -> '+await offset());
   await scroll.evaluate(n=>n.scrollTop=n.scrollHeight);
   console.log(device,'history append and return');
   await session.locator('.mobile-session-heading > .session-back').first().click();
   await session.waitFor({state:'hidden'});
   console.log(device,'approvals and follow-up');
   const createTopic=p.locator('.cala-mobile-create:visible');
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
   await suggestion.tap();
   assert.equal(await topicInput.inputValue(),'$cala-prepare ');
   await topicInput.fill('Read @cala-brief');
   await suggestion.waitFor();
   await suggestion.tap();
   assert.equal(await topicInput.inputValue(),'Read @cala-brief.md ');
   await topicInput.fill('');
   await create.locator('input[type=file]').setInputFiles(files[0]);
   assert.ok(await topicInput.evaluate(input=>input.checkValidity()));
   assert.ok(await create.locator('button[type=submit]').isEnabled());
   await create.locator('.creation-attachment button').click();
   assert.ok(await create.locator('button[type=submit]').isDisabled());
   {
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
   const releaseCreation=await holdRequest(p,'/v1/topics/start');
   await create.locator('button[type=submit]').click();
   try{
     await p.keyboard.press('Escape');await p.keyboard.press('Enter');await p.keyboard.press('Enter');
     assert.ok(await create.isVisible());
     assert.ok(await create.locator('.sheet-dismiss').isDisabled());
   }finally{await releaseCreation()}
   // Core titles this Topic asynchronously with the fixture agent.
   const generatedTitle='Fixture completed';
   await session.getByRole('heading',{name:prompt,exact:true}).waitFor();
   assert.equal(execFileSync('sqlite3',[db,"SELECT count(DISTINCT topic_id) FROM tasks WHERE prompt='"+prompt+"'"]).toString().trim(),'1');
   await session.locator('.session-transcript').getByText(generatedTitle,{exact:true}).first().waitFor();
   await back.click();
   await session.waitFor({state:'hidden'});
   const createdCard=p.locator('.execution-card').filter({has:p.locator('.execution-title').getByText(generatedTitle,{exact:true})});
   const direct=createdCard.locator('.execution-task[data-state=done] [data-direct]');
   await direct.and(p.locator(':focus')).waitFor();
   const firstId=JSON.parse(await direct.getAttribute('data-board-task'))[1];
   assert.equal(await createdCard.locator('.execution-title,.execution-task-title').getByText(generatedTitle,{exact:true}).evaluateAll(nodes=>nodes.filter(n=>n.getBoundingClientRect().width>1).length),1);
   assert.equal(await createdCard.getByRole('button',{name:new RegExp(generatedTitle)}).and(direct).count(),1);
   const heading=createdCard.locator('summary.execution-heading');
   await heading.press('Enter');
   await p.keyboard.press('Tab');
   assert.ok(!await direct.evaluate(button=>button===document.activeElement),'Tab entered a closing card');
   await direct.waitFor({state:'hidden'});
   await heading.press('Enter');
   await direct.waitFor();
   await p.route('**/v1/agents',route=>route.abort('failed'),{times:1});
   await direct.press('Enter');
   await session.getByRole('heading',{name:prompt,exact:true}).waitFor();
   {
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
   await send.tap();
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
   p.on('request',trackUpload);
   await interrupt(p,'/v1/attachments',files[1].name);
   await send.click();
   await session.locator('.session-error').waitFor();
   assert.equal(await session.locator('.session-queue').count(),0);
   await back.click();
   await direct.and(p.locator(':focus')).waitFor();
   await direct.press('Enter');
   await session.locator('.session-attachment').nth(1).waitFor();
   assert.equal(await composer.inputValue(),'Check attachments');
   const finishUpload=await holdRequest(p,'/reply');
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
   {
     p.off('request',trackUpload);
     assert.deepEqual(uploads.sort(),[files[0].name,files[1].name,files[1].name],'only retry the failed upload');
   }
   assert.deepEqual(await sent.locator('.chat-attachments>span').allTextContents(),files.map(file=>file.name));
   assert.doesNotMatch(await sent.innerText(),/Cala attachment:/);
   await session.locator('.chat-send[aria-busy=false]').waitFor();
   assert.equal(await composer.inputValue(),'approve');
   assert.equal(await session.locator('.session-attachment,.session-queue').count(),0);
   await session.locator('.session-transcript').getByText('Fixture completed',{exact:true}).nth(2).waitFor();
   await session.locator('.session-send-actions > .chat-stop').waitFor({state:'hidden'});
   await send.click();
   await session.locator('.session-request').waitFor();
   await back.click();
   await session.waitFor({state:'hidden'});
   const approval=createdCard.locator('.execution-attention[data-board-task*="'+firstId+'"]');
   await approval.and(p.locator(':focus')).waitFor();
   await approval.click();
   await session.locator('.session-request:focus-within').waitFor();
   const taskPath='/v1/tasks/'+firstId;
   const thread=(await api(taskPath)).session.native_session_id;
   assert.ok(thread);
   await session.getByRole('button',{name:'停止',exact:true}).click();
   await session.locator('.session-status[data-status=interrupted]').waitFor();
   await composer.fill('Resume after interrupt');
   await send.tap();
   await session.locator('.session-transcript').getByText('Resume after interrupt',{exact:true}).waitFor();
   await session.locator('.session-status[data-status=completed]').waitFor();
   assert.equal((await api(taskPath)).session.native_session_id,thread);
   await back.click();
   await session.waitFor({state:'hidden'});
   const createdId=await createdCard.evaluate(el=>JSON.parse(el.closest('[data-reading-id]').dataset.readingId)[1]);
   const duplicate=await api('/v1/tasks',{topic_id:createdId,title:generatedTitle,prompt:'Independent task with the same title'});
   const rows=createdCard.locator('.execution-task-link');
   await rows.nth(1).waitFor();
   assert.equal(await createdCard.locator('[data-direct]').count(),0);
   assert.deepEqual((await rows.evaluateAll(nodes=>nodes.map(el=>JSON.parse(el.dataset.boardTask)[1]))).sort(),[firstId,duplicate.id].sort());
   console.log(device,'slow Topic submission, direct request, interrupt, resume and two identical titles');
 }catch(error){
   await phone.screenshot({path:path.join(dir,'journeys-failure.png'),scale:'css'}).catch(()=>{});
   throw error;
 }
};
