// Exercises the stock desktop UI. Provider and device requests stay on loopback.
const assert = require('node:assert/strict');
const {withCore} = require('./core.cjs');
const {localCommand, unavailableLocal, withProvider, narrowService} = require('./agents-test.cjs');

async function apiActions({ctx, page, shot, settings}) {
  await withProvider(ctx, async ({base, items}) => {
    await settings(5);
    const section = page.locator('.providers-section').last();
    await section.scrollIntoViewIfNeeded();
    await section.locator('.am-detect').click();
    const form = page.locator('.provider-dialog');
    const button = form.locator('button[type=submit]');
    await form.locator('button').nth(1).click();
    await page.getByText('自定义',{exact:true}).last().click();
    await form.locator('button').nth(2).click();
    await shot('api-protocol');
    await page.getByText('OpenAI Responses', {exact:true}).last().click();
    const name = form.locator('input[name=name]');
    await name.fill('Loopback');
    await form.locator('input[name=base_url]').fill(base);
    await form.locator('input[name=api_key]').fill('local-only');
    await button.click();
    await form.waitFor({state:'hidden'});
    await ctx.until(async()=>(await items())[0]?.name === 'Loopback');
    await page.waitForTimeout(510);
    await shot('api-saved');
    const edit = section.locator('.settings-row-actions .am-icon:not(.am-remove)').last();
    await edit.click();
    await shot('api-edit');
    await name.fill('Renamed');
    await button.click();
    await form.waitFor({state:'hidden'});
    const trash = section.locator('.am-remove').last();
    await trash.click();
    const cancel = section.getByRole('button',{name:'取消',exact:true});
    await cancel.waitFor();
    await shot('api-confirm');
    await page.keyboard.press('Escape');
    await cancel.waitFor({state:'hidden'});
    await page.waitForFunction(()=>document.activeElement.matches('.providers-section .am-remove'));
    assert.equal((await items())[0]?.name,'Renamed');
    await page.keyboard.press('Enter');
    await cancel.waitFor();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Enter');
    await ctx.until(async()=>!(await items()).length);
    await shot('api-removed');
  });
}

async function unavailable({ctx,page,shot,settings,resize}) {
  const {current,name}=await unavailableLocal(ctx);
  await settings(5);
  const query=page.locator('.am-search input');
  await query.focus();
  await page.locator('.am-disclosure[aria-expanded=true]').waitFor();
  await query.fill(name);
  await page.mouse.move(5,3);
  const remove=page.locator('.am-available .am-remove');
  await remove.waitFor();
  await page.waitForTimeout(1540);
  await shot('agent-unavailable');
  await resize(1030,810);
  await shot('agent-unavailable-narrow');
  await resize(1440,868);
  await remove.click();
  const dialog=page.getByRole('dialog').last();
  await dialog.waitFor();
  await shot('agent-unavailable-remove');
  await page.keyboard.press('Escape');
  await dialog.waitFor({state:'hidden'});
  assert.equal((await current()).installed,false);
  await remove.click();
  await dialog.locator('.settings-primary').click();
  await remove.waitFor({state:'hidden'});
  assert.equal(await current(),undefined);
  await shot('agent-unregistered');
  console.log('PASS unavailable local Agent focus, filter, cancel and removal');
}
async function registration({ctx,page,shot,settings}) {
  const command = localCommand(ctx);
  const installed = async () => (await ctx.api('agents/installations')).agents.find(a=>a.custom && a.name==='LocalCheck');
  await settings(5);
  await page.locator('.am-available-header .settings-button').first().click();
  const card = page.locator('form.am-agent').filter({has:page.locator('input[name=command]')});
  await card.waitFor();
  await shot('agent-new');
  await card.locator('input[name=name]').fill('LocalCheck');
  await card.locator('input[name=command]').fill(command);
  await shot('agent-registration');
  await card.locator('button[type=submit]').click();
  await ctx.until(async()=>!!(await installed())?.installed);
  await page.waitForTimeout(1440);
  await shot('agent-registered');
  await page.mouse.move(910,350);
  await page.mouse.wheel(0,-1200);
  await page.waitForTimeout(500);
  await page.locator('.am-more[aria-label^=LocalCheck]').click();
  await shot('agent-extra');
  await page.locator('.am-installed .am-remove').last().click();
  await page.getByRole('dialog').last().waitFor();
  await shot('agent-warning');
  await page.keyboard.press('Escape');
  assert.ok((await installed())?.installed);
}

