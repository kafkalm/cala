// Electron's Chromium text input protocol exercises marked text and commit.
// The candidate panel and a physical keyboard are outside this measurement.
const assert = require('node:assert/strict');

async function usingIME(page, run) {
  const session = await page.context().newCDPSession(page);
  const mark = text => session.send('Input.imeSetComposition', {
    text, selectionStart: text.length, selectionEnd: text.length
  });
  const commit = text => session.send('Input.insertText', { text });
  try { await run(mark, commit); }
  finally { await session.detach(); }
}

async function sent(ctx, expected) {
  const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
  const task = board.tasks.find(t => t.title === '核对退款金额');
  const log = await ctx.api('events?task_id=' + task.id + '&tail=true');
  assert.equal(log.events.filter(e => e.payload?.prompt === expected).length, 1);
}

async function send({ ctx, page, shot, checkout }) {
  await page.evaluate(() => localStorage.setItem('cala.shortcuts', JSON.stringify({send:'Meta+Enter'})));
  await page.reload();
  await checkout();
  const field = page.locator('.session-compose textarea').first();
  await field.focus();
  await page.keyboard.insertText('🦀');
  await usingIME(page, async (mark, commit) => {
    await mark('zhongwen');
    await mark('中文');
    await shot('ime-marked');
    await commit('中文');
  });
  assert.equal(await field.inputValue(), '🦀中文');
  await shot('ime-chinese');
  await field.press('Enter');
  await page.keyboard.insertText('第二行');
  await field.press('Control+Enter');
  const expected = '🦀中文\n第二行';
  assert.equal(await field.inputValue(), expected);
  await field.press('Meta+Enter');
  await page.waitForTimeout(1800);
  await sent(ctx, expected);
  await shot('ime-sent');
}

async function composition({ ctx, page, shot, checkout, click }) {
  await checkout();
  await click('.session-expand');
  await page.waitForTimeout(590);
  const field = page.locator('.session-compose textarea').first();
  await field.focus();
  await field.press('Escape');
  const rounds = Number(process.env.CALA_IME_ROUNDS || 100);
  let expected;
  await usingIME(page, async (mark, commit) => {
    for (let i = 0; i < rounds; i++) {
      const suffix = 'a'.repeat(i % 17 + 1);
      const before = '🦀' + i + '\n' + suffix;
      const [spelling, word] = i % 2 ? ['shuru', '输入'] : ['zhongwen', '中文'];
      const first = i % 3 === 2, idx = first ? before.indexOf('\n') : before.length;
      expected = before.slice(0, idx) + word + before.slice(idx);
      if (i) await field.press('Meta+a');
      await page.keyboard.insertText('🦀' + i);
      await field.press('Shift+Enter');
      await page.keyboard.insertText(suffix);
      assert.equal(await field.inputValue(), before);
      if (first) {
        await field.press('ArrowUp');
        await field.press('Meta+ArrowRight');
      }
      await mark(spelling);
      if (!i) await shot('ime-spelling');
      await mark(word);
      if (!i) await shot('ime-converted');
      await commit(word);
      assert.equal(await field.inputValue(), expected);
      await field.press('Meta+z');
      assert.equal(await field.inputValue(), before, 'undo ' + i);
      await field.press('Meta+Shift+z');
      assert.equal(await field.inputValue(), expected, 'redo ' + i);
      await mark('ceshi');
      await mark('');
      // ComposerInput ignores Enter for 50 ms following compositionend.
      await page.waitForTimeout(68);
      assert.equal(await field.inputValue(), expected, 'cancel ' + i);
    }
  });
  console.log('Electron IME rounds', rounds);
  await shot('ime-rounds');
  await field.press('Enter');
  await page.waitForTimeout(2050);
  await sent(ctx, expected);
  await shot('ime-receipt');
}

