// Electron reference passes. Every group starts a new private Core and profile.
// node scripts/desktop/references.cjs [group ...]
const path = require('node:path');
const fs = require('node:fs');
const { spawnSync } = require('node:child_process');
const { electron, reference } = require('./electron.cjs');
const { session } = require('./session-reference.cjs');
const { withCore } = require('./core.cjs');
const { prepareStory, verifyAttachment } = require('./story-test.cjs');
async function capture({ seed, run, wrap }) {
  async function visit(ctx) {
    if (seed) await seed(ctx);
    await electron(ctx, async (base) => {
      const { page, open, one } = base;
      const tap = (x, y) => page.mouse.click(x, y);
      const pick = (text) => page.getByText(text, { exact: true }).first().click();
      const click = (selector) => one(selector).click();
      const esc = async () => {
        await page.keyboard.press('Escape');
        await page.waitForTimeout(340);
      };
      const checkout = async () => {
        await page
          .locator('.project-name')
          .filter({ hasText: /^Checkout$/ })
          .first()
          .click();
        await click('[data-stage=SHIPPED] .board-task-link');
        await page.waitForTimeout(715);
      };
      const settings = async (index) => {
        await tap(209, 835);
        await page.locator('.settings-navigation button').nth(index).click();
        await page.waitForTimeout(990);
      };
      await open();
      await page.waitForTimeout(520);
      await run({ ...base, ctx, tap, click, pick, esc, checkout, settings });
    });
  }
  await withCore(ctx=>wrap?wrap(ctx,visit):visit(ctx));
}
async function openReadingFile({page,checkout,click,tap}){
  await checkout();
  await click('.session-expand');
  await page.waitForTimeout(430);
  await tap(1362,88);
  await page.waitForTimeout(660);
  await click('.files-row');
  await page.waitForTimeout(670);
  return {
    key:key=>page.keyboard.press(key),
    drag:async(x,y,X,Y,hold=false)=>{
      await page.mouse.move(x,y);
      await page.mouse.down();
      await page.mouse.move(X,Y,{steps:12});
      if(hold)await page.waitForFunction(()=>{
        const el=document.querySelector('.file-diff');
        return el && el.scrollTop>0 && Math.abs(el.scrollHeight-el.scrollTop-el.clientHeight)<1;
      });
      if(hold)await page.mouse.move(963,842);
      await page.mouse.up();
      if(hold && !await page.evaluate(()=>getSelection()?.toString().includes('207')))throw Error('Missing final diff row');
    },
  };
}
function story(prompt, read) {
  return {
    env: { CALA_DESKTOP_BENCH: '1' },
    seed: (ctx) => prepareStory(ctx, prompt),
    run: async (ctx) => {
      await ctx.checkout();
      await read(ctx);
    },
  };
}
const selections = require('./selection-fixture.cjs');
const inputs = require('./input-reference.cjs');
const shells = require('./terminal-reference.cjs');
const directories=require('./project-reference.cjs');
const reports=require('./radar-test.cjs');
async function openRadar({page,settings,tap}){
  await settings(7);
  await page.locator('.settings-project-item').filter({hasText:'Checkout'}).first().click();
  await page.waitForTimeout(890);
  await tap(592,222);
  await page.waitForTimeout(645);
  await tap(542,340);
  await page.waitForTimeout(800);
}
const cases = {
  localProject:{run:directories.local},
  slowClone:{run:directories.clone},
  imeSend:{run:inputs.send},
  imeCompose:{run:inputs.composition},
  keyboardFocus:{run:inputs.keyboardFocus},
  lifecycle:{run:inputs.lifecycle},
  ...require('./settings-reference.cjs'),
  ...require('./workspace-reference.cjs'),
  ...require('./search-reference.cjs'),
  ...require('./creation-reference.cjs'),
  ...require('./topic-reference.cjs'),
  ...require('./messaging-test.cjs'),
  ...Object.fromEntries(Object.entries(selections.cases).map(([k,c])=>[
    k, story(c.prompt, ctx=>selections.electron(ctx,k)),
  ])),
  heading: {
    run: async ({page, ctx, tap, shot}) => {
      const {extendTitle,longTitle} = require('./topic-test.cjs');
      const card = page.locator('.execution-card').first();
      const check = async (open) => {
        await page.waitForTimeout(350);
        if (await card.locator('details').first().evaluate(d => d.open) !== open) throw Error('Topic disclosure');
      };
      await page.mouse.move(321,233);
      await page.mouse.down();
      await page.mouse.move(456,233,{steps:30});
      await page.mouse.up();
      await check(true);
      if (await page.evaluate(() => window.getSelection().toString()) !== '验证局域网设备配对') throw Error('Title selection');
      await shot('heading-mark');
      await tap(420,232);
      await page.mouse.move(5,3);
      await check(false);
      await shot('heading-fold');
      for (const [x,y,open] of [[483,232,true],[494,204,false],[306,234,true],[330,204,false]]) {
        await tap(x,y);
        await check(open);
      }
      await page.mouse.move(5,3);
      await extendTitle(ctx);
      await card.getByTitle(longTitle).waitFor();
      await check(false);
      await shot('heading-long');
      await page.mouse.move(321,233);
      await page.mouse.down();
      await page.mouse.move(381,233,{steps:20});
      await page.mouse.up();
      await check(false);
      if (await page.evaluate(() => window.getSelection().toString()) !== '验证局域') throw Error('Long title selection');
      await shot('heading-partial');
    },
  },
  main: {
    run: async ({ page, one, open, shot }) => {
      await reference({ page, one, open, shot });
    },
  },
  tools: {
    run: async ({ page, one, open, shot }) => {
      await session({ page, one, open, shot });
    },
  },
  installInfo: {
    env: { SETUP: '1', EMPTY: '1' },
    run: require('./install-info-test.cjs').reference,
  },
  setup: {
    env: { SETUP: '1', EMPTY: '1' },
    run: async ({ page, open, shot, click }) => {
      await open('dark');
      await shot('setup-dark');
      await open();
      await shot('setup-light');
      const pi = page.locator('.setup-agent .agent-group-trigger').filter({hasText:'Pi'});
      await pi.click();
      await shot('setup-components');
      await pi.click();
      for (let key of ['tools', 'connectors', 'accounts', 'permissions']) {
        await page.locator('.setup-primary').click();
        await shot('setup-' + key);
        if(key==='accounts'){
          await page.locator('.am-add-button').first().click();
          await page.locator('input[name=name]').first().fill('本地验证');
          await shot('setup-add');
          await page.keyboard.press('Escape');
          await page.locator('input[name=name]').first().waitFor({state:'hidden'});
        }
      }
      await click('.setup-back');
      await shot('setup-back');
      await click('.setup-back');
      await click('.setup-back');
      await page.locator('.setup-steps button').last().click();
      await click('.setup-primary');
      await page.locator('.board-new-topic').first().waitFor();
      await shot('setup-finish');
    },
  },
  welcome: {
    env: { EMPTY: '1' },
    run: async ({ open, shot }) => {
      await open('light');
      await shot('empty-light');
      await open('dark');
      await shot('empty-dark');
    },
  },
  voice: {
    run: async ({ page, shot, tap, pick }) => {
      await tap(209, 835);
      await page.waitForTimeout(430);
      await pick('语音输入');
      await shot('voice');
    },
  },
  agent: {
    run: async ({ page, shot, click, tap, esc, settings }) => {
      await tap(209, 835);
      await page.locator('.settings-navigation button').nth(5).click();
      await page.waitForTimeout(1300);
      await shot('agents');
      const parts=page.locator('.am-installed .agent-group-trigger').first();
      if(await parts.count()){
        await parts.click();
        await shot('agent-components');
        await parts.click();
        await page.waitForTimeout(510);
      }
      await tap(1335, 230);
      await shot('agent-adv');
      await tap(1335, 230);
      await tap(826, 231);
      await shot('agent-model');
      await esc();
      await tap(1141, 229);
      await shot('agent-route');
      await esc();
      await tap(588, 573);
      await shot('agent-available');
      await tap(1292, 571);
      await shot('agent-local');
    },
  },
  agentLaunch: {
    run: async ({ page, shot, tap, resize }) => {
      await tap(209, 835);
      await page.locator('.settings-navigation button').nth(5).click();
      const form = page.locator('.am-installed .am-agent').first();
      const toggle = form.locator('.am-more');
      const args = form.locator('input[name=arguments]');
      const name = form.locator('.am-variable > input').first();
      const value = form.locator('.am-variable-value input').first();
      const eye = form.locator('.am-variable-value button').first();
      await toggle.click();
      await args.fill('--check-code');
      await form.locator('.am-add-variable').click();
      await name.fill('CALA_UI_CHECK');
      await value.fill('preserved');
      await shot('agent-variable-hidden');
      await eye.click();
      await shot('agent-variable-shown');
      await resize(1030,810);
      await page.waitForTimeout(640);
      const keys=await name.boundingBox(),values=await value.boundingBox();
      console.log('launch compact',keys,values);
      if(values.y < keys.y+keys.height || values.height!==44) throw Error('expected stacked fields');
      await shot('agent-variable-narrow');
      await resize(1440,868);
      await page.waitForTimeout(600);
      await eye.click();
      await value.press('Enter');
      await args.waitFor({ state: 'hidden' });
      await toggle.click();
      if (!(await name.evaluate(el=>el.readOnly)) || await eye.count()) throw Error('saved variable state');
      await shot('agent-saved');
      await args.fill('--second');
      await form.locator('button[type=submit]').last().click();
      await args.waitFor({ state: 'hidden' });
      await toggle.click();
      await form.locator('.am-variable > button').first().click();
      await shot('agent-removed');
      if (!(await form.locator('.am-add-variable').evaluate(el=>el===document.activeElement)))
        throw Error('focus was lost when removing a variable');
    },
  },
  provider: {
    run: async ({ page, shot, click, tap, settings }) => {
      await tap(209, 835);
      await page.locator('.settings-navigation button').nth(5).click();
      await page.waitForTimeout(1300);
      await page.locator('.providers-section').last().scrollIntoViewIfNeeded();
      await shot('api-area');
      await page.locator('.providers-section .am-detect').last().click();
      await shot('api-form');
      await page.locator('.provider-dialog button').nth(1).click();
      await shot('api-list');
      await page.getByText('自定义', { exact: true }).last().click({ timeout: 3000 });
      await shot('api-custom');
    },
  },
  acc: {
    run: async ({ ctx, page, shot, tap, esc, resize }) => {
      for (const name of ['工作空间', '备用']) await ctx.api('subscriptions/chatgpt/accounts', { name });
      await tap(209, 835);
      await page.locator('.settings-navigation button').nth(5).click();
      await page.waitForTimeout(1300);
      const sub = page.locator('.am-subscription').first();
      await sub.locator('.am-source-title').click();
      await page.waitForTimeout(400);
      await shot('account-list');
      await resize(1030,810);
      await shot('account-list-narrow');
      await resize(1440,868);
      await page.waitForTimeout(490);
      await sub.locator('.am-add-button').click();
      await shot('account-add');
      await esc();
      await sub.locator('.am-account-auth .am-icon:not(.am-remove)').first().click();
      await shot('account-alias');
      await esc();
      await sub.locator('.am-remove').first().click();
      await shot('account-remove');
      await esc();
      const row=name=>sub.locator('.am-account').filter({has:page.locator('.am-account-name strong',{hasText:name})});
      const accounts=async()=>(await ctx.api('subscriptions/chatgpt/accounts')).accounts;
      const original=await accounts();
      await row('工作空间').locator('.am-order button').first().click();
      await ctx.until(async()=> (await accounts())[0].id===original[1].id);
      await shot('account-up');
      await page.mouse.move(540,736);
      await page.mouse.down();
      await page.mouse.move(540,802,{steps:14});
      await page.mouse.up();
      await ctx.until(async()=> (await accounts())[1].id===original[1].id);
      await page.waitForTimeout(920);
      await tap(1294,797);
      const input=page.locator('input[name=name]').first();
      await input.fill('新别名');
      await input.press('Enter');
      await row('新别名').waitFor();
      await page.waitForTimeout(870);
      await tap(1328,797);
      await row('新别名').locator('.settings-destructive').waitFor();
      await page.keyboard.press('Tab');
      await page.keyboard.press('Enter');
      await ctx.until(async()=> (await accounts()).length===2);
      await shot('account-removed');
      console.log('Account removal focus',await sub.locator('.am-add-button:focus').count()?'add':'elsewhere');
      await page.keyboard.press('Enter');
      await shot('account-reenter');
      const opened=await input.isVisible();
      console.log('Account reentry',opened?'opened':'unchanged');
      if(!opened)await sub.locator('.am-add-button').click();
      await input.waitFor();
      await esc();
      await resize(1030,810);
      await shot('account-narrow');
    },
  },
  quota: {
    run: async ({ page, shot, click }) => {
      await page.waitForTimeout(2850);
      await click('.quota-summary');
      await page.waitForTimeout(1600);
      await shot('quota');
      await click('.sidebar-quota header button');
      await page.locator('.sidebar-quota header button:enabled').waitFor();
      await shot('quota-refresh');
      await click('.quota-manage');
      await page.waitForTimeout(2140);
      await shot('quota-subscriptions');
    },
  },
  stopProcess: {run:shells.stopProcess},
  resource: {
    run: async ({ page, shot, click, tap, pick, esc }) => {
      await tap(84, 798);
      await shot('quota');
      await esc();
      await tap(130, 838);
      await shot('resources');
      await tap(365, 430);
      await shot('resource-memory');
      await tap(325, 782);
      await shot('resource-menu');
      await pick('按类型分组');
      await shot('resource-types');
      // The two clients have different memory use and therefore a different sort order.
      await page.locator('.resource-expand[aria-label="Cala"]').click();
      await page.waitForTimeout(1100);
      await shot('resource-process');
      if (await page.locator('.resource-process[tabindex]').count()) {
        await page.locator('.resource-process[tabindex]').first().click({ button: 'right' });
        await shot('resource-stop');
      }
    },
  },
  meter: {
    run: async ({ page, shot, click, esc }) => {
      await click('.wm-config-btn');
      await shot('meters');
      const flip = (i) => page.locator('.wm-option').nth(i).click();
      await flip(2);
      await flip(3);
      await shot('meters-all');
      await esc();
      await shot('meters-bar');
      await click('.wm-config-btn');
      await flip(0);
      await flip(1);
      await shot('meters-work');
      await esc();
      await click('.notification-trigger');
      await shot('alerts');
    },
  },
  alerts: {
    run: async ({ shot, click, tap }) => {
      const bell = () => click('.notification-trigger');
      await bell();
      await shot('notices');
      await click('.wm-pending-item');
      await shot('notice-pending');
      await click('.session-back');
      await bell();
      await click('.merge-row');
      await shot('notice-git');
      await click('.session-back');
      await tap(65, 357);
      await bell();
      await shot('notice-again');
    },
  },
  team: {
    run: async ({ page, open, shot, click }) => {
      await click('.notification-trigger');
      await page.locator('.merge-row').filter({ hasText: '恢复流程' }).first().click();
      await shot('team-session');
      await click('.session-delegations summary');
      await shot('team-open');
      await page.locator('.session-delegations button').nth(1).click();
      await shot('team-worker');
      await click('.session-delegations summary');
      await shot('team-list');
      await click('.session-expand');
      await shot('team-wide');
      await page.locator('.session-delegations button').first().click();
      await shot('team-commander');
    },
  },
  prediction: {
    run: async ({ page, shot, checkout, tap, esc }) => {
      await checkout();
      const tail = page.locator('.compose-tail');
      const field = page.locator('.session-compose textarea').first();
      const prompt = '帮我检查这次提交的改动';
      const check = async (value) => {
        if ((await field.inputValue()) !== value) throw Error('Prediction changed the draft');
      };
      await tail.waitFor();
      await shot('prediction-blank');
      await esc();
      await tail.waitFor({ state: 'hidden' });
      await field.fill('帮我');
      await tail.waitFor();
      await shot('prediction-prefix');
      await field.press('ArrowLeft');
      await field.press('ArrowRight');
      await check('帮我');
      await field.press('ArrowRight');
      await check(prompt);
      await field.fill('帮');
      await tail.waitFor();
      await field.press('Tab');
      await check(prompt);
      await field.fill('');
      await tail.waitFor();
      await tap(1116, 774);
      await check(prompt);
      await shot('prediction-filled');
    },
  },
  chatConfig: {
    run: async ({ page, shot, click, tap, esc }) => {
      await tap(65, 354);
      await page.waitForTimeout(470);
      await tap(1150, 302);
      await page.waitForTimeout(1190);
      await tap(1078, 822);
      await shot('session-config');
      await esc();
      await tap(1400, 85);
      await shot('config-wide');
      await click('.session-model-control button');
      await shot('config-popup');
    },
  },
  moreConfig: {
    run: async ({ page, shot, tap, esc }) => {
      await tap(65, 354);
      await page.waitForTimeout(470);
      await tap(1150, 302);
      await page.waitForTimeout(1190);
      await tap(1078, 822);
      await shot('session-config');
      const model = page.locator('.agent-model-option').filter({hasText:'fixture-lead'}).first();
      await model.hover();
      await page.locator('.agent-effort-menu').first().waitFor();
      await shot('config-effort', true);
      const ask = page.locator('.agent-access button').filter({hasText:'请求审批'}).first();
      // Leave the hover menu before the permission buttons become interactive.
      const bounds = await ask.boundingBox();
      await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
      await page.locator('.agent-effort-menu').first().waitFor({state:'hidden'});
      await ask.click();
      await shot('config-ask');
      await page.locator('.agent-fallback .topic-switch').click();
      await shot('config-auto');
      await page.locator('.agent-picker-trigger').filter({hasText:'ChatGPT'}).first().click();
      await shot('config-accounts');
      await esc();
      await model.hover();
      await page.locator('.agent-effort-menu').getByText('高',{exact:true}).first().click();
      await shot('config-applied');
      await esc();
      await shot('config-small');
    },
  },
  req: {
    run: async ({ page, shot, click, tap, ctx }) => {
      const snapshot = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
      const question = snapshot.requests.find(r => r.interaction.kind === 'question');
      await page
        .locator('.project-name')
        .filter({ hasText: /^Cala$/ })
        .first()
        .click();
      await page.waitForTimeout(520);
      await click('[data-stage=HITL] .execution-attention');
      await page.waitForTimeout(430);
      await shot('approval');
      await page.getByText('拒绝', { exact: true }).first().click();
      await page.waitForTimeout(1290);
      await shot('approval-result');
      await tap(995, 86);
      await page.waitForTimeout(410);
      await page
        .locator('.project-name')
        .filter({ hasText: /^Checkout$/ })
        .first()
        .click();
      await page.waitForTimeout(460);
      await click('[data-stage=HITL] .execution-attention');
      const field = page.locator('.session-request input[type=text]');
      await field.waitFor();
      await shot('request');
      await field.fill('请暂停');
      await shot('request-text');
      await field.press('Enter');
      await ctx.until(async () => {
        const { events } = await ctx.api('events?task_id=' + question.task_id + '&tail=true&requests=true');
        const reply = events.find(e => e.kind === 'request.answered' && e.payload.id === question.id);
        return reply?.payload.reply?.answers?.[0]?.text === '请暂停' &&
          (await ctx.api('tasks/' + question.task_id)).status === 'completed';
      });
      await field.waitFor({ state: 'hidden' });
      await page.waitForTimeout(680);
      await shot('request-result');
    },
  },
  request: {
    run: async ({ page, shot, click }) => {
      await page
        .locator('.project-name')
        .filter({ hasText: /^Cala$/ })
        .first()
        .click();
      await click('[data-stage=HITL] .execution-attention');
      await shot('approval');
      await click('.request-source summary');
      await shot('approval-details');
    },
  },
  review: {
    run: async ({ page, shot, click, tap }) => {
      await page
        .locator('.project-name')
        .filter({ hasText: /^Checkout$/ })
        .first()
        .click();
      await click('[data-stage=SHIPPED] .board-task-link');
      await page.waitForTimeout(430);
      await tap(1363, 87);
      await page.waitForTimeout(940);
      await shot('review');
      if (await page.locator('.session-reply-review button').count()) {
        await click('.session-reply-review button');
        await page.waitForTimeout(750);
        await shot('review-done');
      }
    },
  },
  card: {
    run: async ({ page, shot, click, tap, pick, esc }) => {
      const menu = async () => {
        await tap(612, 204);
        await page.waitForTimeout(240);
      };
      await menu();
      await shot('card-menu');
      await pick('关联来源');
      await shot('card-sources');
      await esc();
      await menu();
      await pick('重命名');
      await shot('card-rename');
      await esc();
      await page.mouse.click(403, 228, { button: 'right' });
      await shot('card-context');
      await esc();
      await tap(1382, 203);
      await shot('card-done-menu');
      await pick('归档');
      await shot('card-undo');
      await tap(1384,275);
      await pick('归档');
      const archived=page.locator('.archive-receipt');
      await archived.nth(1).waitFor();
      await archived.filter({hasText:'恢复工具标签页'}).locator('.archive-undo').click();
      await archived.nth(1).waitFor({state:'detached'});
      await shot('card-undo-last');
      await archived.filter({hasText:'核对退款金额'}).locator('.archive-undo').click();
      await archived.first().waitFor({state:'detached'});
    },
  },
  source: {
    run: async ({ page, one, shot, click, tap, pick, esc }) => {
      await tap(612, 204);
      await pick('关联来源');
      await tap(812, 396);
      await shot('source-form');
      const add = async (url) => {
        await one('#topic-source-url').fill(url);
        await page.keyboard.press('Enter');
        await page.waitForTimeout(800);
      };
      await add('https://github.com/example/cala/issues/257');
      await shot('source-one');
      await one('.topic-sources-heading button[aria-expanded]').click();
      await add('https://example.invalid/documents/report');
      await shot('source-two');
      await esc();
      await shot('source-board');
      await tap(424, 317);
      await shot('source-session');
      await click('.topic-source-more');
      await shot('source-popover');
      await page.locator('.topic-source-entry').filter({hasText:'example.invalid'}).locator('.topic-source-remove').click();
      await page.locator('.topic-source-entry').nth(1).waitFor({state:'detached'});
      await esc();
      await shot('source-removed');
    },
  },
  git: {
    run: async ({ page, shot, click, tap, esc }) => {
      await tap(1377, 525);
      await shot('git-task');
      await esc();
      await page.mouse.click(1180, 532, { button: 'right' });
      await shot('git-context');
      await esc();
      await tap(1369, 297);
      await shot('git-team');
      await esc();
      await tap(1101, 481);
      await shot('git-whole');
      await click('.git-actions button');
      await shot('git-change');
      await tap(525, 239);
      await page.waitForTimeout(480);
      await tap(423, 282);
      await shot('git-patch');
      await esc();
      await tap(1096, 264);
      await shot('git-clean');
      await esc();
      await page.mouse.click(430, 277, { button: 'right' });
      await shot('git-blocked');
    },
  },
  patch: {
    run: async ({ page, shot, click, tap, esc }) => {
      await tap(1102, 481);
      await page.waitForTimeout(200);
      await click('.git-actions button');
      await page.waitForTimeout(630);
      await tap(525, 239);
      await shot('git-file');
      await esc();
      await tap(612, 204);
      await page.waitForTimeout(300);
      await tap(484, 247);
      await shot('git-empty');
    },
  },
  go: {
    run: async ({ page, shot, click, tap, esc }) => {
      const k = (key) => page.keyboard.press(key),
        say = async (q) => {
          await k('Meta+a');
          await page.keyboard.insertText(q);
        };
      await k('Meta+k');
      await shot('go');
      await page.locator('.goto-project-control button').first().click();
      await shot('go-scope');
      await esc();
      await click('.goto-command input');
      await say('回调');
      await shot('go-text');
      await k('ArrowDown');
      await shot('go-next');
      await say('核对退款金额');
      await shot('go-exact');
      await say('>');
      await shot('go-actions');
      await say('>无效');
      await shot('go-empty');
      await esc();
      await tap(62, 354);
      await k('Meta+k');
      await shot('go-project');
      await say('退款');
      await shot('go-scoped');
      await k('ArrowDown');
      await k('Enter');
      await page.waitForTimeout(700);
      await k('Meta+k');
      await shot('go-recent');
    },
  },
  archive: {
    run: async ({ ctx, page, shot, click, tap, pick }) => {
      const menu = async () => {
        await click('.board-overflow-trigger');
        await page.waitForTimeout(230);
      };
      await menu();
      await shot('board-menu');
      await pick('已归档');
      await shot('archive-empty');
      const b = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
      for (let [i, name] of ['重新检查终端环境变量', '整理仓库接入清单', '确认批量退款记录'].entries()) {
        let project_id = b.projects[1 + (i % 2)].id;
        let p = await ctx.api('topics', { project_id, title: name, prompt: name });
        await ctx.api('topics/' + p.id + '/archive', {});
      }
      await click('.topic-archive-page .board-context button');
      await menu();
      await pick('已归档');
      await shot('archive');
      await click('.archive-search input');
      await page.keyboard.insertText('退款');
      await shot('archive-hit');
      await click('.archive-restore');
      await shot('archive-restored');
      await tap(55, 352);
      await shot('archive-project');
    },
  },
  peek: {
    run: async ({ page, shot, tap }) => {
      const snap = async (n) => {
        await page.waitForTimeout(890);
        await shot(n, true);
      };
      await page.mouse.move(60, 358);
      await snap('peek');
      await page.mouse.move(194, 303);
      await snap('peek-more');
      await tap(230, 32);
      await page.mouse.move(899, 492);
      await snap('rail');
      await page.mouse.move(33, 258);
      await snap('rail-peek');
      await tap(34, 113);
      await snap('rail-spaces');
    },
  },
  navGroup: {
    run: async ({ page, shot, click, tap, pick }) => {
      const snap = async (n) => {
        await page.waitForTimeout(440);
        await shot(n);
      };
      await tap(60, 208);
      await snap('new-group');
      await page.locator('.project-editor input').first().fill('工具组');
      await pick('创建分组');
      await snap('group-empty');
      await page
        .locator('[data-project-nav]')
        .last()
        .click({ button: 'right', position: { x: 71, y: 15 } });
      await snap('move-project');
      await page.getByText('移动到分组', { exact: true }).focus();
      await page.keyboard.press('ArrowRight');
      await page.waitForTimeout(500);
      await snap('move-group');
      await page.keyboard.press('Enter');
      await page.mouse.move(5, 3);
      await snap('group-moved');
      await page.locator('.project-group-toggle').click();
      await snap('group-collapsed');
      await page.locator('.project-move-notice button').click();
      await snap('group-undo');
      await page.mouse.move(72,411);
      await page.mouse.down();
      await page.mouse.move(91,221,{steps:16});
      await page.waitForTimeout(170);
      await page.mouse.up();
      await snap('group-dragged');
    },
  },
  bubble: {
    run: async ({ page, open, shot, checkout, esc, ctx }) => {
      const font = async (size, theme = 'light') => {
        await page.evaluate(n => localStorage.setItem('cala.workspace.chatFontSize', String(n)), size);
        await open(theme);
        await checkout();
        await page.waitForFunction(n => {
          const entry = document.querySelector('.chat-user');
          return entry && getComputedStyle(entry).getPropertyValue('--chat-size').trim() === n + 'px';
        }, size);
      };
      for (const size of [13, 14, 16, 17, 18, 20, 15]) {
        await font(size);
        await shot('bubble-' + size);
      }
      await font(15, 'dark');
      await shot('bubble-dark');
      await font(15);
      await page.keyboard.press('Meta+f');
      await page.keyboard.insertText('退款');
      await shot('bubble-hit');
      await esc();
      await shot('bubble-cancel');
      await page.mouse.move(1310, 194);
      await page.mouse.down();
      await page.mouse.move(1398, 194, {steps:10});
      await page.mouse.up();
      await page.waitForFunction(() => String(getSelection()).trim() === '核对退款金额');
      await shot('bubble-select');
      await prepareStory(ctx, '核对退款金额，核对退款金额，核对退款金额，核对退款金额，核对退款金额。');
      await prepareStory(ctx, '核对退款金额\n核对退款金额');
      await font(15);
      await page.locator('.chat-user').nth(2).waitFor();
      await shot('bubble-wrap');
    },
  },
  draft: {
    run: async ({ page, shot, tap, resize }) => {
      await tap(1364,87);
      await page.waitForTimeout(390);
      await tap(850,300);
      await page.waitForTimeout(280);
      await tap(810,436);
      await page.waitForTimeout(480);
      await page.locator('.topic-intent').focus();
      await page.keyboard.insertText(require('./creation-test.cjs').longDraft);
      await shot('topic-draft-end');
      await page.keyboard.press('Meta+ArrowUp');
      await shot('topic-draft-start');
      await resize(392,550);
      await page.keyboard.press('Meta+ArrowDown');
      await shot('topic-draft-narrow');
    },
  },
  form: {
    run: async ({ page, shot, click, tap }) => {
      await tap(1364, 87);
      await page.waitForTimeout(390);
      await tap(850, 300);
      await shot('topic-project');
      await tap(810, 436);
      await shot('topic-selected');
      const btn = (text) => page.locator('[role=dialog] button').filter({ hasText: text }).first();
      if (await btn('协作').count()) await btn('协作').click();
      else await tap(713, 520);
      await shot('topic-team');
      const sw = page.locator('[role=dialog] [role=switch]').last();
      if (await sw.count()) await sw.click();
      else await tap(944, 515);
      await shot('topic-race-team');
    },
  },
  more: {
    run: async ({ page, shot, tap, esc }) => {
      await tap(1364, 87);
      await page.waitForTimeout(390);
      await tap(850, 300);
      await shot('topic-project');
      await tap(810, 436);
      await shot('topic-selected');
      await tap(509, 641);
      await shot('topic-branch');
      await esc();
      await tap(650, 573);
      await shot('topic-agent');
      await esc();
      await tap(939, 513);
      await shot('topic-race');
      await tap(500, 619);
      await shot('topic-race3');
    },
  },
  add: {
    run: async ({ shot, tap }) => {
      await tap(1357, 205);
      await shot('topic-task');
      await tap(686, 330);
      await shot('topic-forks');
      await tap(710, 398);
      await shot('topic-forked');
      await tap(938, 516);
      await shot('topic-fork-race');
    },
  },
  stat: {
    run: async ({ page, shot, click, tap, settings }) => {
      await page.waitForTimeout(1580);
      await page.mouse.move(48, 837);
      await page.waitForTimeout(820);
      await shot('stat-brief', true);
      await tap(50, 835);
      await page.waitForTimeout(750);
      await shot('statistics');
      await tap(387, 172);
      await page.waitForTimeout(310);
      await shot('stat-projects');
      await page.keyboard.type('check');
      await page.waitForTimeout(340);
      await shot('stat-filter');
      await page.keyboard.press('Enter');
      await page.waitForTimeout(740);
      await shot('stat-selected');
      await tap(486, 171);
      await page.waitForTimeout(520);
      await shot('stat-range');
      await click('.token-presets button:nth-child(2)');
      await shot('stat-seven');
      await click('.token-range .settings-primary');
      await page.waitForTimeout(650);
      await shot('stat-week');
      await tap(1338, 350);
      await page.waitForTimeout(510);
      await shot('stat-model');
      await page.mouse.move(1186, 704);
      await page.mouse.wheel(0, 560);
      await page.waitForTimeout(600);
      await shot('stat-detail');
    },
  },
  botTools: {
    run: async ({ page, shot, click, tap, settings }) => {
      await click('.bot-trigger');
      await page.waitForTimeout(1150);
      await shot('bot');
      // Check both sides of the real one-digit to two-digit clock reflow.
      // Dock before visiting the other panels, as the clock starts in Core.
      await tap(1361, 93);
      await page.waitForTimeout(580);
      await shot('bot-side');
      await click('[data-pane=pulse]');
      await shot('bot-side-pulse');
      await page.waitForTimeout(10000);
      await shot('bot-side-wrap');
      await page.keyboard.press('Escape');
      await page.waitForTimeout(320);
      await tap(1361, 93);
      await page.waitForTimeout(520);
      await click('[data-pane=search]');
      await shot('bot-search');
      await click('[data-pane=settings]');
      await page.waitForTimeout(410);
      await shot('bot-settings');
      await click('[data-pane=pulse]');
      await shot('bot-pulse');
      await click('[data-pane=pulse]');
      await shot('bot-chat');
    },
  },
  termKeys: {run:shells.terminal},
  termImages: {run:shells.images},
  termRefs: {run:shells.links},
  termMissing: {run:shells.failed},
  termNarrow: {run:shells.narrow},
  globalTools: {run:shells.globalTools},
  term: {
    run: async ({ page, shot, click }) => {
      await page
        .locator('.project-name')
        .filter({ hasText: /^Checkout$/ })
        .first()
        .click();
      await click('[data-stage=SHIPPED] .board-task-link');
      await click('.session-expand');
      await page.keyboard.press('Meta+t');
      await page.waitForTimeout(1300);
      await shot('term-fresh');
      await page.keyboard.type('gi', { delay: 80 });
      await shot('term-completion');
      await page.keyboard.press('Tab');
      await shot('term-options');
      await page.keyboard.press('ArrowDown');
      await shot('term-next');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Control+u');
      await page.keyboard.type('cat to', { delay: 40 });
      await shot('term-file-menu');
      await page.keyboard.press('Tab');
      await shot('term-filename');
      await page.keyboard.press('Control+u');
      await page.waitForTimeout(220);
      await page.keyboard.type('git ch',{delay:40});
      await page.locator('.terminal-completion').filter({hasText:'checkout'}).waitFor();
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowUp');
      await page.keyboard.press('Tab');
      await page.locator('.terminal-completion').filter({hasText:'main'}).waitFor();
      await shot('term-branches');
    },
  },
  termReflow: {
    run: async ({ page, checkout, click, shot }) => {
      await checkout();
      await click('.session-expand');
      const wait = ms => page.waitForTimeout(ms);
      await page.keyboard.press('Meta+t');
      await page.locator('.terminal-pane .xterm-screen').click();
      await wait(840);
      await page.keyboard.type(require('./tools-test.cjs').receiptCommand);
      await page.keyboard.press('Enter');
      await page.mouse.move(5,3);
      await wait(1350);
      await shot('term-long');
      await page.keyboard.press('Meta+d');
      await page.locator('.terminal-pane .xterm-screen').nth(1).waitFor();
      await wait(1070);
      await shot('term-wrapped');
      await page.mouse.move(734,211);
      await page.mouse.down();
      await page.mouse.move(930,230,{steps:10});
      await page.mouse.up();
      await wait(440);
      await shot('term-selected');
      await page.locator('.terminal-pane .xterm-screen').nth(1).click();
      await page.locator('.terminal-pane').nth(1).locator('[data-close-pane=true]').click();
      await page.waitForFunction(()=>document.querySelectorAll('.terminal-pane').length===1);
      await page.mouse.move(5,3);
      await wait(1100);
      await shot('term-restored-width');
    },
  },
  termScroll: {
    run: async ({page, ctx, checkout, click, shot}) => {
      await checkout();
      await click('.session-expand');
      const key = name => page.keyboard.press('Meta+' + name);
      const wait = ms => page.waitForTimeout(ms);
      const line = async text => {
        await page.keyboard.type(text);
        await page.keyboard.press('Enter');
        await wait(460);
      };
      for (const [name,cols,rows] of [['single',56,36],['half',25,36],['third',24,process.env.CALA_TEST_SCROLLBARS==='Always'?35:36]]) {
        await key(name==='single'?'t':'d');
        const pane = page.locator(name==='single'?'.terminal-pane .xterm-screen':'.terminal-pane[data-selected=true] .xterm-screen');
        await pane.waitFor();
        await pane.click();
        await wait(950);
        await line('stty size > ~/grid-'+name);
        const file = path.join(ctx.env.HOME,'grid-'+name);
        await ctx.until(()=>fs.existsSync(file)&&fs.readFileSync(file,'utf8').trim());
        const [height,width] = fs.readFileSync(file,'utf8').trim().split(/\s+/).map(Number);
        if (width!==cols || ((name!=='third' || process.env.CALA_TEST_SCROLLBARS) && height!==rows))
          throw Error('Unexpected PTY '+name+' size '+width+'x'+height);
        console.log('PASS PTY',name,height,width);
      }
      for (const remaining of [2,1]) {
        await click('.terminal-pane[data-selected=true] [data-close-pane=true]');
        await page.waitForFunction(n => document.querySelectorAll('.terminal-pane').length===n,remaining);
      }
      await page.locator('.terminal-host .xterm-screen').click();
      await wait(560);
      await line("printf '\\e[3J\\e[2J\\e[H'; for i in {001..240}; do echo $i; done");
      await shot('term-tail');
      for (const [from,to,name] of [[804,221,'term-top'],[225,821,'term-return']]) {
        await page.mouse.move(1160,from);
        await wait(320);
        await page.mouse.down();
        await page.mouse.move(1160,to,{steps:12});
        await page.mouse.up();
        await wait(530);
        await shot(name);
      }
      const screen=page.locator('.terminal-host .xterm-screen');
      await screen.evaluate(el=>{
        el.deltas=[];
        el.addEventListener('wheel',e=>el.deltas.push([e.deltaY,e.wheelDeltaY]),{capture:true,passive:true});
      });
      for(const [n,name] of [[1,'one'],[17,'many'],[-18,'back']]){
        await page.mouse.move(835,332);
        for(let i=0;i<Math.abs(n);i++)await page.mouse.wheel(0,-50*Math.sign(n));
        await shot('term-wheel-'+name,false,970);
        const deltas=await screen.evaluate(el=>el.deltas.splice(0));
        console.log('Terminal input',name,JSON.stringify(deltas));
        if(!deltas.length)throw Error('No terminal wheel event');
      }
    },
  },
  termSplit: {
    run: async ({ page, checkout, click, shot }) => {
      await checkout();
      await click('.session-expand');
      const key = name => page.keyboard.press('Meta+' + name);
      const current = page.locator('.terminal-pane[data-selected=true]');
      async function pane(count, index, name) {
        await page.waitForFunction(({count, index}) => {
          const panes = document.querySelectorAll('.terminal-pane');
          return panes.length === count && panes[index].dataset.selected === 'true'
            && panes[index].querySelector('.xterm-screen');
        }, {count, index});
        await page.waitForTimeout(360);
        await shot(name);
        const bounds = await current.locator('.terminal-host').boundingBox();
        console.log(name, 'left', bounds.x, 'width', bounds.width, 'height', bounds.height);
      }
      await key('t');
      await page.locator('.terminal-host .xterm-screen').click();
      await page.waitForTimeout(700);
      await key('d');
      const divider = page.locator('.terminal-divider').first();
      await divider.waitFor();
      await page.waitForTimeout(950);
      const {x, width} = await divider.boundingBox();
      await page.mouse.move(x + width / 2, 375);
      await page.mouse.down();
      await page.mouse.move(x + width / 2 + 90, 375, { steps: 8 });
      await page.mouse.up();
      await pane(2, 1, 'term-ratio-drag');
      await divider.dblclick();
      await pane(2, 1, 'term-half');
      await divider.press('ArrowLeft');
      await pane(2, 1, 'term-keyboard');
      await current.locator('.terminal-host').click();
      await key('d');
      await pane(3, 2, 'term-deep');
      await key('Alt+ArrowRight');
      await pane(3, 0, 'term-deep-first');
      await key('Alt+ArrowRight');
      await pane(3, 1, 'term-deep-mid');
      await current.locator('[data-close-pane=true]').click();
      await pane(2, 1, 'term-neighbor');
    },
  },
  dividers: {
    run: async ({ checkout, click, page, shot }) => {
      await checkout();
      await click('.session-expand');
      await click('.session-tools-toggle');
      await click('.files-row');
      await page.waitForTimeout(700);
      await shot('layout-default');
      const resize = async (selector, keys, scene, reset = true) => {
        const handle = page.locator(selector).first();
        await handle.focus();
        for (const key of keys) await page.keyboard.press(key);
        await shot(scene);
        if (reset) {
          await handle.dblclick();
          await page.waitForTimeout(360);
        }
      };
      await resize('.session-divider', ['ArrowRight', 'End'], 'layout-chat-end');
      await resize('.explorer-divider', ['ArrowLeft', 'Home'], 'layout-tree-home');
      await resize('.changes-divider', ['ArrowUp', 'End'], 'layout-changes-end', false);
      await resize('.changes-divider', ['Home'], 'layout-changes-home');
      await shot('layout-reset');
    },
  },
  syntax: {
    seed: require('./syntax-fixture.cjs').seed,
    run: async ({ctx, page, checkout, tap, click, shot}) => {
      const {original, updated} = require('./syntax-fixture.cjs');
      const saved = expected => ctx.until(() => fs.readFileSync(ctx.sourceFile, 'utf8') === expected);
      await checkout();
      await tap(1403, 87);
      await page.waitForTimeout(600);
      await tap(1362, 88);
      await click('.files-row');
      await page.locator('.cm-line .tok-keyword').first().waitFor();
      await shot('syntax-read');
      await click('.file-modes [aria-label="编辑"]');
      await page.locator('.cm-content[contenteditable=true]').waitFor();
      await shot('syntax-edit');
      await page.keyboard.press('Meta+a');
      await page.keyboard.insertText(updated);
      await saved(updated);
      await shot('syntax-change');
      await page.keyboard.press('Meta+z');
      await saved(original);
      await click('.file-modes [aria-label="源码"]');
      await shot('syntax-return');
    },
  },
  fileConflict:{
    run:async d=>{
      const {ctx,page,shot,click,esc,tap}=d;
      const board=await ctx.api("workspace/spaces/personal/snapshot?cards=true");
      const task=board.tasks.find(s=>s.title==='核对退款金额');
      const route='tasks/'+task.id+'/file';
      const read=async()=>{
        const response=await fetch(ctx.env.CALA_URL+'/v1/'+route+'?path=totals.txt',{headers:{Authorization:'Bearer '+ctx.env.CALA_TOKEN}});
        if(!response.ok)throw Error('Cannot read totals.txt');
        return response.text();
      };
      const next=await read()+'修改';
      await openReadingFile(d);
      const write=async text=>{
        await click('.file-modes [aria-label="编辑"]');
        await page.locator('.cm-content[contenteditable="true"]').first().focus();
        await page.keyboard.press('Meta+ArrowRight');
        await page.keyboard.insertText(text);
      };
      await write('修改');
      await ctx.until(async()=>await read()===next);
      await click('[aria-label="未提交的更改"]');
      await page.waitForTimeout(400);
      await tap(1240,645);
      await page.waitForTimeout(540);
      await page.keyboard.press('Meta+w');
      await page.waitForTimeout(380);
      await click('.file-modes [aria-label="编辑"]');
      await page.waitForTimeout(270);
      await ctx.api(route,{path:'totals.txt',text:'外部修改',expected:next},'PUT');
      await page.locator('.cm-content[contenteditable="true"]').first().focus();
      await page.keyboard.press('Meta+ArrowRight');
      await page.keyboard.insertText('草稿');
      await page.waitForTimeout(1160);
      await shot('conflict');
      await page.keyboard.press('Meta+w');
      await page.locator('.file-discard').waitFor();
      await shot('discard');
      await esc();
      await esc();
      await page.locator('[data-stage=SHIPPED] .board-task-link').first().click();
      await page.waitForTimeout(720);
      if(!await page.locator('.session-tools-toggle').first().isVisible()){
        await click('.session-expand');
        await page.waitForTimeout(440);
      }
      if(!await page.locator('.session-tools').first().isVisible())await click('.session-tools-toggle');
      await page.waitForTimeout(780);
      await shot('restored-conflict');
      if(await read()!=='外部修改')throw Error('Conflict overwrote the checkout');
    },
  },
  webPreview:{
    run:d=>require('./tools-test.cjs').servePreview(async(server,requests)=>{
      const {ctx,page,shot,checkout,click}=d;
      await checkout();
      await click('.session-expand');
      await page.waitForTimeout(410);
      await click('.session-tools-toggle');
      await page.waitForTimeout(620);
      const add=async index=>{
        await click('.session-tool-strip .tool-add');
        await page.locator('.tool-add-menu button').nth(index).click();
      };
      await add(1);
      const address=page.locator('.tool-address input').first();
      await page.locator('.tool-address button:not([type]):enabled').first().waitFor();
      await address.fill('file:///tmp');
      await address.press('Enter');
      await page.locator('.tool-error').first().waitFor();
      await shot('browser-invalid');
      await address.fill('http://127.0.0.1:'+server.address().port+'/order/5?view=all#top');
      await address.press('Enter');
      const title=async name=>await page.waitForFunction(name=>[...document.querySelectorAll('.tool-tab')].some(t=>t.innerText.includes(name)),name);
      await title('Checkout');
      await shot('preview');
      const error=await page.locator('.tool-error').first().textContent({timeout:400}).catch(()=>null);
      console.log('Preview client',error?.includes('(-3)')?'(-3)':error?'error':'clear');
      const bar=page.locator('.tool-address button');
      await bar.nth(0).click();
      await title('Root');
      await shot('preview-back');
      await bar.nth(1).click();
      await title('Checkout');
      await shot('preview-forward');
      const count=requests.length;
      await bar.nth(2).click();
      await ctx.until(()=>requests.length>count);
      await title('Checkout');
      await shot('preview-reload');
      await add(2);
      const side=page.locator('.side-chat textarea').first();
      await side.fill('请解释这次修改');
      await side.press('Enter');
      await page.locator('.side-chat .chat-assistant').last().waitFor();
      await shot('side-result');
      await side.fill('请检查 `totals.txt` **第二行**');
      await side.press('Enter');
      await page.locator('.side-chat .chat-assistant').nth(1).waitFor();
      await shot('side-follow');
      await side.fill('hold');
      await side.press('Enter');
      const stop=page.locator('.side-chat .chat-stop');
      await stop.waitFor();
      await side.fill('草稿');
      await shot('side-hold');
      await stop.click();
      await page.locator('.side-chat .chat-send').waitFor();
      if(await side.inputValue()!=='hold\n\n草稿')throw Error('Side question or draft lost');
      await shot('side-stopped');
      await side.fill('fail');
      await side.press('Enter');
      await page.locator('.side-chat .session-error').waitFor();
      if(await side.inputValue()!=='fail')throw Error('Side retry unavailable');
      await shot('side-failed');
      await side.fill('追问草稿');
      const reopen=async()=>{
        await d.esc();
        await page.locator('[data-stage=SHIPPED] .board-task-link').first().click();
        await page.waitForTimeout(720);
        if(!await page.locator('.session-tools-toggle').first().isVisible()){
          await click('.session-expand');
          await page.waitForTimeout(480);
        }
        if(!await page.locator('.session-tools').first().isVisible())await click('.session-tools-toggle');
      };
      await reopen();
      await side.waitFor();
      if(await side.inputValue()!=='追问草稿'||await page.locator('.side-chat .chat-assistant').count()!==2)throw Error('Side drafts or answers lost');
      await shot('side-restored');
      await side.fill('hold');
      await side.press('Enter');
      await stop.waitFor();
      await side.fill('新草稿');
      await reopen();
      await stop.waitFor();
      if(await side.inputValue()!=='新草稿')throw Error('Side request lost');
      await shot('side-rejoined');
      await stop.click();
    }),
  },
  reader: {
    seed: ctx=>require('./patch-fixture.cjs').reader(ctx),
    run: async drivers=>{
      const {page,shot,click,tap,esc}=drivers;
      const {drag,key}=await openReadingFile(drivers);
      await shot('reader-crlf');
      await drag(773,256,799,256);
      await shot('reader-word');
      await key('Shift+ArrowRight');
      await key('Shift+ArrowLeft');
      for(let i=0;i<5;i++)await key('Shift+ArrowRight');
      await shot('reader-keys');
      await key('Shift+ArrowLeft');
      await drag(773,256,1125,299);
      await shot('reader-wrap');
      await key('Meta+a');
      await shot('reader-all');
      await key('End');
      await page.waitForTimeout(370);
      await page.mouse.move(840,531);
      await page.mouse.wheel(0,172);
      await shot('reader-end');
      const mode=name=>click('.file-modes [aria-label="'+name+'"]');
      await mode('编辑');
      await shot('reader-edit');
      await mode('源码');
      await shot('reader-back');
      await tap(821,426);
      await key('Meta+ArrowUp');
      await page.waitForTimeout(320);
      await page.mouse.move(830,457);
      await page.mouse.wheel(0,-172);
      await shot('reader-home');
      await key('Meta+f');
      await page.keyboard.insertText('金额记录');
      await page.waitForTimeout(430);
      await key('Shift+Enter');
      await shot('reader-last');
      await key('Enter');
      await shot('reader-first');
      await mode('编辑');
      await shot('reader-edit-top');
      await tap(937,253);
      await key('Shift+Enter');
      await shot('reader-edit-last');
      await mode('源码');
      await shot('reader-find-back');
      await tap(937,253);
      await key('Meta+a');
      await page.keyboard.insertText('金额记');
      await shot('reader-new-query');
      await esc();
      await tap(824,383);
      await mode('编辑');
      await page.waitForTimeout(310);
      await key('Meta+f');
      await key('Meta+a');
      await page.keyboard.insertText('金额记');
      await shot('reader-edit-query');
    },
  },
  patchSelection: {
    seed: ctx=>require('./patch-fixture.cjs')(ctx),
    run: async drivers=>{
      const {page,shot,click,tap,esc}=drivers;
      const {key,drag}=await openReadingFile(drivers);
      await click('[aria-label="未提交的更改"]');
      await page.locator('.file-diff .patch-line').first().waitFor();
      await page.waitForTimeout(510);
      await drag(835,274,861,274);
      await shot('patch-first');
      await page.mouse.click(847,274,{button:'right'});
      await click('.file-context-menu button');
      await page.locator('.markdown-review-dialog textarea').fill('核对金额');
      await click('.markdown-review-dialog footer button');
      await shot('patch-note');
      await tap(847,274);
      await page.waitForTimeout(310);
      if(await page.locator('.markdown-review-dialog').isVisible())await esc();
      await drag(835,296,861,319);
      await shot('patch-lines');
      await drag(835,502,910,866,true);
      await shot('patch-edge');
      await key('Home');
      await page.waitForTimeout(340);
      await key('Meta+a');
      await shot('patch-all');
      await key('End');
      await shot('patch-end');
      await key('Home');
      await key('Meta+f');
      await page.keyboard.insertText('已复核');
      await page.waitForTimeout(390);
      await key('Shift+Enter');
      await shot('patch-last');
    },
  },
  hunks: {
    seed: (ctx)=>require('./patch-fixture.cjs')(ctx),
    run: async ({ page, shot, click, tap, esc }) => {
      await tap(65, 354);
      await page.waitForTimeout(350);
      await tap(1150, 302);
      await page.waitForTimeout(670);
      await tap(1403, 87);
      await page.waitForTimeout(560);
      await tap(1362, 88);
      await page.waitForTimeout(650);
      await click('.files-row');
      await page.waitForTimeout(420);
      await click('[aria-label="未提交的更改"]');
      await shot('hunks');
      await click('[aria-label="下一处更改"]');
      await shot('hunks-next');
      await click('[aria-label="上一处更改"]');
      await click('[aria-label="上一处更改"]');
      await shot('hunks-last');
      await click('[aria-label="下一处更改"]');
      await tap(1147, 212);
      await page.keyboard.insertText('已复核');
      await page.waitForTimeout(410);
      await page.keyboard.press('Enter');
      await shot('hunks-find');
      await esc();
      await click('.file-modes [aria-label="编辑"]');
      await page.locator('.cm-content[contenteditable="true"]').first().focus();
      await page.keyboard.press('Meta+ArrowRight');
      await page.keyboard.insertText(' 重算');
      await click('[aria-label="未提交的更改"]');
      await page.locator('.file-diff .patch-line').filter({hasText:'重算'}).first().waitFor();
      await shot('hunks-edit');
      await tap(1241, 645);
      await page.locator('.session-patch .patch-line').filter({hasText:'重算'}).first().waitFor();
      await shot('hunks-scoped');
      await tap(870, 234);
      await shot('hunks-folded');
      await tap(870, 234);
      await page.locator('.changes-scope button').last().click();
      await page.locator('.session-patch .patch-line[data-kind=remove]').first().waitFor();
      await shot('hunks-uncommitted');
    },
  },
  limit: {
    run: async ({ ctx, page, shot, tap }) => {
      const board = await ctx.api('workspace/spaces/personal/snapshot?cards=true');
      const task = board.tasks.find((t) => t.title === '核对退款金额');
      const path = 'tasks/' + task.id + '/file';
      const resp = await fetch(ctx.env.CALA_URL + '/v1/' + path + '?path=totals.txt', {
        headers: { Authorization: 'Bearer ' + ctx.env.CALA_TOKEN },
      });
      if (!resp.ok) throw Error('Read search input failed');
      const original = await resp.text();
      const records = Array.from(
        { length: 256 },
        (_, i) => '退款单据 #' + String(i + 1).padStart(4, '0') + (i < 200 ? ' 完成' : ' 复核'),
      ).join('\n');
      await ctx.api(path, { path: 'totals.txt', text: records, expected: original }, 'PUT');
      await tap(65, 354);
      await page.waitForTimeout(360);
      await tap(1150, 302);
      await page.waitForTimeout(720);
      await tap(1403, 87);
      await page.waitForTimeout(420);
      await tap(1362, 88);
      await page.waitForTimeout(650);
      await tap(1256, 178);
      const query = async (value) => {
        await page.keyboard.press('Meta+a');
        await page.keyboard.insertText(value);
        await page.waitForTimeout(460);
      };
      await query('退款单据');
      await shot('search-limited');
      await page.mouse.move(1310,362);
      await page.mouse.wheel(0,104*86);
      await shot('search-tail');
      await query('完成');
      await shot('search-exact');
      const mode=page.locator('[aria-label="按文件名搜索"]').first();
      await page.locator('[aria-label="清空搜索"]').first().click();
      await mode.click();
      await tap(1248,178);
      await query('totals');
      await shot('search-name');
      await mode.click();
      await tap(1248,178);
      await query('0256');
      await page.keyboard.press('Enter');
      await shot('search-only');
      await tap(1248, 178);
      await query('0128');
      await page.keyboard.press('Enter');
      await shot('search-middle');
    },
  },
  offer: {
    run: async ({ ctx, page, shot, click, tap, settings }) => {
      const http = require('node:http');
      const { once } = require('node:events');
      const server = http.createServer((req, res) => {
        if (!req.url.endsWith('/models')) return res.writeHead(404).end();
        res
          .writeHead(200, { 'Content-Type': 'application/json' })
          .end(JSON.stringify({ data: [{ id: 'fixture-lead' }, { id: 'listed-only' }] }));
      });
      server.listen(0, '127.0.0.1');
      await once(server, 'listening');
      try {
        for (const name of ['Aster', 'Birch'])
          await ctx.api('providers', {
            kind: 'api',
            source: 'custom',
            protocol: 'openai-responses',
            name,
            base_url: 'http://127.0.0.1:' + server.address().port + '/' + name + '/v1',
            api_key: 'loopback-only',
          });
        const sources = (await ctx.api('providers')).providers.filter((p) => p.kind === 'api');
        if (sources.length !== 2) throw Error('Expected two local sources');
        await click('.sidebar-user-settings');
        await page.locator('.settings-navigation button').nth(5).click();
        await page.waitForTimeout(1770);
        await tap(834, 229);
        await shot('agent-sources');
        await page.locator('.agent-model-search input').fill('team-fast');
        await shot('agent-manual');
        await page.locator('.agent-model-option').filter({ hasText: 'Birch' }).click();
        await shot('agent-explicit');
      } finally {
        server.close();
        server.closeAllConnections();
      }
    },
  },
  agentTier: {
    env: { CALA_TEST_DESKTOP_TIERS: 'tiers' },
    run: async ({ page, settings, tap, shot }) => {
      await settings(5);
      await page.waitForTimeout(530);
      await tap(834, 229);
      await page.bringToFront();
      await page.locator('.agent-model-option').filter({ hasText: 'fixture-worker' }).hover();
      await page.locator('.agent-effort-menu button').filter({ hasText: /^高$/ }).first().click();
      await page.locator('.speed-option').filter({ hasText: /^Fast$/ }).click();
      await shot('agent-tier');
      await page.locator('.agent-access button').filter({ hasText: /^请求审批$/ }).click();
      await shot('agent-access');
    },
  },
  ...require('./configuration-test.cjs'),
  space: {
    run: async ({ page, shot, click, tap, pick, esc }) => {
      const snap = async (n) => {
        await page.waitForTimeout(440);
        await shot(n);
      };
      await tap(87, 85);
      await snap('spaces');
      await pick('新建 Space');
      await snap('new-space');
      await esc();
      await tap(60, 208);
      await snap('new-group');
      await page.locator('.project-editor input').first().fill('工具组');
      await pick('创建分组');
      await snap('group-empty');
      await page.locator('.new-project-pill').click();
      await snap('new-project');
      await pick('从 URL 克隆');
      await snap('clone');
      await page.locator('#project-url').fill('https://github.com/example/rust.git');
      await snap('clone-ready');
    },
  },
  pref: {
    run: async ({ page, shot, click, tap, esc, settings }) => {
      await tap(209, 835);
      await page.waitForTimeout(490);
      await shot('general');
      await page.locator('.settings-navigation button').nth(2).click();
      await page.waitForTimeout(675);
      await shot('shortcuts');
      await tap(1150, 325);
      await page.waitForTimeout(410);
      await shot('shortcut-menu');
      await esc();
      await page.mouse.move(1182, 754);
      await page.mouse.wheel(0, 1850);
      await page.waitForTimeout(540);
      await shot('shortcut-bottom');
    },
  },
  shortSettings: {
    run: async ({page, tap, shot, resize}) => {
      await tap(209,835);
      const nav=page.locator('.settings-navigation');
      await nav.waitFor();
      await resize(1050,402);
      await shot('settings-short');
      await page.mouse.move(311,282);
      await page.mouse.wheel(0,380);
      await page.waitForFunction(() => {
        const n=document.querySelector('.settings-navigation');
        return n.scrollTop>0 && n.scrollTop+n.clientHeight>=n.scrollHeight-1;
      });
      await shot('settings-short-tail');
      await tap(310,353);
      await nav.locator('button[aria-current="page"]').filter({hasText:'项目'}).waitFor();
      await shot('settings-short-projects');
      await page.mouse.move(310,237);
      await page.mouse.wheel(0,-380);
      await page.waitForFunction(() => document.querySelector('.settings-navigation').scrollTop===0);
      await tap(310,101);
      await nav.waitFor({state:'detached'});
    },
  },
  languages: {
    run: async ({page, tap, shot, resize}) => {
      const languages = [['zh-TW','繁體中文'],['en','English'],['fr','Français'],['es','Español'],
                         ['ko','한국어'],['ja','日本語'],['zh-CN','简体中文']];
      await tap(209, 835);
      await page.waitForTimeout(570);
      for (const [code,label] of languages) {
        await tap(1125,554);
        await page.getByRole('menuitemradio',{name:label,exact:true}).click();
        await page.waitForFunction(value=>localStorage.getItem('cala.workspace.locale')===value,code);
        await shot('language-'+code);
        if (code==='fr') {
          await resize(1030,810);
          await shot('language-fr-narrow');
          await resize(1440,868);
          await page.waitForTimeout(370);
        }
      }
      await resize(1050,488);
      await page.waitForTimeout(550);
      await page.mouse.move(803,362);
      await page.mouse.wheel(0,320);
      await page.waitForTimeout(420);
      await shot('language-short');
      await page.getByRole('button',{name:/界面语言/}).click();
      await page.mouse.move(5,3);
      await page.waitForTimeout(380);
      await shot('language-current');
      await page.keyboard.press('End');
      await page.waitForTimeout(250);
      await shot('language-end');
      await page.keyboard.press('ArrowDown');
      await page.waitForTimeout(260);
      await shot('language-first');
      await page.keyboard.press('Escape');
    },
  },
  changedAppearance: {
    run: async ({page,click,shot,tap})=>{
      await tap(209,835);
      await click('.theme-switch');
      await page.locator('.workspace-app[data-theme=dark]').waitFor();
      await shot('general-dark');
      await click('.theme-switch');
      await page.locator('.workspace-app[data-theme=light]').waitFor();
      for(const [y,choice] of [[436,'16 px'],[498,'Tokyo Night'],[614,'排队 · 等待本轮结束'],[676,'深色'],[553,'English']]){
        await tap(1210,y);
        await page.locator('.choice-menu-label').filter({hasText:choice}).first().click();
      }
      await shot('general-english');
      await page.reload();
      await page.locator('.board-new-topic').first().waitFor();
      await tap(209,835);
      await shot('general-restored');
    },
  },
  general: {
    run: async ({ page, shot, click, tap, esc, settings }) => {
      await tap(209, 835);
      await page.waitForTimeout(490);
      for (let [n, y] of [
        ['size', 432],
        ['palette', 494],
        ['locale', 554],
        ['mode', 615],
        ['dock', 670],
      ]) {
        await tap(1125, y);
        await page.waitForTimeout(390);
        await shot('menu-' + n);
        await esc();
      }
      await tap(334, 199);
      await page.locator('.settings-navigation button').nth(2).click();
      await page.waitForTimeout(530);
      await tap(1150, 268);
      await page.waitForTimeout(360);
      await shot('shortcut-options');
      await esc();
      await tap(1277, 169);
      await page.keyboard.press('Meta+N');
      await page.waitForTimeout(410);
      await shot('shortcut-key');
      await page.locator('#shortcut-search').click({modifiers:['Meta']});
      await shot('shortcut-mouse');
      await page.keyboard.press('Escape');
      await page.locator('.shortcut-search button[aria-pressed=true]').click();
      await page.locator('#shortcut-search').fill('新建话题');
      await shot('shortcut-name');
      await tap(1120,265);
      await shot('shortcut-filtered');
    },
  },
  sessionTrash: {
    seed: async ({api}) => {
      const task = (await api('snapshot')).tasks.find(t => t.title === '核对退款金额');
      await api('tasks/'+task.id, undefined, 'DELETE');
      await api('session-retention', {trash_days:7}, 'PATCH');
    },
    run: async ({ page, shot, settings }) => {
      await settings(4);
      await page.getByRole('button', {name:'已删除的会话 · 1'}).click();
      await page.getByRole('button', {name:'恢复', exact:true}).waitFor();
      await page.locator('.settings-content').evaluate(el => { el.scrollTop = el.scrollHeight; });
      await shot('trash-restore');
    },
  },
  resources: {
    run: async ({ page, shot, click, tap, esc, settings }) => {
      await settings(3);
      await shot('connectors');
      await tap(1250, 117);
      await shot('host-select');
      await esc();
      await page.locator('.settings-navigation button').nth(4).click();
      await page.waitForTimeout(940);
      await shot('devices');
    },
  },
  device: {
    run: async ({ page, shot, tap, esc, settings }) => {
      await settings(4);
      await shot('devices');
      await tap(1329, 115);
      await shot('device-pair');
      const field = page.locator('.remote-code-input');
      await field.fill('246-680');
      await tap(677, 423);
      await page.waitForFunction(() => {
        const input = document.querySelector('.remote-code-input');
        return input.value.length === 6 && input.selectionStart === 3 && input.selectionEnd === 4;
      }, null, {timeout: 3000});
      await shot('pair-correction');
      await esc();
      await tap(1314, 498);
      await shot('device-lines');
      await esc();
      await page.mouse.move(1167, 548);
      await page.mouse.wheel(0, 1460);
      await shot('device-bottom');
    },
  },
  tree: {
    run: async ({ page, shot, click, tap, settings }) => {
      await settings(4);
      await page.mouse.move(1167, 548);
      await page.mouse.wheel(0, 1460);
      await page.waitForTimeout(480);
      await click('.worktree-summary');
      await page.locator('.worktree-detail').waitFor();
      await shot('device-disks');
      await click('.worktree-summary');
      await page.waitForTimeout(560);
      await click('summary');
      await page.waitForTimeout(510);
      await page.mouse.move(1122, 744);
      await page.mouse.wheel(0, 1800);
      await shot('device-advanced');
    },
  },
  link: {
    run: async ({ page, shot, tap, pick, esc, settings }) => {
      await settings(4);
      await tap(1318, 113);
      await page.waitForTimeout(350);
      await pick('通过链接配对');
      await page.waitForTimeout(350);
      if (!(await page.locator('.remote-form input').inputValue())) await shot('pair-link');
      await esc();
      await tap(1304, 501);
      await page.waitForTimeout(350);
      await pick('Relay');
      await shot('route-relay');
    },
  },
  proj: {
    run: async ({ page, shot, click, esc, settings }) => {
      await settings(6);
      await shot('space-settings');
      await click('.emoji-trigger');
      await page.waitForTimeout(360);
      await shot('space-emoji');
      await page.keyboard.type('鲸');
      await shot('space-whale');
      await esc();
      await page.locator('.settings-navigation button').nth(7).click();
      await shot('project-settings');
      await page.locator('.settings-project-item').filter({ hasText: 'Checkout' }).first().click();
      await page.waitForTimeout(770);
      await shot('project-detail');
      for (const [i, name] of ['general', 'radar', 'agent', 'messages'].entries()) {
        if (i && (await page.locator('.project-settings-tabs [role=tab]').count()) > i) {
          await page.locator('.project-settings-tabs [role=tab]').nth(i).click();
          await page.waitForTimeout(600);
          await shot('project-' + name);
        }
      }
    },
  },
  ext: {
    run: async ({ page, shot, click, tap, pick, settings }) => {
      await settings(7);
      await page.locator('.settings-project-item').filter({ hasText: 'Checkout' }).first().click();
      await page.waitForTimeout(890);
      await tap(1107, 436);
      await page.waitForTimeout(460);
      await shot('extension-edit');
      await page.mouse.move(949, 501);
      await page.mouse.wheel(0, 1000);
      await page.waitForTimeout(570);
      await shot('extension-bottom');
      await page.mouse.wheel(0, -1000);
      await page.waitForTimeout(450);
      await pick('全局设置');
      await page.waitForTimeout(610);
      await shot('extension-global');
    },
  },
  order: {
    run: async (d) => {
      const {page, shot, tap, esc, settings}=d;
      await settings(7);
      await page.locator('.settings-project-item').filter({ hasText: 'Checkout' }).first().click();
      await page.waitForTimeout(890);
      await tap(1126, 432);
      await page.waitForTimeout(650);
      await tap(1174, 654);
      await shot('extension-filters');
      await esc();
      await tap(1311, 653);
      await page.waitForTimeout(460);
      await shot('extension-sort');
      await page.getByRole('button',{name:'完成',exact:true}).first().click();
      await page.waitForTimeout(530);
      await tap(1238, 386);
      await page.waitForTimeout(600);
      await shot('extension-add');
      const source=page.locator('.extension-install input');
      await source.fill('badrepo');
      await source.press('Enter');
      await shot('extension-invalid');
      await directories.install(d);
    },
  },
  radar: {
    run: async ({ page, shot, click, esc }) => {
      const button = (root, name) => root.getByRole('button', { name, exact: true });
      const radar = page.locator('.radar-page');
      const editor = page.locator('.radar-source-editor');
      const source = radar.locator('.radar-source-row').filter({ hasText: '客户反馈' });
      const identity = source.locator('.radar-source-identity');

      await click('.sidebar-user-settings');
      await button(page.locator('.settings-navigation'), '项目').click();
      await page.locator('.settings-project-item').filter({ hasText: 'Checkout' }).click();
      await page.getByRole('tab', { name: '雷达', exact: true }).click();
      await button(radar, '添加来源').click();
      await button(editor, '飞书 / Lark 群').waitFor();
      await shot('radar-add');
      for (const [name, key] of [
        ['飞书 / Lark 群', 'feishu'],
        ['邮箱 · IMAP', 'imap'],
        ['推送', 'push'],
      ]) {
        await button(editor, name).click();
        await editor.getByRole('button', { name, exact: true, pressed: true }).waitFor();
        await page.waitForTimeout(530);
        await shot('radar-' + key);
      }
      await editor.getByRole('textbox', { name: '来源名称', exact: true }).fill('客户反馈');
      await shot('radar-typed');
      await button(editor, '添加来源').click();
      await editor.waitFor({ state: 'hidden' });
      await identity.waitFor();
      await shot('radar-one');
      await radar.getByRole('tab', { name: '反馈', exact: true }).click();
      await radar.getByRole('heading', { name: '雷达', exact: true }).waitFor();
      await radar.locator('.radar-running[data-running=true]').waitFor();
      await shot('radar-board');

      // 68b9ac73 shows the policy inline and uses a separate pause/resume button.
      const popover = await button(radar, '雷达 运行中').isVisible();
      if (popover) await button(radar, '雷达 运行中').click();
      const toggle = async (name, checked) => {
        const control = state => page.getByRole('switch', { name, checked: state, exact: true });
        await control(!checked).click();
        await control(checked).and(page.locator('[aria-busy=false]')).waitFor();
      };
      const policy = popover ? '自动处理' : '自动启动 Topic';
      await toggle(policy, true);
      await toggle(policy, false);
      if (popover) {
        await toggle('雷达运行', false);
        await toggle('雷达运行', true);
        await esc();
      } else {
        await button(radar, '暂停雷达').click();
        await button(radar, '恢复雷达').click();
      }
      await radar.locator('.radar-running[data-running=true]').waitFor();
      await radar.getByRole('tab', { name: /^来源\s*1$/ }).click();
      await identity.waitFor();
      await shot('radar-sources-one');
      await button(source, '暂停 客户反馈').click();
      await button(source, '启用 客户反馈').waitFor();
      await identity.click();
      await editor.getByRole('heading', { name: '客户反馈', exact: true }).waitFor();
      await shot('radar-source-off');
    },
  },
  radarDecision:{
    seed:reports.seed,
    run:async ctx=>{
      const {page,click,shot}=ctx;
      await openRadar(ctx);
      await click('.radar-issue');
      const filter='.radar-evidence-heading button';
      await click(filter);
      await page.locator('.radar-evidence-search input').fill('切换');
      await page.waitForFunction(()=>document.querySelectorAll('.radar-evidence').length===1);
      await shot('radar-evidence-search');
      await click(filter);
      await page.waitForFunction(()=>document.querySelectorAll('.radar-evidence').length===2);
      await click('.radar-detail footer .radar-secondary');
      await page.locator('.radar-undo button').waitFor();
      await shot('radar-archived');
      await click('.radar-undo button');
      await page.locator('.radar-issue').waitFor();
      await shot('radar-restored');
      await click('.radar-issue');
      await page.locator('.radar-detail footer button').last().click();
      await reports.launched(ctx.ctx);
      await page.locator('.board-task-link').filter({hasText:'Fixture completed'}).first().waitFor();
      await shot('radar-launched',false,1100);
    }
  },
  radarPages:{
    seed:reports.seedPages,
    run:async ctx=>{
      const {page,click,shot}=ctx;
      await openRadar(ctx);
      await page.locator('.radar-issue').first().waitFor();
      await shot('radar-many');
      await click('.radar-issue');
      await page.locator('.radar-evidence').first().waitFor();
      for(const [x,y,lines,key] of [[1181,638,58,'reports'],[613,608,48,'issues']]){
        await page.mouse.move(x,y);
        for(let i=0;i<lines;i++)await page.mouse.wheel(0,86);
        await shot('radar-more-'+key,false,1080);
      }
      const input=page.locator('.radar-search-row input');
      await input.fill('问题4');
      await page.waitForTimeout(540);
      await input.fill('问题41');
      await page.waitForFunction(()=>document.querySelectorAll('.radar-issue').length===1);
      await shot('radar-one-result');
    }
  },
  feedback: {
    seed: reports.seed,
    run: async (ctx) => {
      const {page, shot, tap} = ctx;
      await openRadar(ctx);
      await shot('radar-list');
      await tap(423, 347);
      await page.waitForTimeout(790);
      await shot('radar-detail');
      await tap(377, 169);
      await page.waitForTimeout(650);
      await shot('radar-sources');
      await tap(479, 314);
      await page.waitForTimeout(740);
      await shot('radar-config');
    },
  },
  directory: {
    seed: async (ctx) => {
      await require('./topic-test.cjs').directorySeed(ctx);
    },
    run: async ({ page, one, open, shot, click, tap }) => {
      await open();
      await page.waitForTimeout(640);
      await tap(59, 353);
      await shot('directory-board');
      await page.mouse.move(832,406);
      for(let i=0;i<32;i++){
        await page.mouse.wheel(0,86);
        await page.waitForTimeout(18);
      }
      await shot('directory-scroll');
      await page.mouse.move(832,406);
      await page.mouse.wheel(0,-42*86);
      await page.waitForTimeout(350);
      await click('.session-directory-trigger');
      await shot('directory');
      const filters=page.locator('.directory-tabs button');
      await filters.nth(3).click();
      await shot('directory-done');
      await filters.first().click();
      await one('.directory-search input').fill('验收会话 11');
      await shot('directory-match');
      await page.keyboard.press('ArrowDown');
      await shot('directory-next');
      await filters.nth(1).click();
      await shot('directory-empty');
      await filters.nth(3).click();
      await shot('directory-done-empty');
      await filters.nth(2).click();
      await shot('directory-working');
      await page.keyboard.press('ArrowUp');
      await page.keyboard.press('Enter');
      await page.waitForTimeout(530);
      await shot('directory-result');
      await click('.chat-run');
      await one('.chat-run').waitFor({state:'hidden'});
      await page.waitForTimeout(1200);
      await shot('directory-started');
    },
  },
  fork: {
    seed: async (ctx) => {
      await require('./related-test.cjs').branch(ctx);
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ shot, click, tap, pick }) => {
      await tap(58, 355);
      await shot('fork-board');
      await tap(1339, 269);
      await shot('fork-group');
      await pick('分叉核对');
      await shot('fork');
      await click('.fork-history summary');
      await shot('fork-history');
      await click('.fork-history>button');
      await shot('fork-parent');
    },
  },
  cutoff: {
    env:{CALA_DESKTOP_BENCH:'1'},
    seed:require('./related-test.cjs').forkHistory,
    run:async ({page,tap,pick,shot,click})=>{
      await tap(58,355);
      await page.waitForTimeout(450);
      await tap(1339,269);
      await shot('cutoff-group');
      await pick('分叉核对');
      await click('.fork-history summary');
      const parent=page.locator('.fork-history');
      await parent.locator('.chat-message').first().waitFor();
      await shot('fork-old');
      await page.mouse.move(1200,451);
      for(const n of [4,8,12,20,20,52]){
        await page.mouse.wheel(0,-86*n);
        await page.waitForTimeout(710);
      }
      await shot('fork-paged');
      if(await parent.getByText('核对退款记录 #41',{exact:true}).count())throw Error('Newer history crossed fork cutoff');
    }
  },
  child: {
    seed: async (ctx) => {
      await require('./related-test.cjs').children(ctx);
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, tap }) => {
      await tap(58, 355);
      await shot('children-board');
      await tap(753, 271);
      await shot('children');
      await tap(1402, 87);
      await shot('children-wide');
      await click('.child-sessions div button');
      await shot('children-pane');
      await page.locator('.child-sessions div button').last().click();
      await shot('children-other');
      const children=page.locator('.child-sessions div button');
      const drafts=page.locator('.session-compose textarea');
      await children.first().click();
      await page.waitForTimeout(660);
      await drafts.nth(1).fill('右侧草稿');
      await page.waitForTimeout(430);
      await drafts.nth(0).fill('主会话草稿');
      await shot('children-typed');
      await children.last().click();
      await page.waitForTimeout(790);
      await children.first().click();
      await shot('children-back');
      if(await drafts.nth(1).inputValue()!=='右侧草稿')throw Error('Missing child draft');
      await drafts.nth(1).press('Enter');
      await drafts.nth(0).click();
      await page.locator('.session-scroll').last().getByText('右侧草稿',{exact:true}).waitFor();
      await shot('children-sent',false,2030);
      await page.mouse.move(916,472);
      await page.mouse.down();
      await page.mouse.move(752,471,{steps:16});
      await page.mouse.up();
      await shot('children-resized');
      await tap(1403,146);
      await shot('children-closed');
      if(await drafts.first().inputValue()!=='主会话草稿')throw Error('Missing parent draft');
      console.log('Remaining composers',await drafts.count());
    },
  },
  ledger: {
    seed: async (ctx) => {
      await require('./statistics-test.cjs').readings(ctx);
    },
    run: async ({ page, shot, tap }) => {
      await page.waitForTimeout(1580);
      await page.mouse.move(48, 837);
      await page.waitForTimeout(820);
      await shot('stat-data-brief', true);
      await tap(50, 835);
      await page.waitForTimeout(750);
      await shot('stat-data');

      await tap(1329, 349);
      await page.waitForTimeout(480);
      await shot('stat-data-model');
      await page.mouse.move(820, 414);
      await page.waitForTimeout(380);
      await shot('stat-data-bar', true);
      await page.mouse.move(1350, 788);
      await page.waitForTimeout(630);
      await shot('stat-data-day', true);
      await page.mouse.wheel(0, 650);
      await page.waitForTimeout(440);
      await shot('stat-data-detail');
      await page.mouse.move(1190,566);
      await page.mouse.wheel(0,-688);
      await page.waitForTimeout(550);
      const today=new Date();
      const day=Math.round((today.setHours(0,0,0,0)-new Date(today.getFullYear(),0,1))/86400000);
      if(day>=43){
        await page.locator('.token-day[data-day="'+today.getTime()+'"]').first().click();
        await page.keyboard.press('ArrowLeft');
        await page.keyboard.press('Enter');
        await shot('stat-day-earlier');
      }
      await tap(489,168);
      await page.waitForTimeout(380);
      await page.locator('.token-range [tabindex="0"][aria-label]').first().focus();
      for(const key of ['ArrowLeft','ArrowLeft','Enter','ArrowLeft','Enter']){
        await page.keyboard.press(key);
        await page.waitForTimeout(120);
      }
      await shot('stat-selection');
      await page.locator('.token-range .settings-primary').click();
      await page.locator('.token-range').waitFor({state:'hidden'});
      await shot('stat-custom');
    },
  },
  recent: {
    seed: async (ctx) => {
      await require('./recent-test.cjs').recentSeed(ctx);
    },
    run: async ({ page, one, shot, click, pick, esc }) => {
      await click('.bot-trigger');
      await page.waitForTimeout(960);
      await click('.bot-overview-title [data-pane=jobs]');
      const watch = page.locator('.bot-tools .bot-line').filter({ hasText: '排查重复的支付回调' });
      const decision = page.locator('.bot-tools .bot-line').filter({ hasText: '预发布环境' });
      await watch.waitFor();
      await decision.waitFor();
      await shot('bot-recent');
      const search = one('.bot-tools .bot-search input');
      await search.fill('zz-no-hit');
      await watch.waitFor({ state: 'hidden' });
      await shot('bot-recent-search');
      await search.fill('');
      await watch.click();
      await page.getByRole('button', { name: '停止跟进' }).waitFor();
      await shot('bot-follow');
      await pick('停止跟进');
      await page.getByRole('button', { name: '停止跟进' }).waitFor({ state: 'hidden' });
      await esc();
      await decision.waitFor();
      await watch.waitFor({ state: 'hidden' });
      await shot('bot-unfollow');
    },
  },
  ...require('./bot-reference.cjs'),
  botSummary: {
    seed: ctx => require('./bot-test.cjs').summarySeed(ctx),
    run: async ({page,shot,click}) => {
      await click('.bot-trigger');
      await page.waitForTimeout(1150);
      await shot('bot-summary-pulse');
      await click('[data-pane=pulse]');
      await page.locator('.bot-summary').waitFor();
      await shot('bot-summary');
      await click('.bot-summary');
      await page.locator('.bot-summary').waitFor({state:'hidden'});
      await shot('bot-summary-flash',false,610);
      await shot('bot-summary-open',false,1060);
      await click('.bot-jumps button:first-child');
      await page.locator('.bot-summary').waitFor();
      await page.waitForTimeout(1000);
      await shot('bot-summary-return');
    },
  },
  botMultiple: {
    seed: ctx => require('./bot-test.cjs').summarySeed(ctx,true),
    run: async ({page,shot,click}) => {
      await click('.bot-trigger');
      await page.waitForTimeout(1150);
      await click('[data-pane=pulse]');
      await page.locator('.bot-summary').waitFor();
      await shot('bot-summary-many');
      await click('.bot-summary');
      await page.locator('.bot-summary').waitFor({state:'hidden'});
      await shot('bot-summary-jobs');
    },
  },
  botWork: {
    seed: async (ctx) => {
      await require('./bot-test.cjs').botSeed(ctx);
    },
    run: async ({ page, shot, click, pick, esc, settings }) => {
      await click('.bot-trigger');
      await page.waitForTimeout(1150);
      await shot('bot-work');
      await click('.bot-overview-title [data-pane=jobs]');
      await shot('bot-jobs');
      await esc();
      await shot('bot-jobs-back');
      await click('.bot-overview-title [data-pane=files]');
      await shot('bot-files');
      await esc();
      await click('.bot-overview-title [data-pane=schedules]');
      await shot('bot-plans');
      await esc();
      await click('[data-pane=search]');
      await shot('bot-history');
      await click('[data-pane=settings]');
      await shot('bot-preferences');
      await pick('记忆');
      await shot('bot-memory');
    },
  },
  botDetail: {
    seed: async (ctx) => {
      await require('./bot-test.cjs').botSeed(ctx);
    },
    run: async ({ page, shot, click, tap, pick, esc, settings }) => {
      await click('.bot-trigger');
      await page.waitForTimeout(1020);
      await click('.bot-tiles .bot-file:nth-child(2)');
      await page.waitForTimeout(400);
      await shot('bot-file');
      await pick('引用');
      await shot('bot-quote');
      await esc();
      await esc();
      await click('[data-pane=pulse][class=bot-icon]').catch(() => {});
      if (!(await page.locator('.bot-pulse').isVisible())) await tap(1120, 92);
      await click('.bot-plan-rows button');
      await shot('bot-plan-detail');
      await tap(1106, 161);
      await click('.bot-overview-title .bot-icon');
      await page.waitForTimeout(490);
      await shot('bot-plan-new');
      await esc();
      await click('[data-pane=search]');
      await page.locator('.bot-search input').fill('周报');
      await page.waitForTimeout(440);
      await shot('bot-search-hit');
      await click('[data-pane=settings]');
      await tap(1360, 201);
      await page.waitForTimeout(500);
      await shot('bot-models');
    },
  },
  compactError: story('fail compact',async ({page,shot})=>{
    await page.locator('.session-context-meter').click();
    const compact=page.locator('.context-window-footer button');
    for(let i=0;i<2;i++){
      await compact.click();
      await compact.locator('.spin').waitFor();
      await page.locator('.context-window-notice').filter({hasText:'fixture failure'}).waitFor();
      if(i===0)await shot('context-failed');
    }
  }),
  ctx: {
    seed: async (ctx) => {
      await prepareStory(ctx, '核对上下文');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, checkout }) => {
      await checkout();
      await shot('context-meter');
      await page.locator('.session-context-meter').click();
      await page.waitForTimeout(1350);
      await shot('context-sample');
      const details = page.locator('.context-parts details');
      if ((await details.count()) > 1) {
        await details.nth(1).locator('summary').click();
        await page.waitForTimeout(400);
        await shot('context-skills');
        await page.locator('.context-skill-head input').fill('orders');
        await page.waitForTimeout(220);
        await shot('context-filter');
        await details.nth(0).locator('summary').click();
        await page.waitForTimeout(340);
        await shot('context-detail');
        await page.locator('.context-skill-head input').fill('退款');
        await shot('context-chinese');
        await page.locator('.context-skill-head input').fill('none-here');
        await shot('context-no-match');
      }
      const action=page.locator('.context-window-footer button');
      await action.click();
      await action.locator('.spin').waitFor();
      await shot('context-pending',false,95);
      await page.locator('.context-window-notice').waitFor();
      await shot('context-finished');
    },
  },
  topicFiles: {
    run: async ({ page, ctx, tap, one, shot, resize, open }) => {
      const files = require('./creation-test.cjs').trayFiles(ctx);
      await tap(1364, 87);
      await page.waitForTimeout(390);
      await tap(850, 300);
      await page.waitForTimeout(310);
      await tap(810, 436);
      await page.waitForTimeout(540);
      await one('.topic-intent').fill('整理退款');
      const input = one('.topic-compose-field input[type=file]');
      await input.setInputFiles(files.slice(0, 3));
      const items = page.locator('.creation-attachment');
      await items.nth(2).waitFor();
      await shot('topic-attachments');
      await input.setInputFiles(files.slice(3));
      await items.nth(7).waitFor();
      await shot('topic-tray');
      await items.nth(6).locator('button').click();
      await items.nth(7).waitFor({state:'detached'});
      await shot('topic-tray-next');
      await page.keyboard.press('Space');
      await items.nth(6).waitFor({state:'detached'});
      const tray = one('.topic-attachment-tray');
      // The DOM can lose the last tile before Chromium lays out the
      // remaining six. Check the wide scroll offset before resizing, just
      // as the native driver does, then check it again at 320 px.
      await page.waitForFunction(() => {
        const el = document.querySelector('.topic-attachment-tray');
        return el && el.clientWidth === 456 && el.scrollWidth === 712 && el.scrollLeft === 256;
      });
      await resize(320,650);
      await shot('topic-tray-narrow');
      const x = await tray.evaluate(el => el.scrollLeft);
      if (x !== 256) throw new Error('tray lost its scroll position: '+x);
      await page.mouse.move(180,250);
      await page.mouse.wheel(225,0);
      await page.waitForFunction(() => {
        const el = document.querySelector('.topic-attachment-tray');
        return el && el.scrollWidth - el.scrollLeft - el.clientWidth <= 1;
      });
      await shot('topic-tray-narrow-end');
      await resize(1440,868);
      await page.keyboard.press('Escape');
      await one('.topic-intent').waitFor({state:'hidden'});
      fs.unlinkSync(files[2]);
      await open();
      await tap(1364,87);
      await one('.topic-intent').waitFor();
      if(await items.count()!==0 || await one('.topic-intent').inputValue()!=='')throw Error('Cancelled draft was reused');
      await shot('topic-files-cancelled');
    },
  },
  upload: {
    run: async ({ page, ctx, checkout, shot, one }) => {
      await checkout();
      await one('.session-compose input[type=file]').setInputFiles([
        path.join(ctx.root, 'assets/desktop/cala.png'),
        path.join(ctx.root, 'README.md'),
      ]);
      await page.locator('.session-attachment').nth(1).waitFor();
      await shot('photos-ready');
      await one('.session-compose textarea').fill('看看附件');
      await page.keyboard.press('Enter');
      const button = one('.chat-pictures button:enabled');
      await button.waitFor();
      await page.waitForTimeout(1130);
      await shot('photos-sent');
      await button.click();
      await one('.picture-viewport img').waitFor();
      await shot('photo-zoom');
      await page.locator('.session-picture header button').nth(2).click();
      await shot('photo-large');
      await page.keyboard.press('Escape');
      await page.locator('.picture-viewport').waitFor({state:'hidden'});
      await one('.chat-attachments span').click();
      await shot('doc-attached');
    },
  },
  uploadError:{
    run:async ({page,ctx,checkout,one,shot})=>{
      await checkout();
      const file=path.join(ctx.dir,'note.txt');
      fs.writeFileSync(file,'try again');
      await one('.session-compose input[type=file]').setInputFiles(file);
      await one('.session-attachment').waitFor();
      fs.renameSync(file,file+'.gone');
      await one('.session-compose textarea').fill('重新发送');
      await page.keyboard.press('Enter');
      await page.locator('.session-error[role=alert]').first().waitFor();
      await shot('upload-error');
      fs.renameSync(file+'.gone',file);
      await one('.session-attachment button').click();
      await one('.session-compose input[type=file]').setInputFiles(file);
      await one('.session-attachment').waitFor();
      await one('.session-compose textarea').press('Enter');
      await one('.chat-attachments').waitFor();
    },
  },
  photo: {
    seed: async (ctx) => {
      await prepareStory(ctx, '核对 8 张大图');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, esc, checkout }) => {
      await checkout();
      await page.waitForFunction(
        () =>
          [...document.querySelectorAll('.markdown-image img')].filter((i) => i.naturalWidth === 3000)
            .length === 8,
      );
      await page.waitForTimeout(960);
      await page.locator('.markdown-image').last().scrollIntoViewIfNeeded();
      await page.mouse.move(1140, 480);
      await page.mouse.wheel(0, 6000);
      await page.waitForTimeout(410);
      await shot('photo-strip');
      await page.locator('.markdown-image').last().click();
      await page.waitForTimeout(550);
      await shot('photo-light');
      for (let i = 0; i < 4; i++) await page.locator('.session-picture header button').nth(2).click();
      await page.waitForTimeout(480);
      await shot('photo-zoomed');
      await page.mouse.move(720,455);
      await page.mouse.wheel(2400,0);
      await page.mouse.wheel(0,1800);
      await page.waitForFunction(()=>{
        const v=document.querySelector('.session-picture .picture-viewport');
        return v.scrollLeft>0 && v.scrollTop>0 && Math.abs(v.scrollWidth-v.clientWidth-v.scrollLeft)<=1
          && Math.abs(v.scrollHeight-v.clientHeight-v.scrollTop)<=1;
      });
      await page.mouse.wheel(-2400,0);
      await page.mouse.wheel(0,-1800);
      await page.waitForFunction(()=>{
        const v=document.querySelector('.session-picture .picture-viewport');
        return v.scrollLeft<=1 && v.scrollTop<=1;
      });
      console.log('PASS photo lower right and origin');
      await esc();
      await page.waitForTimeout(380);
      await click('.session-expand');
      await page.waitForTimeout(830);
      await shot('photo-expanded');
      await page.mouse.move(730,452);
      await page.mouse.wheel(0,-26*86);
      await shot('photo-middle');
      await page.mouse.move(730,452);
      await page.mouse.wheel(0,60*86);
      await shot('photo-tail');
    },
  },
  chart: {
    seed: async (ctx) => {
      await prepareStory(ctx, '展开退款分布');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, open, shot, click, tap, checkout }) => {
      await checkout();
      await page.frameLocator('.session-visual iframe').getByText('展开明细').waitFor();
      await shot('chart');
      await page.frameLocator('.session-visual iframe').getByText('展开明细').click();
      await page.waitForTimeout(410);
      await shot('chart-open');
      await tap(32, 28);
      await shot('chart-dark');
      await page.mouse.move(1100,570);
      await page.mouse.wheel(0,-172);
      await shot('chart-scroll');
      const expanded=page.frameLocator('.session-visual iframe').locator('button[aria-expanded=true]');
      const bounds=await expanded.boundingBox();
      await page.keyboard.press('Meta+k');
      const search=page.locator('.goto-desktop-panel');
      await search.waitFor();
      await shot('chart-search');
      await page.keyboard.press('Escape');
      await search.waitFor({state:'hidden'});
      await expanded.waitFor();
      if(Math.abs((await expanded.boundingBox()).y-bounds.y)>1)throw Error('Search moved chart');
      await page.keyboard.press('Meta+k');
      await search.waitFor();
      await page.waitForTimeout(450);
      await page.mouse.click(bounds.x+12,bounds.y+12);
      await page.waitForTimeout(670);
      console.log('Chart after outside click',await expanded.count(),await search.isVisible());
      if(await search.isVisible())await page.keyboard.press('Escape');
      await page.locator('.session-back').first().click();
      await page.locator('.session-visual').waitFor({state:'detached'});
      await shot('chart-back');
    },
  },
  wide: {
    seed: async (ctx) => {
      await prepareStory(ctx, '生成宽图表');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, open, shot, click, tap, checkout }) => {
      await checkout();
      await page.frameLocator('.session-visual iframe').getByText('展开明细').waitFor();
      await shot('viz-file');
      await tap(1402, 86);
      await shot('viz-wide');
      await page.frameLocator('.session-visual iframe').getByText('展开明细').click();
      await shot('viz-wide-open');
    },
  },
  flowError: story('检查图表语法', async ({ page, shot }) => {
    await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
    const block=page.locator('.tool-document-scroll .embedded-diagram');
    await block.getByText('mermaid · 无法渲染',{exact:true}).waitFor();
    await block.locator('pre').filter({hasText:'待核验'}).waitFor();
    await shot('doc-flow-error');
  }),
  flow: story('检查流程图', async ({ page, shot, click }) => {
    await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
    const doc=page.locator('.tool-document-scroll');
    await doc.locator('.diagram-trigger svg[viewBox][aria-roledescription]').waitFor();
    await doc.locator('.embedded-markdown strong').filter({hasText:'核对结果'}).waitFor();
    await doc.locator('pre').filter({hasText:'<button>'}).waitFor();
    await shot('doc-flow');
    await click('.diagram-trigger');
    await shot('doc-flow-zoom');
    await page.keyboard.press('Escape');
    await click('[aria-label="收起目录"]');
    await shot('doc-flow-wide');
  }),
  manual: story('检查手册', async ({ page, shot, click }) => {
    await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
    const images=page.locator('.tool-document-scroll .markdown-image');
    await images.nth(0).locator('img').waitFor();
    await images.nth(2).locator('img').waitFor();
    await page.waitForFunction(()=>[...document.querySelectorAll('.tool-document-scroll .markdown-image')].every(b=>!b.hasAttribute('aria-busy')));
    await shot('doc-picture');
    await images.first().click();
    await page.locator('.tool-image').waitFor();
    await shot('doc-picture-open');
    await page.keyboard.press('Meta+w');
    await page.locator('.tool-document-scroll').evaluate(el=>el.scrollTop=el.scrollHeight);
    await images.nth(2).locator('img').waitFor();
    await shot('doc-picture-last');
  }),
  artwork: story('核对封面', async ({ page, shot, click, pick }) => {
    await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
    await page.locator('.file-metadata').waitFor();
    await shot('notes-metadata');
    await click('[aria-label="收起目录"]');
    await shot('notes-wide');
    await click('.file-modes button:nth-child(2)');
    await shot('notes-wide-source');
    await click('.file-modes button:first-child');
    await click('[aria-label="显示目录"]');
    await pick('mark.png');
    await page.locator('.tool-image').waitFor();
    await shot('image-file');
    await click('[aria-label="缩小图片"]');
    await shot('image-small');
    await click('[aria-label="重置缩放"]');
    await click('[aria-label="放大图片"]');
    await click('[aria-label="放大图片"]');
    await shot('image-150');
    await page.mouse.move(940,561);
    await page.mouse.wheel(460,0);
    await page.waitForFunction(()=>{
      const el=document.querySelector('.tool-image').closest('.tool-document-scroll');
      return el.scrollLeft>0 && Math.abs(el.scrollWidth-el.scrollLeft-el.clientWidth)<1;
    });
    await shot('image-panned');
    await page.mouse.move(940,561);
    await page.mouse.wheel(-460,0);
    await page.waitForFunction(()=>document.querySelector('.tool-image').closest('.tool-document-scroll').scrollLeft<1);
    console.log('PASS image right and left');
  }),
  doc: {
    seed: async (ctx) => {
      await prepareStory(ctx, '整理附件');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, pick, checkout, tap, esc,ctx }) => {
      await checkout();
      await shot('file-cards');
      await click('.session-file');
      await shot('snapshot-file');
      await pick('当前文件');
      await shot('current-file');
      await pick('审核报告');
      await page.waitForTimeout(840);
      await shot('pdf');
      await page.mouse.move(1000,544);
      await page.mouse.wheel(0,670);
      await page.waitForTimeout(620);
      await shot('pdf-page2');
      await tap(1148,138);
      await shot('pdf-menu');
      await esc();
      await tap(742,135);
      await page.waitForTimeout(280);
      await tap(905,135);
      await page.waitForTimeout(540);
      await pick('原始数据');
      await verifyAttachment(ctx);
      if(await page.locator('.tool-tab').count()!==2)throw Error('Binary download replaced the PDF');
      await shot('raw');
    },
  },
  conflictSnapshot: story('整理附件', async({page, shot, click, pick, tap})=>{
    await click('.session-file');
    await page.waitForTimeout(420);
    await tap(811,212);
    await page.waitForTimeout(320);
    await page.keyboard.press('Meta+a');
    await page.keyboard.insertText('保留修改');
    await pick('当前文件');
    await shot('conflict-snapshot');
  }),
  lookup: {
    seed: async (ctx) => {
      await prepareStory(ctx, '检索退款');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, tap, checkout }) => {
      await checkout();
      await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
      await shot('lookup-original');
      await click('.file-find-trigger');
      await page.keyboard.insertText('退款');
      await shot('lookup-find');
      await page.keyboard.press('Shift+Enter');
      await shot('lookup-last');
      await page.keyboard.press('Enter');
      await shot('lookup-first');
      await page.keyboard.press('Meta+a');
      await page.keyboard.insertText('50');
      await shot('lookup-middle');
      await page.keyboard.press('Meta+a');
      await page.keyboard.insertText('退款');
      await tap(781, 210);
      await shot('lookup-source');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Meta+f');
      await page.keyboard.press('Meta+a');
      await page.keyboard.insertText('回单');
      await page.keyboard.press('Enter');
      await page.keyboard.press('Escape');
      await tap(400,762);
      await page.keyboard.press('Meta+f');
      await shot('lookup-chat-find');
    },
  },
  shift: story('检索退款',async({page,shot,tap,click})=>{
    await page.locator('.session-scroll').getByText('查看文档',{exact:true}).last().click();
    await page.waitForTimeout(560);
    await tap(781,211);
    await shot('review-source');
    await page.mouse.move(774,301);
    await page.mouse.down();
    await page.mouse.move(800,301,{steps:7});
    await page.mouse.up();
    await page.mouse.click(789,300,{button:'right'});
    await shot('review-source-menu');
    await click('.file-context-menu button');
    await page.locator('.markdown-review-dialog textarea').fill('请附票据');
    await click('.markdown-review-dialog footer button');
    await shot('review-source-note');
    await tap(812,213);
    await page.waitForTimeout(310);
    await tap(836,260);
    await page.keyboard.press('Meta+ArrowLeft');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(960);
    await shot('review-shifted');
    await click('.file-notes');
    await shot('review-shifted-list');
    await click('.markdown-review-dialog footer button');
    await shot('review-shifted-draft');
  }),
  annotate: {
    seed: async (ctx) => {
      await prepareStory(ctx, '检索退款');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, checkout }) => {
      await checkout();
      await page.locator('.session-scroll').getByText('查看文档', { exact: true }).last().click();
      await shot('lookup-original');
      await page.mouse.move(746, 276);
      await page.mouse.down();
      await page.mouse.move(838, 276, { steps: 11 });
      await page.mouse.up();
      await shot('review-selection');
      await page.mouse.click(796, 273, { button: 'right' });
      await shot('review-menu');
      await click('.file-context-menu button');
      await page.locator('.markdown-review-dialog textarea').fill('这里增加核对日期');
      await shot('review-edit');
      await click('.markdown-review-dialog footer button');
      await shot('review-saved');
      await click('.file-notes');
      await shot('review-list');
      await click('.markdown-review-list section button:last-of-type');
      await shot('review-undo');
      await click('.markdown-review-list p button');
      await click('.markdown-review-dialog footer button');
      await shot('review-composer');
    },
  },
  webFile: {
    seed: async (ctx) => {
      await prepareStory(ctx, '预览文档');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, checkout }) => {
      await checkout();
      await shot('html-links');
      await page.locator('.session-scroll').getByText('查看文件', { exact: true }).last().click();
      await page.waitForTimeout(1350);
      await shot('html-view');
      await page.locator('.session-scroll').getByText('源码', { exact: true }).last().click();
      await shot('html-source');
      await page.locator('.session-scroll').getByText('图章', { exact: true }).last().click();
      await shot('html-image');
      await page.locator('.session-scroll').getByText('备注',{exact:true}).last().click();
      await shot('html-note');
      const composer=page.locator('.session-compose textarea').first();
      await composer.fill('更新文档');
      await composer.press('Enter');
      await page.locator('.session-scroll').getByText('文件已更新。',{exact:true}).last().waitFor();
      await page.waitForTimeout(680);
      await shot('html-updated');
      await page.mouse.move(870,137);
      await page.mouse.wheel(-344,0);
      await page.waitForFunction(()=>document.querySelector('.session-tool-tabs').scrollLeft===0);
      await shot('html-strip');
      await page.mouse.click(777,137);
      await page.waitForTimeout(720);
      await shot('html-refresh');
      await page.mouse.click(1148,138);
      await shot('html-actions');
    },
  },
  path: {
    seed: async (ctx) => {
      await prepareStory(ctx, '检查引用');
    },
    env: { CALA_DESKTOP_BENCH: '1' },
    run: async ({ page, shot, click, checkout }) => {
      await checkout();
      await page.waitForTimeout(650);
      await shot('path-preview');
      await page.locator('.session-scroll').getByText('src/note.rs:3:5', { exact: true }).last().click();
      await shot('path-line');
      await page.locator('.session-scroll').getByText('退款 记录.md', { exact: true }).last().click();
      await shot('path-space');
    },
  },

  image: story('生成图标', async ({ shot, click, page }) => {
    await shot('gen-failed');
    await click('.generation-footer button');
    await page.waitForTimeout(1410);
    await shot('gen-retried');
    await click('.generated-image[data-state=ready] button');
    await shot('gen-zoom');
  }),
  diagram: story('画出流程', async ({ shot, click, page }) => {
    await page.waitForTimeout(1550);
    await shot('mermaid');
    await click('.diagram-trigger');
    await shot('mermaid-modal');
    await click('[aria-label="放大图片"]');
    await shot('mermaid-in');
  }),
  longLog: story('检查长日志', async ({page,shot})=>{
    await shot('log-closed');
    await page.locator('.chat-duration').last().click();
    const step=page.locator('.turn-process details.activity-step').last();
    await step.locator('summary').first().click();
    await step.locator('pre').first().waitFor();
    await shot('log-first');
    await page.mouse.move(1133,588);
    await page.mouse.wheel(0,688);
    await shot('log-next');
    await step.locator('summary').first().click();
    await shot('log-folded');
  }),
  process: story('检查退款并修复', async ({ shot, click, page }) => {
    await shot('process');
    await page.locator('.chat-duration').last().click();
    await shot('activity');
    await click('.turn-process details.activity-step:nth-of-type(1)>summary');
    await shot('activity-step');
    await click('.turn-process details.activity-step:nth-of-type(1)>summary');
    await click('.turn-process details.activity-step:has(.diff-file)>summary');
    await shot('activity-diff');
    await click('.turn-process .diff-file>summary');
    await shot('activity-patch');
    await page.mouse.move(1136, 589);
    await page.mouse.wheel(0, 540);
    await shot('activity-scroll');
    await click('.session-expand');
    await shot('activity-full');
    await click('.session-diffs button[aria-label="展开对比"]');
    await page.waitForTimeout(525);
    await shot('activity-tab');
    const file=page.locator('.session-patch').first();
    await page.mouse.click(764,237);
    await shot('activity-fold');
    await page.mouse.click(764,237);
    await file.waitFor();
    await shot('activity-unfold');
  }),
  code: story('整理返回值', async ({ shot, click }) => {
    await shot('return-value');
    await click('.session-expand');
    await shot('return-wide');
  }),
  plan: story('核对执行计划', async ({ shot, tap }) => {
    await shot('story-plan');
    await tap(1064, 557);
    await shot('story-plan-open');
    await tap(1070, 552);
    await shot('story-plan-read');
  }),
  timeline: story('详细核对计划', async ({ shot, page }) => {
    await shot('plan-timeline');
    await page.locator('.chat-duration').last().click();
    await shot('plan-details');
  }),
  processBrowser: story('浏览测试页面', async ({ shot, page }) => {
    await shot('browser-status');
    await page.locator('.chat-duration').last().click();
    await shot('browser-result');
  }),
  raceSheet: {
    env: { EMPTY: '1' },
    seed: require('./race-test.cjs').seedTwenty,
    run: async ({ page, shot, tap }) => {
      const cells = page.locator('button.race-cell:not(.race-more)');
      await cells.nth(19).click();
      await page.locator('.entry-pin').first().waitFor();
      await page.locator('.race-mode [role=tab]').nth(1).click();
      const tabs = page.locator('.entry-switch [role=tab]');
      const grid = page.locator('.entry-grid');
      const sheet = page.locator('.entry-sheet');
      const field = sheet.locator('input');
      const selected = i => page.waitForFunction(i =>
        document.querySelectorAll('.entry-switch [role=tab]')[i]?.getAttribute('aria-selected') === 'true', i);
      await grid.waitFor();
      await selected(19);
      await shot('race-tabs-end');
      await grid.click();
      await field.waitFor();
      // Match the GPUI capture after 950 ms, past both transient scrollbars.
      await page.waitForTimeout(300);
      await shot('race-sheet');
      await page.keyboard.press('Escape');
      await sheet.waitFor({state:'hidden'});
      await tabs.nth(19).focus();
      await page.keyboard.press('ArrowRight');
      await selected(19);
      if (!(await tabs.nth(0).evaluate(e => document.activeElement===e))) throw Error('Focus did not wrap around');
      await page.keyboard.press('Enter');
      await selected(0);
      await shot('race-tabs-start', true);
      await page.keyboard.press('End');
      await page.keyboard.press('Space');
      await selected(19);
      await grid.click();
      await field.fill('fixture-worker');
      await page.waitForTimeout(300);
      await shot('race-sheet-query');
      await sheet.locator('.entry-list button').first().click();
      await selected(1);
      await shot('race-tabs-second');
    },
  },
  raceMotion: {
    env: { EMPTY: '1' },
    seed: require('./race-test.cjs').seedTwenty,
    run: async ({ page, shot, tap }) => {
      const cells = page.locator('button.race-cell:not(.race-more)');
      const bar = page.locator('.race-bar').first();
      await cells.nth(19).waitFor();
      await tap(410,269);
      await page.waitForTimeout(96);
      await tap(410,269);
      await cells.nth(19).waitFor();
      await shot('race-reversed',true);
      await tap(410,269);
      await page.waitForTimeout(95);
      await tap(410,269);
      await page.waitForTimeout(74);
      await tap(410,269);
      await page.locator('.race-panel .execution-task').nth(19).waitFor();
      await shot('race-reopened');
      await tap(410,269);
      await cells.nth(19).waitFor();
      await page.waitForTimeout(530);
      await cells.nth(19).hover();
      await shot('race-hover-last', true);
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await tap(410,269);
      await page.locator('.race-panel .execution-task').nth(19).waitFor();
      await shot('race-reduced-open', true);
      await tap(410,269);
      await cells.nth(19).waitFor();
      await shot('race-reduced-closed', true);
      await page.mouse.move(5,3);
      await bar.focus();
      await page.keyboard.press('Tab');
      await page.keyboard.press('Tab');
      if (!(await cells.nth(1).evaluate(e=>document.activeElement===e))) throw Error('Missing B focus');
      await shot('race-focus-second', true);
      await page.keyboard.press('Enter');
      const field = page.locator('.entry-search input').first();
      await field.waitFor();
      await field.focus();
      await page.keyboard.press('Tab');
      await page.keyboard.press('ArrowRight');
      const filter = page.locator('.entry-directory [role=tab]');
      if (!(await filter.nth(1).evaluate(e => document.activeElement===e && e.getAttribute('aria-selected')!=='true'))) throw Error('Arrow should move focus only');
      await page.keyboard.press('Enter');
      await page.waitForTimeout(210);
      if ((await filter.nth(1).getAttribute('aria-selected')) !== 'true') throw Error('Missing attention filter');
      await shot('race-needs', true);
      await page.keyboard.press('End');
      await page.keyboard.press('Space');
      await page.waitForTimeout(210);
      if ((await filter.nth(2).getAttribute('aria-selected')) !== 'true') throw Error('Missing completed filter');
      await shot('race-done', true);
      await field.fill('fixture-worker');
      await page.keyboard.press('Escape');
      await field.waitFor({state:'hidden'});
    },
  },
  raceDirect:{
    env:{EMPTY:'1'},
    seed:require('./race-test.cjs').seedTwenty,
    run:async ({page,shot})=>{
      await page.emulateMedia({ reducedMotion: 'reduce' });
      const last=page.locator('button.race-cell:not(.race-more)').nth(19);
      await last.hover();
      await page.waitForTimeout(370);
      await last.click();
      await page.locator('.entry-search input').first().waitFor();
      await shot('race-direct');
    }
  },
  raceGrid: {
    env: { EMPTY: '1' },
    seed: require('./race-test.cjs').seedTwenty,
    run: async ({ page, shot, ctx }) => {
      const cells = page.locator('button.race-cell:not(.race-more)');
      await cells.nth(19).waitFor();
      await cells.nth(2).hover();
      await shot('race-many', true);
      await page.locator('.race-bar').first().click();
      const entries = page.locator('.race-panel .execution-tasks').first();
      await entries.locator('.execution-task').nth(19).waitFor();
      await page.waitForTimeout(410);
      await shot('race-roster');
      const box = await entries.boundingBox();
      await page.mouse.move(box.x + 75, box.y + 212);
      await page.mouse.wheel(0, 2900);
      await page.waitForFunction(() => {
        const pane = document.querySelector('.race-panel .execution-tasks');
        return pane && pane.scrollTop > 0 && pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 1;
      }, null, { timeout: 3700 });
      await shot('race-last');
      await page.mouse.move(399,526);
      await page.mouse.wheel(0,43*86);
      await shot('race-chained');
      await require('./race-test.cjs').addProject(ctx);
      await page.locator('.project-name').filter({hasText:'Elsewhere'}).first().waitFor();
      await page.locator('.race-bar').first().click();
      await page.waitForTimeout(720);
      await cells.nth(19).click();
      const field = page.locator('.entry-search input').first();
      await field.waitFor();
      await shot('race-twenty');
      await field.fill('fixture-worker');
      await shot('race-filter');
    },
  },
  racePending: { command: ['race-test.cjs', 'electron'] },
  raceHistory: {
    run: async ({ page, click, shot }) => {
      await click('.race-bar');
      const stop = page.locator('.race-panel .race-stop:enabled');
      await stop.first().click();
      await shot('race-stop-one',false,1500);
      await stop.first().click();
      await shot('race-stop-two',false,1480);
      await page.locator('.race-panel .execution-task').nth(2).locator('.race-choose:enabled').click();
      await page.waitForTimeout(2020);
      if (await page.locator('.session-page').first().isVisible())
        throw Error('Choosing a winner on the board should stay on the board');
      await page.locator('[data-stage=SHIPPED] .race-result').first().waitFor();
      await page.waitForTimeout(980);
      await shot('race-winner');
      await click('.race-bar');
      await page.waitForTimeout(480);
      await shot('race-history');
      await click('.race-bar');
      await page.waitForTimeout(540);
      await click('[data-stage=SHIPPED] .race-round .board-task-link');
      await page.locator('.session-page').first().waitFor();
      await shot('race-adopted');
    },
  },
  race: {
    run: async ({ page, click, tap, shot }) => {
      await click('.race-bar');
      await shot('race-open');
      await page.locator('.race-panel .board-task-link').nth(2).click();
      await page.locator('.entry-pin').first().waitFor();
      await shot('race-compare');
      await tap(408, 378);
      await shot('race-running');
      await tap(1383, 95);
      await shot('race-chat');
      await tap(1320,135);
      await page.locator('.entry-pin').first().waitFor();
      await tap(399,432);
      await page.waitForTimeout(520);
      const drafts=page.locator('.session-compose textarea');
      await drafts.nth(0).fill('左侧草稿');
      await page.waitForTimeout(510);
      await drafts.nth(1).fill('右栏测试');
      await shot('race-drafts');
      await drafts.nth(1).press('Enter');
      await page.locator('.session-scroll').last().getByText('右栏测试',{exact:true}).waitFor();
      await page.locator('.session-scroll').last().getByText('Fixture completed',{exact:true}).first().waitFor();
      await shot('race-sent');
      if(await drafts.first().inputValue()!=='左侧草稿')throw Error('Lost A draft');
    },
  },
  remote: { env: { REFERENCE: '1' }, command: ['remote-test.cjs','receipt','retry'] },
  mesh: { env: { REFERENCE: '1' }, command: ['remote-test.cjs','mesh'] },
  host: { command: ['host-test.cjs','electron'] },
  connectionPicker:{command:['connection-test.cjs','electron-picker']},
  visualTrace:{
    run:async ({page,shot,checkout,tap})=>{
      await checkout();
      const field=page.locator('.session-compose textarea').first();
      const send=async(text)=>{
        await field.fill(text);
        await field.press('Enter');
      };
      await send('切换网络，看看任务怎么发送');
      await page.locator('.session-visual iframe').first().waitFor();
      await shot('visual');
      await page.keyboard.press('Meta+f');
      await page.waitForTimeout(280);
      await page.keyboard.insertText('直连');
      await shot('visual-find');
      await page.keyboard.press('Escape');
      await page.waitForTimeout(290);
      await page.keyboard.press('Meta+k');
      await page.waitForTimeout(290);
      await page.keyboard.press('Escape');
      await page.waitForTimeout(290);
      await send('fixture-race-images');
      await page.getByText('99',{exact:true}).last().waitFor();
      await shot('visual-after',false,1130);
      await page.keyboard.press('Meta+f');
      await page.waitForTimeout(270);
      await page.keyboard.press('Meta+a');
      await page.keyboard.insertText('直连');
      await page.waitForTimeout(310);
      await page.keyboard.press('Enter');
      await shot('visual-back',false,1500);
    }
  },
  readingLinks:story('fixture-doc-links',async ({page,shot})=>{
      const doc=page.locator('.session-scroll').getByText('查看文档',{exact:true}).last();
      await doc.waitFor();
      await shot('link-answer');
      await doc.click();
      const code=page.locator('.tool-document-scroll').getByText('查看代码',{exact:true}).last();
      await code.waitFor();
      await shot('link-guide');
      await code.click();
      await page.locator('.cm-line').filter({hasText:'let count'}).first().waitFor();
      await shot('link-code');
    }),
  connection: { command: ['connection-test.cjs', 'electron'] },
  hover: { env: { REFERENCE: '1' }, command: ['reading-test.cjs', 'hover'] },
};
function all(args) {
  const names = args.length ? args : Object.keys(cases);
  const dir = path.resolve(process.env.CALA_TEST_OUTPUT || '.cala/qa/acceptance');
  const logs = path.join(dir, 'logs');
  fs.mkdirSync(logs, { recursive: true });
  const file = path.join(dir, 'references.json');
  const { baseline } = require('./baseline.cjs');
  const source = baseline();
  const results = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
  let errors = 0;
  for (const [i, name] of names.entries()) {
    if (!Object.hasOwn(cases, name)) throw Error('Unknown group ' + name);
    const log = path.join(logs, 'reference-' + name + '.log');
    const old = results[name];
    const setupError = old && !old.ok && fs.existsSync(log) &&
      /Error: topics\/start .*failed to read [^\n]*worktrees\/[^\n]*\/commondir:/.test(fs.readFileSync(log,'utf8'));
    const f = fs.openSync(log, 'w', 0o600);
    const env = { ...process.env, PROFILE: process.env.PROFILE || 'release', CALA_TEST_OUTPUT: dir };
    for (const key of [
      'SETUP',
      'EMPTY',
      'THEME',
      'TURNS',
      'CALA_DESKTOP_BENCH',
      'CALA_TEST_DESKTOP_TIERS',
      'REFERENCE',
    ])
      delete env[key];
    Object.assign(env, cases[name].env);
    const started = new Date();
    const [script, ...argsForScript] = cases[name].command || [__filename, '--run', name];
    const step = spawnSync(process.execPath, [path.resolve(__dirname, script), ...argsForScript], {
      env,
      stdio: ['ignore', f, f],
    });
    fs.closeSync(f);
    const ok = step.status === 0;
    const lines = fs.readFileSync(path.join(logs, 'reference-' + name + '.log'), 'utf8').split('\n');
    const overlay = [...new Set(lines.filter(s=>s.startsWith('scrollbars overlay=')).map(s=>s.startsWith('scrollbars overlay=true')))];
    const screens = lines.flatMap((s) => s.match(/^captured ([a-zA-Z0-9-]+)$/)?.slice(1) || []);
    const record = { started: started.toISOString(), ok, source, screens, overlay };
    const retries = lines.filter(line=>line==='RETRY fixture git-worktree-commondir').length;
    if (retries) record.seedRetries=retries;
    if (old) record.previous = [...(old.previous || []), {started: old.started, ok: old.ok, seedRetries:old.seedRetries,
      ...(setupError ? {failure: 'git-worktree-commondir'} : {})}];
    results[name] = record;
    fs.writeFileSync(file, JSON.stringify(results, null, 2) + '\n');
    console.log('[' + (i + 1) + '/' + names.length + ']', ok ? 'PASS' : 'FAIL', name, screens.length);
    if (!ok) errors++;
    if (step.signal) throw Error('Interrupted ' + name);
  }
  require('node:assert/strict').deepEqual(baseline(), source, 'Electron baseline changed during capture');
  if (errors) process.exitCode = 1;
}
if (process.argv[2] === '--run')
  capture(cases[process.argv[3]]).catch((e) => {
    console.error(e);
    process.exitCode = 1;
  });
else if (process.argv[2] === '--list') console.log(Object.keys(cases).join('\n'));
else all(process.argv.slice(2));
