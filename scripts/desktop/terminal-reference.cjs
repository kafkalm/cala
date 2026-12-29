// Real shell and Core in the disposable checkout used by tools-test.cjs.
const {usingIME} = require('./input-reference.cjs');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

async function start({page, checkout, click}) {
  await checkout();
  await click('.session-expand');
  await page.keyboard.press('Meta+t');
  await page.locator('.terminal-pane .xterm-screen').first().click();
  await page.waitForTimeout(960);
  const key = name => page.keyboard.press(name);
  const type = value => page.keyboard.type(value);
  const line = async (value, delay = 0) => {
    await page.keyboard.type(value, {delay});
    await key('Enter');
    await page.waitForTimeout(720);
  };
  return {key, type, line};
}

async function terminal(d) {
  const {page, shot} = d;
  const {key, line} = await start(d);
  await shot('term-workspace');
  await usingIME(page,async (mark,commit) => {
    await mark('zhong');
    await shot('term-ime');
    await mark('中文🦀');
    await shot('term-ime-wide');
    await commit('中文');
  });
  await shot('term-text');
  await key('Control+u');
  await line('printf "\\033[32m✓中文\\033[0m\\n"', 18);
  await shot('term-color');
  for (const [name, action, panes] of [
    ['term-split','Meta+d',2], ['term-three','Meta+Shift+d',3],
    ['term-zoom','Meta+Shift+Enter',1], ['term-two','Meta+w',2],
    ['term-one','Meta+w',1], ['closed-term','Meta+w',0]
  ]) {
    await key(action);
    await page.waitForTimeout(290);
    const visible=await page.locator('.terminal-pane:visible').count();
    console.log('Pane transition',name,'keyboard',visible);
    if(action==='Meta+w' && visible!==panes){
      // Record focus routing separately. Also exercise the visible close control.
      const button=page.locator(panes?'[data-close-pane=true]':'.tool-tab[data-active=true] .tool-tab-close').first();
      console.log('Closing with button',name);
      await button.click();
    }
    await page.waitForFunction(n=>[...document.querySelectorAll('.terminal-pane')].filter(x=>x.offsetWidth).length===n,panes);
    await shot(name);
  }
}

async function images(d) {
  const {ctx,page,shot}=d;
  const fixtures=require('./terminal-test.cjs').imageInputs(ctx);
  const {line,key}=await start(d);
  const show=async (name, frame=name)=>{
    const command=fixtures[name][0];
    assert.ok(command.startsWith('text='));
    await line(command.slice(5));
    if(frame)await shot('term-'+frame,false,220);
  };
  await show('probe');
  fs.accessSync(path.join(ctx.dir,'probe.py.verified'));
  await show('green','kitty');
  await show('del','delete');
  await show('sixel');
  await show('files','iip');
  // Sample both 120ms frames independently of the screenshot phase,
  // using the same Xterm layer as desktop/tests/terminal-images.electron.cjs.
  const colors=await page.evaluate(async()=>{
    const samples=new Set();
    for(let i=0;i<32;i++){
      await new Promise(resolve=>setTimeout(resolve,40));
      const layer=document.querySelector('.xterm-image-layer-top');
      if(!layer)continue;
      const scale=layer.height/layer.getBoundingClientRect().height;
      const pixel=y=>layer.getContext('2d').getImageData(4,Math.round(y*scale),1,1).data;
      if(pixel(4)[1]<245||pixel(40)[1]<245)throw Error('Missing PNG or JPEG');
      samples.add(Array.from(pixel(76).slice(0,3)).join(','));
    }
    return [...samples];
  });
  assert.ok(colors.includes('255,0,0')&&colors.includes('0,0,255'),JSON.stringify(colors));
  console.log('PASS image protocol and both GIF frames');
  await show('large',null);
  await page.locator('.terminal-host .xterm-screen').evaluate(el=>{
    el.deltas=[];
    el.addEventListener('wheel',e=>el.deltas.push([e.deltaY,e.wheelDeltaY]),{capture:true,passive:true});
  });
  await page.mouse.move(835,332);
  for(let i=0;i<20;i++)await page.mouse.wheel(0,-86);
  await shot('term-scroll-images');
  const deltas=await page.locator('.terminal-host .xterm-screen').evaluate(el=>el.deltas);
  console.log('Terminal image input',JSON.stringify(deltas));
  if(!deltas.length)throw Error('No terminal wheel event');
  await page.mouse.move(835,332);
  for(let i=0;i<32;i++)await page.mouse.wheel(0,-86);
  await shot('term-old-images');
  await key('Meta+k');
  await page.waitForTimeout(380);
  await show('local');
  await key('Meta+k');
  await page.waitForTimeout(320);
  await show('small','thumbnail');
  await show('detail','restored');
  await show('reset');
}

