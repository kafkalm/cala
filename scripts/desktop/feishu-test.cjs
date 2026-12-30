// node scripts/desktop/feishu-test.cjs native | electron
// Both provider choices immediately start online authorization. Inspect the
// menus without activating a provider, including the empty existing-bot list.
const assert = require('node:assert/strict');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {electron} = require('./electron.cjs');
const {ready, settings, tap, button} = require('./settings-steps.cjs');

async function checkAccounts(ctx) {
  assert.deepEqual((await ctx.api('connection-catalog')).feishu, []);
}

async function reference({open, page, shot}) {
  await open('light');
  await page.locator('.sidebar-user-settings').click();
  await page.locator('.settings-navigation button').nth(3).click();
  const home = page.locator('.feishu-cala-panel.is-empty');
  const link = home.getByRole('button', {name: '关联机器人'});
  const add = page.locator('.connector-card').filter({has: home})
    .getByRole('button', {name: '添加机器人', exact: true});
  await link.waitFor();
  await home.getByText('仅本人', {exact: true}).waitFor();
  await shot('feishu-empty');

  async function inspect(trigger, selector, names, frame) {
    await trigger.click();
    const menu = page.locator(selector);
    await menu.waitFor();
    const buttons = menu.locator('button');
    await buttons.last().waitFor();
    assert.deepEqual((await buttons.allTextContents()).map(s => s.trim()), names);
    await shot(frame);
    await page.keyboard.press('Escape');
    await menu.waitFor({state: 'hidden'});
    await link.waitFor();
    assert.equal(await page.locator('.connector-dialog').count(), 0);
  }
  await inspect(add, '.connector-brands', ['飞书', 'Lark'], 'feishu-brands');
  await inspect(link, '.feishu-role-menu', ['添加 飞书', '添加 Lark'], 'feishu-existing');
  await shot('feishu-return');
}

async function gpui(ctx) {
  const add = tap('添加机器人 · 飞书 / Lark', '1233,190');
  const returned = 'until=settings:2,brands:false,connector:false,error:false';
  const steps = [
    ready, settings.connections, button('添加机器人 · 飞书 / Lark', 1270),
    'move=5,3 wait=420 feishu-empty',
    add, 'until=brands:true wait=320 move=5,3 feishu-brands key=escape', returned,
    // The empty card trigger has no explicit AX label. The two choices do.
    'click=1250,252', button('添加 飞书', 320), button('添加 Lark', 120),
    'expect=connector:false move=5,3 wait=320 feishu-existing key=escape',
    returned, 'wait=410 move=5,3 feishu-return',
    // The link popup has no inspection flag on Settings(2). Verify Escape
    // released its overlay by reopening the separate brand menu.
    add, 'until=brands:true key=escape', returned,
  ];
  await native(ctx, steps.join(' ').split(' '));
}

async function main(mode) {
  assert.ok(['native', 'electron'].includes(mode), 'Expected native or electron');
  require('node:sqlite');
  process.env.EMPTY = '1';
  process.env.THEME = 'light';
  delete process.env.SETUP;
  delete process.env.CALA_FEISHU_WORKER;
  process.env.CALA_EXTENSION_SOURCE_DIR = path.resolve(__dirname, '../../connectors/dist');
  // Fail locally if Core cannot find a compatible Node runtime.
  process.env.CALA_CONNECTOR_RELEASE_BASE_URL = 'file:///offline';
  await withCore(async ctx => {
    await checkAccounts(ctx);
    await ctx.api('extensions/feishu/install', {});
    const {feishu} = await ctx.api('extensions');
    assert.equal(feishu.ready, true);
    assert.equal(feishu.external, false);
    await checkAccounts(ctx);
    if (mode === 'native') await gpui(ctx);
    else await electron(ctx, reference);
    await checkAccounts(ctx);
  });
}

if (require.main === module) main(process.argv[2] || 'native').catch(error => {
  console.error(error);
  process.exitCode = 1;
});
