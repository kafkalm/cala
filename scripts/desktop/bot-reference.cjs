// The same private Core histories and mutations as bot-test.cjs, observed
// through the reference desktop. Use the real controls for each transition.
const { pendingQuestion, answered, streamResult, botSeed, exportRecords, result, loginTopic } = require('./bot-test.cjs');

function fromPane(kind, run) {
  return {
    seed: ctx => botSeed(ctx, kind),
    run: async actions => {
      await actions.click('.bot-trigger');
      await actions.page.locator('.bot-overview-title').first().waitFor();
      await actions.page.waitForTimeout(940);
      await run(actions);
    },
  };
}
async function say({page, one}, prompt) {
  await one('.bot-composer-wrap textarea').fill(prompt);
  await page.keyboard.press('Enter');
}
async function schedule({click}) {
  await click('.bot-overview-title [data-pane=schedules]');
  await click('.bot-schedule .bot-record');
  await click('.schedule-actions .bot-secondary');
}
async function planState(ctx, match) {
  await ctx.until(async () => match((await ctx.api('bot/schedules')).items));
}
async function memoryState(ctx, match) {
  await ctx.until(async () => match((await ctx.api('bot/memory?space=personal')).items));
}

async function botPaging({page,click,shot}, waitForPage) {
  await click('.bot-trigger');
  const chat=page.locator('.bot-chat-scroll');
  await chat.locator('.bot-entry').nth(59).waitFor({state:'attached'});
  await page.waitForTimeout(1010);
  const measure=async stage=>console.log('Bot paging',stage,JSON.stringify(await chat.evaluate(el=>{
    const top=el.getBoundingClientRect().top;
    const rows=[...el.querySelectorAll('.bot-entry')].map(n=>n.getBoundingClientRect());
    const first=rows.findIndex(r=>r.bottom>=top);
    const earlier=el.querySelector('.bot-earlier')?.getBoundingClientRect();
    const starts=rows.slice(0,2).map(r=>r.top-top+el.scrollTop);
    return {top:el.scrollTop,total:el.scrollHeight,height:el.clientHeight,rows:rows.length,
      first,offset:Math.round(top-rows[first].top),row:rows[first].height,starts,
      earlier:earlier && [earlier.top-top+el.scrollTop,earlier.height]};
  })));
  if (waitForPage) {
    for (const [n,key,ms] of [[50,'near',540],[1,'loaded',680],[1,'next-tick',570],[-1,'reverse-tick',570]]) {
      await page.mouse.move(513,356);
      for (let i=0;i<Math.abs(n);i++) await page.mouse.wheel(0,-Math.sign(n)*86);
      if (key==='loaded') await chat.locator('.bot-entry').nth(67).waitFor({state:'attached'});
      await shot('bot-'+key,false,ms);
      await measure(key);
    }
    return;
  }
  await shot('bot-paging-start');
  await measure('start');
  for(const [x,y,n,key,ms] of [[513,356,52,'up',1250],[505,394,36,'older',610]]){
    await page.mouse.move(x,y);
    for(let i=0;i<n;i++)await page.mouse.wheel(0,-86);
    await shot('bot-'+key,false,ms);
    await measure(key);
  }
  await shot('bot-archive');
  await page.mouse.move(527,481);
  for(let i=0;i<3;i++){
    await page.mouse.wheel(0,-await chat.evaluate(el=>el.scrollHeight));
    await page.waitForTimeout(890);
  }
  await chat.locator('.bot-entry').nth(67).waitFor({state:'attached'});
  await chat.getByText('分别导出所有发行记录',{exact:true}).waitFor();
  await shot('bot-oldest');
}