async function modelDefault({page,shot,settings,tap,esc}) {
  await settings(5);
  await tap(834,229);
  await page.bringToFront();
  await page.locator('.agent-model-option').filter({hasText:'fixture-lead'}).hover();
  await page.locator('.agent-effort-menu button').filter({hasText:/^高$/}).first().click();
  await page.waitForTimeout(970);
  await shot('agent-sel');
  await esc();
  await tap(1168,232);
  await page.waitForTimeout(390);
  await tap(1274,293);
  await page.waitForTimeout(510);
  await shot('agent-switch');
}

function deviceActions(mesh) {
  return {env:{EMPTY:'1'},run:async({ctx,page,shot,tap,settings})=>{
    await withCore(async remote=>{
      for(const device of [ctx,remote])
        await device.api('pairing/endpoints',{local_url:device.env.CALA_URL},'PUT');
      await settings(4);
      const peer = page.locator('.device-selected');
      async function select(){
        await page.waitForTimeout(750);
        await tap(1154,286);
        await peer.waitFor();
        await page.waitForTimeout(1220);
      }
      const kind=mesh?'mesh':'direct';
      await tap(1318,113);
      await page.getByText('通过链接配对',{exact:true}).first().click();
      const input=page.locator('.remote-form input');
      await input.waitFor();
      // Neither the invitation nor the live input is part of the report.
      const {link}=await remote.api('pairing/code'+(mesh?'?mesh=true':''),{});
      try{
        await input.fill(link);
        await input.press('Enter');
      }catch{throw Error('Could not enter disposable invitation')}
      await page.locator('.pair-direction').waitFor();
      await input.waitFor({state:'detached'});
      assert.equal((await ctx.api('peers')).peers.length,0);
      await shot('pair-offer-'+kind);
      await page.locator('.pair-confirm .settings-primary').click();
      await ctx.until(async()=>(await ctx.api('peers')).peers.some(p=>p.state==='online'));
      await peer.waitFor();
      await shot('pair-ready-'+kind,false,1830);
      const revoke=async (text,scene)=>{
        const action=peer.getByRole('button',{name:text,exact:true});
        const cancel=peer.getByRole('button',{name:'取消',exact:true});
        await action.click();
        await cancel.waitFor();
        await page.keyboard.press('Escape');
        await cancel.waitFor({state:'hidden'});
        await page.waitForFunction(name=>document.activeElement.textContent===name, text);
        await page.keyboard.press('Enter');
        await cancel.waitFor();
        await shot(scene);
        await page.keyboard.press('Tab');
        await page.keyboard.press('Enter');
        await peer.waitFor({state:'hidden'});
      };
      if(mesh){
        await peer.getByRole('button',{name:'关于 Cala Mesh'}).click();
        const info=page.locator('.mesh-help');
        await info.waitFor();
        await shot('device-mesh-info');
        await page.keyboard.press('Escape');
        await info.waitFor({state:'hidden'});
        await peer.getByRole('switch').first().click();
        await ctx.until(async()=>(await ctx.api('devices')).devices[0]?.mesh===false);
        await revoke('撤销对方访问','revoke-incoming');
        assert.equal((await ctx.api('devices')).devices.length,0);
        assert.equal((await ctx.api('peers')).peers.length,1);
        await select();
      }
      await revoke('解除对这台设备的配对','revoke-outgoing-'+kind);
      assert.equal((await ctx.api('peers')).peers.length,0);
    });
  }};
}

