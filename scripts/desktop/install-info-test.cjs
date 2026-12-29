// Inspect installation plans in an unconfigured workspace. Do not install any software.
const assert = require('node:assert/strict');
async function plan(c) {
  const {agents} = await c.api('agents/installations');
  const rows = agents.flatMap((a,i)=> !a.installed && a.installable && a.operation?.status!=='running'
    ? [{i,command:a.install_command||a.id}] : []).slice(0,2);
  assert.equal(rows.length,2);
  return rows;
}
exports.reference = async ({ctx,page,open,shot,esc}) => {
  await open();
  const rows = await plan(ctx);
  const list = page.locator('.setup-agent');
  const trigger = list.nth(rows[0].i).locator('.install-info-trigger');
  const next = list.nth(rows[1].i);
  const popup = page.locator('.install-info-popup');
  const before = await next.boundingBox();
  await trigger.hover();
  await popup.waitFor();
  await shot('install-hover',true);
  const code = popup.locator('code');
  assert.equal(await code.textContent(),rows[0].command);
  await code.hover();
  await page.waitForTimeout(440);
  assert(await popup.isVisible());
  assert.deepEqual(await next.boundingBox(),before);
  await page.mouse.move(950,280);
  await popup.waitFor({state:'hidden'});
  await trigger.click();
  await shot('install-pinned');
  assert(await popup.isVisible());
  await esc();
  await popup.waitFor({state:'hidden'});
  await page.keyboard.press('Enter');
  await popup.waitFor();
  await page.mouse.click(523,378);
  await popup.waitFor({state:'hidden'});
  for(const row of rows)await list.nth(row.i).locator('.setup-checkbox').click();
  const batch=page.locator('.setup-main>footer .install-info-trigger');
  await batch.hover();
  await popup.waitFor();
  await shot('install-batch',true);
  assert.deepEqual(await popup.locator('code').allTextContents(),rows.map(r=>r.command));
  await page.mouse.move(826,595);
  await popup.waitFor({state:'hidden'});
  for(const row of rows)await list.nth(row.i).locator('.setup-checkbox').click();
  for(let i=0;i<2;i++)await page.locator('.setup-primary').click();
  const purpose=page.locator('.setup-main .install-info-trigger:visible').first();
  await purpose.hover();
  const tooltip=page.locator('.connector-info-popup');
  await tooltip.waitFor();
  await shot('install-purpose',true);
  assert.equal(await tooltip.textContent(),await purpose.getAttribute('aria-label'));
  await page.mouse.move(5,3);
  await tooltip.waitFor({state:'hidden'});
  assert.deepEqual(await plan(ctx),rows);
  console.log('PASS plan text, hover, geometry, pin, Escape, Enter, outside, batch, purpose');
};
if(require.main===module){
  process.env.EMPTY='1';
  process.env.SETUP='1';
  const {withCore}=require('./core.cjs');
  const {native}=require('./native.cjs');
  withCore(async c=>{
    const rows=await plan(c);
    const y=106+58*rows[0].i;
    const check=rows.flatMap(r=>['click=547,'+(106+58*r.i),'wait=230']);
    await native(c,[
      'wait=1500','wait=1390','expect=setup:0,section:0,theme:false',
      'move=1390,'+y,'wait=740','expect=install_info:true','install-hover',
      'move=1280,'+(y+40),'wait=480','expect=install_info:true',
      'move=950,280','wait=440','expect=install_info:false',
      'click=1390,'+y,'move=5,3','wait=610','expect=install_info:true','install-pinned',
      'key=escape','wait=320','expect=install_info:false,setup:0',
      'key=enter','wait=410','expect=install_info:true',
      'click=523,378','wait=340','expect=install_info:false',
      ...check,'expect=selected:2','move=1279,829','wait=740','expect=install_info:true','install-batch',
      'move=826,595','wait=480','expect=install_info:false',...check,'expect=selected:0',
      'click=1367,833','wait=400','click=1367,833','wait=470','expect=section:2',
      'move=663,106','wait=720','expect=install_info:true','install-purpose',
      'move=5,3','wait=440','expect=install_info:false,setup:0,error:false',
    ],null,{installed:false});
    assert.deepEqual(await plan(c),rows);
    console.log('PASS hover, pin, Escape, Enter, outside, batch, purpose');
  }).catch(e=>{ console.error(e);process.exitCode=1; });
}