async function links(d) {
  const {page, shot, tap} = d;
  const {key, type, line} = await start(d);
  await line('mkdir -p "中文 docs" && printf "first\\nsecond\\nthird\\n" > "中文 docs/notes.md"');
  await type('cd 中');
  await shot('term-directory');
  await tap(878,280);
  await page.waitForTimeout(350);
  await key('Enter');
  await page.waitForTimeout(820);
  await type('cat no');
  await shot('term-completion-dir');
  await key('Meta+Backspace');
  await line("printf '\\033[2J\\033[H\\033]1337;CurrentDir=%s\\007notes.md:3:2\\n' \"$PWD\"; cd ..");
  await page.mouse.move(764,212);
  await shot('term-reference',true);
  await tap(764,212);
  await shot('term-reference-open');
}

async function failed(d) {
  const {page, shot, tap} = d;
  const {key, line} = await start(d);
  const link = async file => {
    await page.mouse.move(5,3);
    await line("printf '\\033[2J\\033[H"+file+"\\n'");
    await page.mouse.move(784,231);
    await page.mouse.move(764,212,{steps:11});
    await page.waitForTimeout(390);
    console.log('Link target',file,await page.evaluate(()=>getComputedStyle(document.elementFromPoint(764,212)).cursor));
    await tap(764,212);
  };
  await link('absent.txt');
  await shot('term-reference-missing',true,790);
  await link('/tmp/cala-unavailable.png');
  await shot('term-reference-error',true);
  await key('a');
  await shot('term-reference-resume',true);
  await key('Meta+Backspace');
  await link('totals.txt:1');
  await shot('term-reference-retry',false,1210);
  console.log('Opened totals.txt',await page.locator('.tool-tab').filter({hasText:'totals.txt'}).count());
}

async function narrow(d) {
  const {ctx, page, shot} = d;
  const {key, type, line} = await start(d);
  const record = path.join(ctx.dir,'history-result');
  await line('git branch feature/real-branch && touch example-{000..079}.md', 18);
  await type('git ch');
  await page.waitForTimeout(390);
  await key('Tab');
  await shot('term-branch-options');
  await type('fe');
  await page.waitForTimeout(380);
  await key('Escape');
  await key('Meta+Backspace');
  await key('Meta+d');
  await page.locator('.terminal-pane .xterm-screen').nth(1).waitFor();
  await page.waitForTimeout(820);
  await type('cat example-');
  await page.waitForTimeout(410);
  await key('ArrowUp');
  await shot('term-narrow');
  await type('079');
  await page.waitForTimeout(440);
  await key('Meta+Backspace');
  await line('echo history-ok > "'+record+'"');
  fs.renameSync(record,record+'.first');
  await type('echo hist');
  await shot('term-prediction');
  await key('ArrowRight');
  await key('Enter');
  await shot('term-accepted',false,830);
  assert.equal(fs.readFileSync(record,'utf8').trim(),'history-ok');
}

async function globalTools({page,shot,tap}) {
  await tap(1402,27);
  await page.locator('.terminal-pane .xterm-screen').first().waitFor();
  await shot('global-tools',false,980);
  await tap(1373,78);
  await shot('global-add');
  await tap(1241,160);
  await shot('global-two');
  await page.keyboard.press('Meta+w');
  await page.waitForTimeout(500);
  await page.keyboard.press('Meta+d');
  await page.locator('.terminal-pane').nth(1).waitFor();
  await tap(664,78);
  await page.keyboard.press('Meta+w');
  await page.waitForTimeout(540);
  await tap(666,78);
  await page.keyboard.press('Control+w');
  await shot('global-back');
}

// Only act on the disposable Core's own terminal command. Verify the
// selected PID again in the confirmation strip before accepting it.
async function stopProcess(d) {
  const {page,ctx,shot,click,pick}=d;
  const {line}=await start(d);
  await line('sleep 40');
  const children=async()=> (await ctx.api('device/processes')).processes
    .filter(row=>row.group==='terminal' && row.name==='sleep');
  await ctx.until(async()=> (await children()).length===1);
  const [{pid}]=await children();
  assert.ok(Number.isInteger(pid));
  await click('.resource-trigger');
  await page.locator('.resource-columns button').last().click();
  await click('.resource-summary button');
  await pick('按类型分组');
  await click('.resource-expand[aria-label="终端"]');
  const process=page.locator('.resource-process[tabindex]').filter({
    has:page.locator('small').filter({hasText:new RegExp('^'+pid+'$')})
  });
  await process.waitFor();
  await process.hover();
  await shot('resource-run',true);
  const footer=page.locator('.resource-panel footer:not(.resource-summary)');
  async function prompt(){
    await process.click({button:'right'});
    await click('.agent-picker-menu [role=menuitem]');
    await footer.waitFor();
    assert.equal(await footer.locator('b').textContent(),'sleep');
    assert.equal(await footer.locator('small').textContent(),String(pid));
  }
  await prompt();
  await shot('resource-prompt',true);
  await footer.locator('button').first().click();
  await footer.waitFor({state:'hidden'});
  assert.ok((await children()).some(row=>row.pid===pid));
  await prompt();
  await footer.locator('button').last().click();
  await ctx.until(async()=> !(await children()).some(row=>row.pid===pid));
  await footer.waitFor({state:'hidden'});
  await process.waitFor({state:'detached'});
  await shot('resource-stopped');
}

module.exports = {stopProcess, images, terminal, links, failed, narrow, globalTools};