// Match the native AppKit focus path without changing user accessibility settings.
// Chromium exposes the accessibility tree and DOM focus independently.
async function keyboardFocus({page,shot}) {
  const session=await page.context().newCDPSession(page);
  const key=name=>page.keyboard.press(name);
  const first=selector=>page.locator(selector).first();
  const editor=first('.topic-intent');
  const launcher=first('.board-new-topic');
  const menu=first('.board-overflow-trigger');
  const active=locator=>locator.evaluate(el=>el===el.ownerDocument.activeElement);
  const ax=async(role,name)=>{
    const {nodes}=await session.send('Accessibility.getFullAXTree');
    const matches=nodes.filter(n=>!n.ignored && n.role?.value===role && n.name?.value===name);
    assert.equal(matches.length,1,'AX '+role+' '+name);
    return Object.fromEntries(matches[0].properties.map(p=>[p.name,p.value.value]));
  };
  const racing=async on=>{
    await page.locator('.race-toggle [role=switch][aria-checked='+on+']').waitFor();
    assert.equal((await ax('switch','竞赛')).checked,String(on));
  };
  try {
    await session.send('Accessibility.enable');
    await menu.focus();
    assert.ok(await active(menu));
    await key('Tab');
    await shot('ax-create',false,340);
    assert.ok(await active(launcher));
    console.log('AX new topic focused',!!(await ax('button','新建话题')).focused);
    await key('Enter');
    await editor.waitFor();
    await racing(false);
    const toggle=first('.race-toggle [role=switch]');
    await toggle.focus();
    await key('Space');
    await racing(true);
    await shot('ax-racing',false,420);
    assert.ok(await active(toggle));
    await key('Space');
    await racing(false);
    assert.ok(await active(toggle));
    console.log('PASS race switch focus after both Space presses');
    await key('Escape');
    await editor.waitFor({state:'hidden'});
    await shot('ax-return',false,420);
    console.log('Focus after dialog',await active(launcher));
    await launcher.focus();
    await key('Shift+Tab');
    assert.ok(await active(menu));
    await key('Tab');
    await key('Space');
    await editor.waitFor();
    await key('Escape');
    await editor.waitFor({state:'hidden'});
    await first('.project-name:text-is("Checkout")').click();
    const task=first('[data-stage=SHIPPED] .board-task-link');
    await task.focus();
    assert.ok(await active(task));
    await key('Enter');
    const scroll=first('.session-scroll');
    await scroll.waitFor();
    await page.waitForTimeout(810);
    await key('Escape');
    await page.waitForTimeout(350);
    if(await scroll.isVisible())await key('Escape');
    await scroll.waitFor({state:'hidden'});
    await shot('ax-task',false,500);
    console.log('Focus after session',await active(task));
    console.log('PASS tab order, switch states, Escape, Enter and Space');
  } finally {
    await session.detach();
  }
}

async function lifecycle({app, page, checkout, one, reopen, shot}) {
  await checkout();
  const text = '未发草稿';
  const draft = () => one('.session-compose textarea');
  await draft().focus();
  await page.keyboard.insertText(text);
  assert.equal(await draft().inputValue(), text);
  page = await reopen();
  const session = one('.session-scroll');
  if (!await session.isVisible()) {
    await one('.project-name:text-is("Checkout")').click();
    await one('[data-stage=SHIPPED] .board-task-link').click();
  }
  await session.waitFor();
  assert.equal(await draft().inputValue(), text);
  console.log('PASS draft survives window close and activate');
  await page.keyboard.press('Escape');
  if (await session.isVisible()) await page.keyboard.press('Escape');
  await session.waitFor({state:'hidden'});
  const bindings = await app.evaluate(({BrowserWindow,Menu}) => {
    const entries=Menu.getApplicationMenu().items.flatMap(entry => entry.submenu?.items ?? []);
    const item=entries.find(entry=>entry.label==='设置工作区…');
    item.click(item,BrowserWindow.getAllWindows()[0]);
    return entries.some(entry=>entry.label==='管理绑定…');
  });
  assert.ok(bindings);
  await one('.setup-page').waitFor();
  await reopen();
  assert.equal(await one('.setup-page').count(), 0);
  await shot('again',false,1150);
  console.log('PASS setup opens from the app menu and closes on window reopen');
}

module.exports = {lifecycle, usingIME, send, composition, keyboardFocus};