module.exports = {
  botReveal: {
    seed: loginTopic,
    run:async a=>{
      await a.click('.bot-trigger');
      await say(a,'打开登录页会话');
      await result(a.ctx,'Login session opened');
      await a.page.locator('.session-compose').first().waitFor();
      await a.shot('bot-reveal');
    }
  },
  botMoved: {
    seed: loginTopic,
    run:async a=>{
      await a.click('.bot-trigger');
      await say(a,'稍后打开登录页会话');
      await a.page.getByText('稍后打开登录页会话',{exact:true}).first().waitFor();
      await a.tap(56,357);
      await result(a.ctx,'已保留当前页面。');
      await a.shot('bot-moved');
    }
  },
  botCreated:fromPane('empty',async a=>{
    await say(a,'新建 Cala Test 2');
    await result(a.ctx,'Cala Test 2 Radar opened');
    await a.shot('bot-created');
  }),
  botRespond:fromPane('work',async a=>{
    const {ctx, tap, shot, page, click}=a;
    const action=await pendingQuestion(ctx);
    const request=page.locator('.bot-request');
    await request.getByText('预发布环境',{exact:true}).click();
    await shot('bot-question');
    await request.getByRole('button',{name:'继续',exact:true}).click();
    await answered(ctx,action);
    await request.waitFor({state:'detached'});
    await shot('bot-answered');
    await tap(1364,92);
    await shot('bot-docked');
    await click('[data-pane=pulse]');
    await shot('bot-docked-pulse');
    await tap(1128,257);
    await page.locator('.session-compose').first().waitFor();
    await shot('bot-opened');
    await click('.session-tools-toggle');
    await page.locator('.session-tools-toggle[aria-pressed=true]').waitFor();
    await page.waitForTimeout(420);
    await shot('bot-session-tools');
    await click('.session-tools-toggle');
    await page.locator('.bot-sheet[data-mode=side]').waitFor();
    await shot('bot-session-back');
    await click('.session-expand');
    await page.locator('.session-page[data-expanded=false]').waitFor();
    await shot('bot-collapsed');
  }),
  botRead:fromPane('work',async({ctx,page,shot})=>{
    const before=(await ctx.api("workspace/activity?tab=unread")).unread.length;
    await shot('bot-read',false,2000);
    await page.mouse.move(721,518);
    for(let i=0;i<23;i++)await page.mouse.wheel(0,-86);
    await shot('bot-read-all',false,1580);
    const after=(await ctx.api("workspace/activity?tab=unread")).unread.length;
    console.log('Unread remaining',before,after,'focused',await page.evaluate(()=>document.hasFocus()));
  }),
  botNavigate:fromPane('empty',async actions=>{
    await say(actions,'连续操作');
    const {page,shot}=actions;
    await page.waitForFunction(()=>document.querySelector('.workspace-app')?.dataset.theme==='dark');
    await page.locator('.radar-page').first().waitFor();
    await page.getByText('已核对界面结果 applied',{exact:false}).first().waitFor();
    await shot('bot-radar');
  }),
  botPages: {seed:exportRecords, run:actions=>botPaging(actions,false)},
  botAnchoring: {seed:exportRecords, run:actions=>botPaging(actions,true)},
  botMarkup: fromPane('empty', async actions => {
    const {page, shot} = actions;
    await say(actions, '按项目列出本周的进度。');
    await page.locator('.bot-markdown a[href="https://example.com/guide"]').first().waitFor();
    await shot('bot-week');
    await say(actions, '把发布清单按完成情况列出来。');
    const doc = page.locator('.bot-markdown').filter({hasText:'检查退款流程'}).last();
    await doc.waitFor();
    const markup = await doc.evaluate(el => ({
      links: [...el.querySelectorAll('a')].map(x=>x.href),
      literal: el.innerText.includes('<em>原文</em>'),
      images: el.querySelectorAll('img').length,
    }));
    require('node:assert/strict').deepEqual(markup, {
      links:['https://example.com/docs'], literal:true, images:0,
    });
    await shot('bot-release-list');
  }),
  botClient: fromPane('empty', async actions => {
    const {page, shot} = actions;
    for (const [prompt, match, name] of [
      ['仅输出文本', '<client>', 'bot-literal'], ['设置深色', 'dark', 'bot-dark'],
      ['设置浅色', 'light', 'bot-light'], ['更改管家', 'next agent saved', 'bot-agent-change'],
    ]) {
      await say(actions, prompt);
      if (['dark','light'].includes(match)) {
        await page.waitForFunction(theme => document.querySelector('.workspace-app').dataset.theme === theme, match);
      } else {
        await page.getByText(match, {exact:false}).first().waitFor();
      }
      await page.waitForTimeout(730);
      await shot(name);
    }
  }),
  botStream: fromPane('empty', async actions => {
    const {page, shot} = actions;
    await shot('bot-landing');
    await say(actions, 'fixture-stream');
    await shot('bot-reply',false,260);
    await page.locator('.bot-entry[data-stream]').filter({hasText:'正在整理'}).waitFor();
    await shot('bot-stream');
    await page.locator('.bot-entry[data-stream]').waitFor({state:'detached'});
    await page.locator('.bot-result .bot-markdown').getByText('正在整理结果。完成',{exact:true}).waitFor();
    await shot('bot-stream-finished');
    await say(actions,'fixture-stream-stop');
    await page.locator('.bot-entry[data-stream]').filter({hasText:'正在整理'}).waitFor();
    await shot('bot-stop');
    await page.locator('.bot-chip[aria-expanded=false]').last().click();
    await shot('bot-stop-expanded');
    await page.locator('.bot-job-actions button').last().click();
    await actions.ctx.until(async()=> (await actions.ctx.api('workspace/activity?tab=chat')).items
      .some(m=>m.text==='fixture-stream-stop'&&m.state==='stopped'));
    await page.locator('.bot-entry[data-stream]').waitFor({state:'detached'});
    await shot('bot-stop-result',false,590);
    await streamResult(actions.ctx);
    await shot('bot-stopped');
  }),
  botPlan: fromPane('plans', async a => {
    const {ctx, one, shot, click} = a;
    await schedule(a);
    await one('.bot-editor button[type=submit]:enabled').waitFor();
    await shot('bot-plan-edit');
    await one('.bot-editor input[maxlength="120"]').fill('每日看板');
    // selectOption changes the value without moving focus from the name.
    // Move to the repeat control as a keyboard user does before changing it.
    const repeat = one('.schedule-time-row select');
    await repeat.focus();
    await repeat.selectOption('daily');
    if (!await repeat.evaluate(el=>el.value==='daily' && el===document.activeElement))
      throw Error('Repeat cadence or focus changed');
    await one('.bot-editor button[type=submit]:enabled').waitFor();
    await shot('bot-plan-daily');
    await click('.bot-editor button[type=submit]');
    await planState(ctx, rows => rows[0]?.name === '每日看板' && rows[0].days.length === 7 && !rows[0].enabled);
    await one('.schedule-status').waitFor();
    await shot('bot-plan-saved');
    await click('.schedule-actions .bot-primary');
    const plan = (await ctx.api('bot/schedules')).items[0];
    await ctx.until(async () => (await ctx.api('bot/schedules/' + plan.id + '/runs')).items[0]?.file);
    await one('.schedule-run-row[data-state=idle]:visible').waitFor();
    await shot('bot-plan-run');
    await click('.schedule-run-row[data-state=idle]:visible');
    await one('.bot-file-view').waitFor();
    await shot('bot-run-file');
  }),
  botTimezone: fromPane('plans', async a => {
    const {ctx, one, shot, click} = a;
    await schedule(a);
    const zone = one('.schedule-field-head select');
    await zone.focus();
    await zone.selectOption('America/New_York');
    if (!await zone.evaluate(el=>el.value==='America/New_York' && el===document.activeElement))
      throw Error('Time zone or focus changed');
    await one('.bot-editor button[type=submit]:enabled').waitFor();
    await shot('bot-zone-chosen');
    await click('.bot-editor button[type=submit]');
    await planState(ctx, rows => rows[0]?.zone === 'America/New_York' && !rows[0].enabled);
  }),
  botRemove: fromPane('plans', async ({click, shot, ctx}) => {
    await click('.bot-overview-title [data-pane=schedules]');
    await click('.bot-schedule .bot-record');
    await click('.schedule-bar .schedule-icon-danger');
    await shot('bot-plan-confirm');
    await click('.schedule-bar-actions .schedule-bar-btn:first-child');
    await click('.schedule-bar .schedule-icon-danger');
    await click('.schedule-bar .schedule-bar-danger');
    await planState(ctx, rows => !rows.length);
    await shot('bot-plans-empty');
  }),
  botMemory: fromPane('memory', async ({ctx, click, shot, one, pick}) => {
    await click('[data-pane=settings]');
    await pick('记忆');
    await click('.bot-memory-actions button[aria-label]:not(:last-child)');
    await shot('bot-memory-edit');
    await one('.bot-memory textarea').fill('按优先级分组');
    await click('.bot-memory .bot-secondary:last-child');
    await memoryState(ctx, items => items[0]?.value === '按优先级分组');
    await shot('bot-memory-saved');
    await click('.bot-memory-actions button:last-child');
    await shot('bot-memory-erase');
    await click('.bot-memory .bot-remove');
    await memoryState(ctx, items => !items.length);
    await shot('bot-memory-empty');
  }),
  botVersion: fromPane('files', async ({page, shot, click, one}) => {
    const send = async (prompt, reply) => {
      await say({page, one}, prompt);
      await page.getByText(reply, {exact:true}).first().waitFor();
    };
    await send('更新登录说明。', '已更新重发间隔。');
    await one('.bot-tiles .bot-file').getByText('v2', {exact:true}).first().waitFor();
    await shot('bot-latest-version');
    await click('.bot-tiles .bot-file');
    const versions = page.locator('.bot-file-detail .bot-section .bot-line');
    await versions.nth(1).waitFor();
    await shot('bot-versions');
    await versions.nth(1).click();
    await page.locator('.bot-file-view').getByText('使用邮箱验证码登录。').first().waitFor();
    await shot('bot-old-version');
    await page.locator('.bot-file-detail:visible .bot-primary').click();
    await send('看一下引用的是哪一版？', '这是第一版。');
    await shot('bot-quoted-version');
  }),
  botDelivery: fromPane('files', async ({page, shot, click, one}) => {
    await shot('bot-delivery');
    await click('.bot-tiles .bot-file');
    await one('.bot-file-view').waitFor();
    await shot('bot-delivery-open');
    await page.locator('.bot-file-detail:visible .bot-primary').click();
    await say({page, one}, '看一下引用的是哪一版？');
    await page.getByText('这是第一版。', {exact:true}).first().waitFor();
    await shot('bot-delivery-reply');
  }),
};

