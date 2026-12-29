// Each scenario uses its own Core. Reload the renderer to check persisted settings.
async function projectSettings({page, settings}) {
  await settings(7);
  await page.locator('.settings-project-item').filter({hasText:'Checkout'}).first().click();
  await page.waitForTimeout(890);
}
async function project(ctx) {
  const snapshot = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  return snapshot.projects.find(p=>p.name==='Checkout');
}
async function spaceEdited({ctx,page,click,tap,settings,shot,esc,open}) {
  await settings(6);
  await click('.emoji-trigger');
  await page.waitForTimeout(390);
  await page.keyboard.type('鲸');
  await page.waitForTimeout(440);
  await page.keyboard.press('Enter');
  await page.locator('.emoji-grid button').first().click();
  await ctx.until(async()=> (await ctx.api('spaces')).some(s=>s.icon==='🐳'));
  await shot('space-picked');
  await tap(540,330);
  await page.waitForTimeout(520);
  await tap(649,327);
  await page.waitForTimeout(580);
  const input=page.locator('.settings-space-name input');
  await input.fill('鲸鱼工作区');
  await input.press('Enter');
  await ctx.until(async()=> (await ctx.api('spaces')).some(s=>s.name==='鲸鱼工作区'));
  await shot('space-edited');
  await click('.emoji-trigger');
  await page.waitForTimeout(470);
  await tap(581,272);
  await page.waitForTimeout(340);
  await page.mouse.move(661,432);
  // Electron loads more emoji near the bottom. One wheel impulse would stop at page 1.
  // Each step is smaller than the 64 px load threshold.
  for (let step=0;step<121;step++) {
    await page.mouse.wheel(0,32);
    await page.waitForTimeout(52);
  }
  await page.waitForFunction(()=>Math.abs(document.querySelector('.emoji-results').scrollTop-121*32)<1,null,{timeout:3600});
  await shot('emoji-deep');
  await page.mouse.move(661,432);
  for (let step=0;step<18;step++) {
    await page.mouse.wheel(0,800);
    await page.waitForTimeout(100);
  }
  await page.waitForFunction(()=>{
    const list=document.querySelector('.emoji-results');
    return list && list.scrollHeight-list.clientHeight-list.scrollTop<1;
  });
  const bottom=await page.locator('.emoji-results').evaluate(list=>{
    const buttons=[...list.querySelectorAll('.emoji-grid button')];
    const edge=list.getBoundingClientRect().left+list.clientWidth;
    const wide=buttons.filter(button=>button.getBoundingClientRect().left+button.scrollWidth>edge+1);
    return {count:buttons.length,width:list.clientWidth,height:list.clientHeight,
      scrollWidth:list.scrollWidth,scrollHeight:list.scrollHeight,
      last:buttons.at(-1).textContent,overflow:wide.length,
      widths:[...new Set(wide.map(button=>button.scrollWidth))],
      samples:wide.slice(0,4).map(button=>button.textContent)};
  });
  console.log('Emoji viewport',JSON.stringify(bottom));
  await shot('emoji-bottom');
  await page.locator('.emoji-grid button').last().click();
  const saved=icon=>ctx.until(async()=> (await ctx.api('spaces')).find(s=>s.id==='personal')?.icon===icon);
  await saved(bottom.last);
  await page.mouse.move(5,3);
  await shot('emoji-last-picked');
  await click('.emoji-trigger');
  await page.locator('.emoji-panel input').fill('鲸');
  await page.locator('.emoji-grid button').first().click();
  await saved('🐳');
  console.log('PASS picked final emoji and restored whale');
  await esc();
  await open();
  await settings(6);
  await shot('space-reopen');
}
async function projectAgent(base) {
  const {ctx,page,tap,shot,esc,open}=base;
  const tabs=page.locator('.project-settings-tabs [role=tab]');
  await projectSettings(base);
  await tabs.nth(2).click();
  await page.waitForTimeout(600);
  await tap(1348,377);
  await shot('project-commander');
  await tap(790,316);
  await page.waitForTimeout(710);
  await shot('project-picker');
  await page.locator('.agent-model-option').filter({hasText:'fixture-lead'}).first().hover();
  const high=page.locator('.agent-effort-menu button').filter({hasText:/^高$/}).first();
  await high.waitFor();
  await page.waitForTimeout(450);
  await shot('project-pick-lead',true);
  await high.click();
  await ctx.until(async()=> (await project(ctx)).default_model==='fixture-lead');
  await shot('project-confirm-lead');
  await tap(1351,377);
  await shot('project-off');
  await tabs.nth(3).click();
  await page.waitForTimeout(930);
  await tap(882,381);
  await shot('project-channels');
  await esc();
  await open();
  await projectSettings(base);
  await shot('project-saved');
  await tabs.nth(2).click();
  await shot('project-saved-agent');
}
async function extensionOrder(base) {
  const {ctx,page,tap,shot,esc,open}=base;
  const id=(await project(ctx)).id;
  const state=()=>ctx.api('projects/'+id+'/card-extensions?include_defaults=true');
  await projectSettings(base);
  await tap(1109,434);
  await page.waitForTimeout(820);
  await tap(1178,659);
  await page.waitForTimeout(580);
  await tap(1132,609);
  await shot('extension-filtered');
  await tap(1132,531);
  await page.waitForTimeout(490);
  await esc();
  await tap(1309,658);
  await page.waitForTimeout(590);
  await page.mouse.move(1282,792);
  await page.waitForTimeout(330);
  const git=page.locator('.extension-setting[data-id=git]');
  await git.locator('button').nth(2).click();
  await ctx.until(async()=> (await state()).custom?.find(r=>r.id==='git')?.zone==='footer');
  await shot('extension-shift');
  await tap(1322,656);
  await page.waitForTimeout(490);
  await tap(1335,739);
  await shot('extension-disabled');
  await tap(1341,388);
  await page.waitForTimeout(960);
  await tap(1336,545);
  await page.waitForTimeout(780);
  await ctx.until(async()=> !(await state()).defaults.find(r=>r.id==='usage').enabled);
  await page.locator('.settings-back').click();
  await page.locator('.settings-back').waitFor({state:'hidden'});
  await shot('board-extensions');
  await open();
  await projectSettings(base);
  await shot('custom-saved');
  await tap(699,435);
  await ctx.until(async()=> (await state()).custom===null);
  await shot('extension-reset');
}
async function groupSpace({ctx,page,tap,shot}) {
  const key=(k)=>page.keyboard.press(k);
  async function group() {
    await tap(65,209);
    const input=page.locator('.project-editor input').first();
    await input.fill('工具组');
    await input.press('Enter');
    await page.waitForTimeout(350);
  }
  await group();
  await shot('group-keyboard');
  await tap(81,84);
  await shot('grouped-spaces');
  await tap(96,174);
  await shot('grouped-new-space');
  await tap(531,425);
  await page.waitForTimeout(390);
  await page.keyboard.type('鲸');
  await page.waitForTimeout(540);
  await key('Enter');
  await page.locator('.emoji-grid button').first().click();
  await page.waitForTimeout(250);
  await tap(692,425);
  await page.keyboard.type('桌面研发');
  await key('Enter');
  await ctx.until(async()=> (await ctx.api('spaces')).some(s=>s.name==='桌面研发' && s.icon==='🐳'));
  await page.waitForTimeout(710);
  await shot('space-created');
  await group();
  await tap(87,84);
  await page.waitForTimeout(310);
  await key('Home');
  await key('Enter');
  await shot('space-return');
}
module.exports={spaceEdited:{run:spaceEdited},projectAgent:{run:projectAgent},extensionOrder:{run:extensionOrder},groupSpace:{run:groupSpace}};