module.exports = {
  offlineDevice:{env:{EMPTY:'1'},run:async({ctx,page,settings,tap,shot})=>{
    await withCore(async remote=>{
      const id=await require('./host-test.cjs').pair(ctx,remote);
      await settings(4);
      await page.waitForTimeout(900);
      await tap(1154,286);
      await page.locator('.device-selected').waitFor();
      process.kill(remote.corePid,'SIGTERM');
      await ctx.until(async()=>(await ctx.api('peers')).peers.find(p=>p.host_id===id).state==='offline');
      await tap(1248,115);
      await shot('device-offline',false,1300);
    });
  }},
  deviceEditors:{env:{EMPTY:'1'},seed:require('./devices-test.cjs').configureAliases,
    run:async({page,settings,tap,shot,esc})=>{
      await settings(4);
      await tap(1329,115);
      await page.waitForTimeout(550);
      await tap(621,558);
      await page.locator('.remote-form input').waitFor();
      await shot('pair-ssh');
      await esc();
      await tap(1312,504);
      await page.waitForTimeout(400);
      await page.keyboard.insertText('invalid');
      await page.keyboard.press('Enter');
      await shot('device-invalid',false,960);
    }
  },
  diskDevice:{run:async({ctx,page,settings,click,tap,shot})=>{
    const root=require('node:path').join(ctx.dir,'new-root');
    require('node:fs').mkdirSync(root);
    const request=()=>ctx.api('git/worktrees');
    await settings(4);
    await page.mouse.move(1167,548);
    await page.mouse.wheel(0,1720);
    await page.waitForTimeout(520);
    await tap(1317,533);
    await ctx.until(async()=>(await request()).fetch_before_create);
    await tap(1302,602);
    await page.getByText(/1 天/).last().click();
    await ctx.until(async()=>(await request()).cleanup_minutes===1440);
    await click('.worktree-summary');
    await page.locator('.worktree-detail').waitFor();
    await shot('device-changed-disks');
    await page.locator('.worktree-chart-heading input').fill('退款');
    await shot('disk-search');
    await click('.worktree-chart button');
    const undo=page.locator('.worktree-chart .settings-link').first();
    await undo.waitFor();
    await shot('disk-archived');
    await undo.click();
    await page.locator('.worktree-chart .settings-button').first().waitFor();
    await click('.worktree-summary');
    await page.waitForTimeout(610);
    const field=page.locator('#worktree-root');
    await field.fill('ignore');
    await field.press('Escape');
    await field.fill(root);
    await field.press('Enter');
    await ctx.until(async()=>(await request()).root===root);
    await click('summary');
    await page.waitForTimeout(640);
    await page.mouse.move(859,763);
    await page.mouse.wheel(0,860);
    await shot('device-changed-advanced');
  }},
  connectorActions:require('./connectors-test.cjs'),
  apiActions:{run:apiActions},
  apiNarrow:{run:async({ctx,page,shot,settings,resize})=>{
    await narrowService(ctx,async name=>{
      await settings(5);
      const remove=page.getByRole('button',{name:'移除 · '+name});
      for(const width of [1030,900]){
        await resize(width,810);
        await remove.waitFor();
        await page.locator('.settings-content').last().evaluate(n=>n.scrollTop=n.scrollHeight);
        await page.waitForTimeout(560);
        await shot(width===1030?'api-narrow':'api-tight');
      }
      await remove.click();
      await shot('api-tight-remove');
      await page.keyboard.press('Escape');
      await remove.waitFor();
      await page.keyboard.press('Enter');
      await page.getByRole('button',{name:'取消',exact:true}).waitFor();
      await page.keyboard.press('Escape');
    });
  }},
  agentRegistration:{run:registration},
  agentUnavailable:{run:unavailable},
  modelDefault:{run:modelDefault},
  directDevice:deviceActions(false),
  meshDevice:deviceActions(true),
};

