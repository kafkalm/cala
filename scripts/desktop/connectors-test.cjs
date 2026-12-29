const assert = require('node:assert/strict');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {ready, settings, tap, button} = require('./settings-steps.cjs');

// Use the standalone workers built by desktop/build-connectors.mjs. Install
// them into the disposable Core without signing in to either service.
const env={CALA_EXTENSION_SOURCE_DIR:path.resolve(__dirname,'../../connectors/dist')};
async function install(ctx) {
  require('node:sqlite');
  for (const service of ['slack','feishu']) {
    await ctx.api('extensions/'+service+'/install',{});
    assert.equal((await ctx.api('extensions'))[service].ready,true);
  }
}
async function removed(ctx) {
  const state=await ctx.api('extensions');
  assert.equal(state.feishu.installed,true);
  assert.equal(state.slack.installed,false);
}
async function reference({ctx,page,shot,settings}) {
  await install(ctx);
  await settings(3);
  const add=page.getByRole('button',{name:'添加机器人',exact:true});
  await add.nth(1).waitFor();
  await shot('connector-installed');
  await add.first().click();
  const menu=page.locator('.connector-brands');
  await menu.waitFor();
  await shot('connector-brands');
  await page.keyboard.press('Escape');
  await menu.waitFor({state:'hidden'});
  await add.nth(1).click();
  const dialog=page.locator('.connector-dialog');
  await dialog.waitFor();
  await shot('connector-fields');
  await page.keyboard.press('Escape');
  await dialog.waitFor({state:'hidden'});
  const remove=page.getByRole('button',{name:'卸载 Slack 连接器'});
  const prompt=page.locator('.connector-confirm');
  await remove.click();
  await prompt.waitFor();
  await shot('connector-confirm');
  await page.keyboard.press('Escape');
  await prompt.waitFor({state:'hidden'});
  assert.equal((await ctx.api('extensions')).slack.installed,true);
  await remove.click();
  await prompt.getByRole('button',{name:'卸载',exact:true}).click();
  await prompt.waitFor({state:'hidden'});
  await ctx.until(async()=>!(await ctx.api('extensions')).slack.installed);
  await removed(ctx);
  await page.waitForTimeout(550);
  await shot('connector-removed');
}
module.exports={env,run:reference};

if(require.main===module) {
  Object.assign(process.env,env);
  withCore(async ctx=>{
    await install(ctx);
    const uninstall = tap('卸载 Slack 连接器','1339,276') + ' until=uninstall:true';
    const steps=[
      ready,settings.connections,
      button('添加机器人 · Slack',1270),
      'move=5,3 connector-installed',
      tap('添加机器人 · 飞书 / Lark','1233,190'),
      'until=brands:true wait=320 move=5,3 connector-brands key=escape until=brands:false',
      tap('添加机器人 · Slack','1233,276'),
      'until=connector:true wait=420 move=5,3 connector-fields key=escape until=connector:false',
      uninstall,'wait=320 move=5,3 connector-confirm key=escape until=uninstall:false probe=cancel',
      uninstall,tap('卸载','1310,372'),'until=uninstall:false,error:false move=5,3 wait=410 connector-removed'
    ];
    await native(ctx,steps.join(' ').split(' '),async mark=>{
      assert.equal(mark,'cancel');
      assert.equal((await ctx.api('extensions')).slack.installed,true);
    });
    await removed(ctx);
  }).catch(e=>{console.error(e);process.exitCode=1});
}
