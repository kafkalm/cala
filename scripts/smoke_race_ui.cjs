// Exercise live Race cards with an isolated Core and the paired iOS bundle.
const { chromium, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
const { spawn } = require('node:child_process');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { randomUUID } = require('node:crypto');
const root = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-race-ui-'));
const token = randomUUID();
const pi = path.join(dir, 'pi');
fs.symlinkSync(path.join(root, 'scripts/fixtures/other_agent.py'), pi);
const agy = path.join(dir, 'agy');
fs.symlinkSync(path.join(root, 'scripts/fixtures/other_agent.py'), agy);
const core = spawn(path.join(root, 'target/debug/cala-core'), [], {
  cwd: root,
  env: {
    ...process.env,
    CALA_LISTEN: '127.0.0.1:0',
    CALA_DATA_DIR: path.join(dir, 'core'),
    CALA_TOKEN: token,
    CALA_PI_BIN: pi,
    CALA_AGY_BIN: agy,
    CALA_CODEX_BIN: path.join(root, 'scripts/fixtures/codex.py'),
    CALA_CLAUDE_BIN: path.join(root, 'scripts/fixtures/other_agent.py'),
  },
  stdio: ['ignore', 'ignore', 'pipe'],
});
let base, browser, phone;
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const shot = async (target, name) => target.screenshot({path: path.join(dir, name+'.png'), scale: 'css', timeout: 3000});

async function api(route, body, method = body ? 'POST' : 'GET') {
  const response = await fetch(base+'/v1/'+route, {
    method,
    headers: {Authorization:'Bearer '+token, 'Content-Type':'application/json'},
    body: JSON.stringify(body),
  });
  if (!response.ok) throw Error(await response.text());
  return response.json();
}

async function openWorkspace(page, theme) {
  page.setDefaultTimeout(10000);
  await page.evaluate(theme => {
    localStorage.setItem('cala.workspace.locale','zh-CN');
    localStorage.setItem('cala.workspace.theme',theme);
  }, theme);
  await page.reload();
  await page.locator('.space-workspace').waitFor();
  if (!await page.locator('.cala-mobile-create').count()) {
    await page.getByText('项目', {exact:true}).last().click();
    await page.locator('.mobile-project').first().click();
  }
  await page.locator('.mobile-stages button[data-stage="HITL"]').click();
}

async function connect() {
  const lines = require('node:readline').createInterface({input: core.stderr});
  for await (const line of lines) {
    const address = line.match(/listening on (\S+)/);
    if (address) {base = 'http://'+address[1]; break;}
  }
  assert.ok(base, 'Core failed to start');
  browser = await chromium.launch({channel:'chrome'});
  phone = await browser.newPage({...devices['iPhone 13'], deviceScaleFactor:1});
  const invite = await api('pairing/invites', {local_url:base});
  await require('./fixtures/ios.cjs').openIOS(phone, base);
  await phone.locator('.intro-connect').tap();
  await phone.locator('form input').fill(JSON.stringify(invite.qr_payload));
  await phone.locator('.space-workspace').waitFor();
  await openWorkspace(phone, 'dark');
}

async function start(count, prompt, title, kind='individual') {
  const choices = ['ask_for_approval','approve_for_me'].flatMap(permission_mode =>
    ['fixture-lead','fixture-worker',null].map(model => ({agent:'codex',model,permission_mode})));
  const contestants = Array.from({length:count}, (_,i) => ({
    agent:choices[i%choices.length],
    worker:kind==='team'?choices[Math.floor(i/choices.length)]:undefined,
  }));
  const {topic} = await api('topics/start', {
    project_id:'inspiration', title, prompt, race:{kind, contestants},
  });
  return page => page.locator('[id^="topic-"][id*="'+topic.id+'"] .execution-card');
}

async function soloSelection() {
  async function submit(page, prompt) {
    const form=page.locator('.topic-create-dialog');
    await form.locator('textarea').first().fill(prompt);
    await form.locator('.solo-agent .combined-agent-trigger').click();
    const picker=page.locator('.combined-agent-panel');
    await picker.locator('.agent-provider-tabs [aria-label=Antigravity]').click();
    await picker.locator('[data-permission=approve_for_me]').click();
    await page.keyboard.press('Escape');
    await picker.waitFor({state:'hidden'});
    await form.locator('button[type=submit]').click();
    await page.locator('.session-page').waitFor();
    const task=(await api('snapshot')).tasks.find(t=>t.title===prompt);
    assert.equal(task.session.agent,'agy');
    assert.equal(task.session.permission_mode,'approve_for_me');
    await page.locator('.session-page').getByText('Completed fixture',{exact:true}).first().waitFor();
  }
  await phone.locator('.cala-mobile-create').tap();
  await submit(phone,'新建普通话题');
  await phone.locator('.session-page .session-back').first().tap();
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await phone.locator('.execution-add').first().tap();
  await submit(phone,'追加普通会话');
  console.log('PASS solo Topic and session use selected Antigravity and permissions');
}

async function checkAdoptionPalette(container) {
  const colors = await container.locator('.race-choose:enabled').first().evaluate(button => {
    const read = node => [getComputedStyle(node).backgroundColor, getComputedStyle(node).color];
    const primary = document.createElement('button');
    primary.className = 'settings-primary';
    button.closest('.workspace-app').append(primary);
    const expected = read(primary);
    primary.remove();
    return {actual:read(button), expected};
  });
  assert.deepEqual(colors.actual, colors.expected);
}

async function mixedProgress() {
  const card = await start(3,'优化新建项目弹窗的按钮配色和间距。','新建项目弹窗');
  await phone.locator('.mobile-stages button[data-stage=EXECUTING]').tap();
  await card(phone).locator('.race-count').filter({hasText:'1/3'}).waitFor();
  await card(phone).locator('.execution-task-preview').filter({hasText:'正在检查深色模式下的对比度'}).waitFor();
  const choose = card(phone).locator('.race-choose:disabled');
  await choose.waitFor();
  assert.ok(await choose.evaluate(button => {
    const row = button.closest('.execution-task-head');
    const title = row.querySelector('.execution-task-title').getBoundingClientRect();
    const preview = row.querySelector('.execution-task-preview').getBoundingClientRect();
    const rect = button.getBoundingClientRect();
    return rect.bottom <= preview.top && Math.abs(rect.y + rect.height/2 - title.y - title.height/2) <= 1;
  }));
  const form = phone.locator('.topic-create-dialog');
  const createStyle = () => form.locator('button[type=submit]:enabled').evaluate(button => {
    const style = getComputedStyle(button);
    return [style.color,style.backgroundColor,style.height,style.width,style.borderRadius];
  });
  await phone.locator('.cala-mobile-create').click();
  await form.locator('textarea').fill('整理设计记录');
  const topicStyle = await createStyle();
  await form.locator('.sheet-dismiss').click();
  await form.waitFor({state:'hidden'});
  await card(phone).locator('.execution-add').click();
  await form.locator('textarea').fill('整理设计记录');
  assert.equal(await form.locator('.topic-switch').count(),0);
  assert.deepEqual(await createStyle(),topicStyle);
  await form.locator('button[type=submit]').click();
  await phone.locator('.session-page .session-back').first().click();
  await card(phone).locator('.execution-task-name').filter({hasText:'整理设计记录'}).waitFor();
  await card(phone).locator('.race-choose:disabled').waitFor();
  console.log('PASS new session during a live race, separate from its entries');
}

async function comparison() {
  const prompt='设置页的模型连接怎么分组？先给我看设计稿。';
  const card=await start(3,prompt,'设置页改版');
  await card(phone).locator('.race-count').filter({hasText:'3/3'}).waitFor();
  await checkAdoptionPalette(card(phone));
  await card(phone).locator('.execution-task-link').first().tap();
  await phone.locator('.entry-switch [role=tab]').nth(1).tap();
  await phone.locator('.session-page .race-choose').filter({hasText:'采用 B'}).waitFor();
  await checkAdoptionPalette(phone.locator('.race-session-action'));
  await shot(phone,'compare-chat');
  await phone.locator('.mobile-compare').tap();
  await phone.locator('.comparison-entry h3').nth(1).waitFor();
  await checkAdoptionPalette(phone.locator('.race-compare'));
  await phone.evaluate(()=>Promise.all(document.getAnimations().filter(a=>a.effect?.getTiming().iterations!==Infinity).map(a=>a.finished.catch(()=>{}))));
  await shot(phone,'compare-stack');
  await phone.locator('.entry-switch [role=tab]').nth(2).tap();
  assert.deepEqual(await phone.locator('.comparison-entry').evaluateAll(nodes=>nodes.map(n=>n.dataset.entry)),['A','C']);
  await phone.locator('.comparison-entry .race-choose').nth(1).tap();
  await phone.locator('.race-compare').waitFor({state:'hidden'});
  await phone.locator('.session-page h1 .race-entry-label').filter({hasText:'C'}).waitFor();
  await phone.locator('.session-page .session-back').first().tap();
  const large=await start(20,prompt,'模型连接的多种方案','team');
  await large(phone).locator('.race-count').filter({hasText:'20/20'}).waitFor({timeout:30000});
  await large(phone).locator('.race-cell').nth(1).tap();
  await phone.locator('.entry-grid').tap();
  await phone.locator('.entry-list button').nth(19).tap();
  await phone.locator('.session-page .race-choose').filter({hasText:'采用 T'}).waitFor();
  await phone.locator('.mobile-compare').tap();
  await phone.locator('.comparison-entry h3').nth(1).waitFor();
  await phone.locator('.comparison-entry .race-choose').nth(1).tap();
  await phone.locator('.session-page h1 .race-entry-label').filter({hasText:'T'}).waitFor();
  await phone.locator('.session-page').getByText('采用这个方案，按原要求继续。已完成的部分无需重复。',{exact:true}).waitFor();
  await phone.locator('.session-page .session-back').first().tap();
  console.log('PASS iOS stacked comparison, switching and adoption for 3 and 20 entries');
}

async function attention() {
  const title = '优化下主按钮配色、字体大小。';
  if (process.argv.includes('--cli')) {
    const {topic,task} = await api('topics/start', {project_id:'inspiration', title, prompt:'fixture-topic-race', agent:'codex'});
    for (let i=0; i<150 && (await api('tasks/'+task.id)).status==='running'; i++) await pause(100);
    assert.equal((await api('tasks/'+task.id+'/result')).summary,'collaboration verified');
    // Reading the originating task leaves the Race decision as the only alert.
    const source = (await api('workspace/spaces/personal/snapshot')).tasks.find(row => row.id === task.id);
    assert.ok(source.unread_event);
    await api('tasks/read', {[task.id]: source.unread_event});
    const card=phone.locator('[id^="topic-"][id*="'+topic.id+'"] .execution-card');
    await card.locator('.race-bar').filter({hasText:'2/2'}).waitFor();
    await shot(card,'cli-mobile');
    console.log('PASS cross-agent race from a normal session on iOS');
  } else await start(3, title, title);
  const tab = phone.locator('.mobile-tabs [data-tab=attention]');
  await tab.locator('b').filter({hasText:/^1$/}).waitFor();
  await tab.tap();
  // iOS labels an existing Topic's race with its assignment.
  const label = process.argv.includes('--cli') ? 'Draft two alternatives' : title;
  const item = phone.locator('.mobile-request').filter({hasText:label});
  await item.getByText('待选方案').waitFor();
  await shot(item, 'mobile-decision');
  await item.click();
  await phone.locator('.comparison-entry .race-choose:enabled').nth(1).waitFor();
  await phone.locator('.comparison-entry .race-choose').first().tap();
  await phone.locator('.race-compare').waitFor({state:'hidden'});
  await phone.locator('.session-page .session-back').first().tap();
  await tab.waitFor();
  await tab.locator('b').waitFor({state:'hidden'});
  console.log('PASS one global decision, direct comparison and removal after adoption on iOS');
}

async function forkTurn() {
  const {topic,task}=await api('topics/start',{project_id:'inspiration',title:'检索优化',prompt:'fixture-long-handoff',agent:'codex'});
  const path='tasks/'+task.id;
  async function completed(){
    for(let i=0;i<150;i++){
      const row=await api(path);
      if(row.status==='completed')return row.completed_event;
      await pause(100);
    }
    throw Error('Source turn timed out');
  }
  const first=await completed();
  await api(path+'/reply',{prompt:'只在后续讨论中出现'});
  assert.notEqual(await completed(),first);
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await phone.getByText('Fixture completed',{exact:true}).first().tap();
  const form=phone.locator('.topic-create-dialog');
  const fork=phone.locator('.chat-assistant .message-actions').getByRole('button',{name:'Fork',exact:true});
  await fork.nth(1).waitFor();
  assert.equal(await fork.count(),2);
  assert.equal(await phone.locator('.chat-user button[aria-label=Fork]').count(),0);
  await fork.first().scrollIntoViewIfNeeded();
  await shot(phone,'turn-ios');
  await fork.first().tap();
  await form.locator('.fork-source button').getByText('Research complete').waitFor();
  const input=form.locator('textarea').first();
  const prompt='检查查询结果';
  await input.fill(prompt);
  await form.locator('.sheet-dismiss').tap();
  await fork.last().tap();
  await form.locator('.fork-source button').getByText('Fixture completed').waitFor();
  assert.equal(await input.inputValue(),'');
  await form.locator('.sheet-dismiss').tap();
  await fork.first().tap();
  await form.locator('.fork-source button').getByText('Research complete').waitFor();
  assert.equal(await input.inputValue(),prompt);
  await pause(350);
  await shot(phone,'turn-form-ios');
  await form.locator('button[type=submit]').tap();
  const history=phone.locator('.session-scroll .fork-history').first();
  await history.locator('summary').tap();
  await history.getByText('Research complete',{exact:true}).waitFor();
  assert.doesNotMatch(await history.innerText(),/只在后续讨论中出现/);
  const child=(await api('snapshot')).tasks.find(row=>row.topic_id===topic.id&&row.prompt===prompt);
  assert.equal(child.fork_from,task.id);
  assert.equal(child.fork_at,first);
  console.log('PASS turn fork, bounded history and separate drafts');
}

async function forkSessions() {
  const running=await api('topics/start',{project_id:'inspiration',title:'工作中的会话',prompt:'hold',agent:'codex'});
  const active=p=>p.locator('[id^="topic-"][id*="'+running.topic.id+'"] .execution-task[data-state=working]');
  await phone.locator('.mobile-stages button[data-stage=EXECUTING]').tap();
  await active(phone).locator('.session-git-more').tap();
  const fork=phone.getByRole('menuitem',{name:'Fork',exact:true});
  await fork.waitFor();
  assert.ok(await fork.isDisabled());
  assert.ok(await fork.evaluate(el=>Number(getComputedStyle(el).opacity)<.6));
  assert.equal(await phone.getByRole('menuitem',{name:'查看 Topic 改动'}).count(),0);
  await pause(200);
  await shot(phone,'working-mobile');
  await phone.keyboard.press('Escape');
  await fork.waitFor({state:'hidden'});
  await api('tasks/'+running.task.id+'/interrupt',{});
  console.log('PASS disabled Fork in the working Session menu');
  const title='调研搜索索引 · 中文匹配和长内容检索在两个工作区的表现';
  const {topic,task}=await api('topics/start',{project_id:'inspiration',title,prompt:'fixture-long-handoff',agent:'codex'});
  const card=p=>p.locator('[id^="topic-"][id*="'+topic.id+'"] .execution-card');
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await card(phone).locator('.execution-task[data-state=done]').first().waitFor();
  fs.writeFileSync(path.join((await api('tasks/'+task.id)).worktree,'topic.txt'),'shared checkout');

  {
    const form=phone.locator('.topic-create-dialog');
    await card(phone).locator('.topic-more').tap();
    await phone.getByRole('menuitem',{name:'查看 Topic 改动'}).click();
    const changes=phone.locator('.git-changes');
    await changes.locator('.change-file[title="topic.txt"]').click();
    await changes.locator('.full-diff').getByText(/shared checkout/).first().waitFor();
    await changes.locator('.sheet-dismiss').click();
    await changes.waitFor({state:'hidden'});
    await card(phone).locator('.session-git-more').first().tap();
    await phone.getByRole('menuitem',{name:'Fork',exact:true}).waitFor();
    assert.equal(await phone.getByRole('menuitem',{name:/查看.*改动/}).count(),0);
    await phone.getByRole('menuitem',{name:'Fork',exact:true}).click();
    const source=form.locator('.fork-source button');
    await source.getByText(title,{exact:true}).waitFor();
    await source.click();
    await phone.getByRole('menuitemradio',{name:'空白会话',exact:true}).click();
    assert.equal(await source.innerText(),'');
    assert.equal(await form.getByRole('button',{name:'分叉自',exact:true}).count(),1);
    await source.click();
    await phone.getByRole('menuitemradio',{name:title,exact:true}).click();
    await source.getByText(title,{exact:true}).waitFor();
    assert.equal(await form.locator('textarea').first().inputValue(),'');
    await form.locator('.mobile-disclosure > summary').tap();
    const toggle=form.locator('.topic-switch');
    await toggle.click();
    await form.locator('.branch-prompt').first().fill('对比前缀索引');
    await form.locator('.branch-prompt').last().fill('验证全文索引');
    for(const [i,name] of ['Claude','Pi'].entries()){
      await form.locator('.combined-agent-trigger').nth(i).click();
      await phone.locator('.agent-provider-tabs [aria-label='+name+']').click();
      await phone.keyboard.press('Escape');
      await phone.locator('.combined-agent-panel').waitFor({state:'hidden'});
    }
    await toggle.click();
    await toggle.click();
    assert.equal(await form.locator('.branch-prompt').last().inputValue(),'验证全文索引');
    await pause(350);
    await shot(phone,'fork-mobile');
    await form.locator('button[type=submit]').click();
    await form.waitFor({state:'hidden'});
  }
  await phone.locator('.mobile-stages button[data-stage=HITL]').tap();
  const round=card(phone).locator('.race-round');
  await round.locator('.race-count').filter({hasText:'2/2'}).waitFor();
  await phone.setViewportSize({width:320,height:700});
  await pause(220);
  await shot(phone,'fork-actions-narrow');
  await round.locator('.session-git-more').first().tap();
  await phone.getByRole('menuitem',{name:'查看工作区改动'}).click();
  const changes=phone.locator('.git-changes');
  await changes.locator('.session-changes header small').waitFor();
  assert.equal(await changes.locator('.change-file[title="topic.txt"]').count(),0);
  await changes.locator('.sheet-dismiss').click();
  await changes.waitFor({state:'hidden'});
  await phone.setViewportSize(devices['iPhone 13'].viewport);
  await round.locator('.execution-task-link').first().click();
  await phone.locator('.mobile-compare').tap();
  const compare=phone.locator('.race-compare');
  await compare.locator('.fork-review button:enabled').waitFor();
  await pause(350);
  await shot(phone,'fork-result-mobile');
  const history=compare.locator('.fork-history').first();
  await history.locator('summary').click();
  await history.getByText('Research complete',{exact:true}).first().waitFor();
  await compare.locator('.fork-review button').click();
  await compare.waitFor({state:'hidden'});
  await phone.locator('.session-scroll').getByText(/cala race get/).first().waitFor();
  const result=await api('tasks/'+task.id+'/result');
  assert.match(result.prompt,/cala race get/);
  console.log('PASS iOS fork, different agents, branch-only instructions, parent history and comparison');
}

async function check() {
  console.log('Screenshots',dir);
  await connect();
  if (process.argv.includes('--selection')) return soloSelection();
  if (process.argv.includes('--turn-fork')) return forkTurn();
  if (process.argv.includes('--fork')) return forkSessions();
  if (process.argv.includes('--progress')) return mixedProgress();
  if (process.argv.includes('--attention')) return attention();
  if (process.argv.includes('--compare')) return comparison();
  const card = await start(4,'PDF','修复 PDF 导出中文字体丢失');
  const round = card(phone);
  const bar = round.locator('.race-bar');
  await bar.filter({hasText:'4/4'}).waitFor();
  const raceId=(await api('snapshot')).topics.find(t=>t.title==='修复 PDF 导出中文字体丢失').races[0].roots[0];
  await api('tasks/'+raceId+'/reply',{prompt:'context sample',expected_idle:true});
  async function checkMetrics(target) {
    const rows=await target.locator('.execution-task-meta').evaluateAll(nodes=>nodes.map(el=>{
      const agent=el.closest('.execution-task').querySelector('.execution-task-name').getBoundingClientRect();
      const metrics=el.querySelector('.execution-metrics').getBoundingClientRect();
      return [metrics.y-agent.y,el.querySelectorAll('.execution-metrics>span').length];
    }));
    assert.deepEqual(rows.map(r=>r[1]),[2,1,1,1]);
    assert.ok(rows.every(([offset])=>Math.abs(offset-rows[0][0])<1));
  }
  await phone.emulateMedia({reducedMotion:'reduce'});
  const mobileBar = card(phone).locator('.race-bar');
  await mobileBar.tap();
  assert.equal(await card(phone).locator('.race-panel').evaluate(el=>el.getAnimations({subtree:true}).length),0);
  await card(phone).locator('.execution-metrics').first().locator('span').nth(1).waitFor();
  await checkMetrics(card(phone));
  await shot(card(phone),'metrics-mobile');
  await mobileBar.tap();
  await card(phone).locator('.race-cell').nth(1).tap();
  await phone.locator('.session-page h1 .race-entry-label').filter({hasText:'B'}).waitFor();
  assert.match(await phone.locator('.session-page h1').innerText(),/PDF/);
  await phone.locator('.session-page .race-choose').filter({hasText:'采用 B'}).tap();
  await phone.locator('.session-page .race-session-action').waitFor({state:'detached'});
  await shot(phone,'adopted');
  await phone.locator('.session-page .session-back').first().tap();
  await phone.emulateMedia({reducedMotion:'no-preference'});
  await phone.locator('.mobile-stages button[data-stage="SHIPPED"]').tap();
  const decided=round.locator('.race-round[data-decided]');
  await decided.locator('.race-result').filter({hasText:'B'}).waitFor();
  await decided.locator('.execution-task-link .execution-task-preview').waitFor();
  assert.equal(await decided.locator('.execution-task-link').count(),1);
  assert.match(await decided.locator('.session-agent').innerText(),/fixture-worker/);
  await decided.locator('.race-bar').click();
  await decided.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  assert.equal(await decided.locator('.execution-task-link').count(),4);
  await decided.locator('.execution-task-link').first().click();
  await phone.locator('.session-page').waitFor();
  assert.equal(await phone.locator('.session-page :is(.race-choose,.session-compose-wrap)').count(),0);
  await phone.locator('.session-page .session-back').first().click();
  console.log('PASS race metrics, reduced motion, adoption and read-only history');
  const many = await start(27,'Docs','整理发布说明','team');
  await phone.locator('.mobile-stages button[data-stage="HITL"]').tap();
  await many(phone).locator('.race-count').filter({hasText:'27/27'}).waitFor({timeout:30000});
  await phone.setViewportSize({width:320,height:620});
  const target=many(phone);
  const more=target.locator('.race-more');
  await more.waitFor();
  await pause(350);
  assert.equal(await more.textContent(),'+8');
  assert.equal(await target.locator('.race-grid').evaluate(el=>el.clientWidth>=el.scrollWidth),true);
  assert.equal(await target.locator('.race-cell').evaluateAll(cells=>cells.every(c=>c.clientWidth>=44&&c.clientHeight>=44)),true);
  await shot(target,'narrow');
  await more.click();
  assert.equal(await target.locator('.execution-task-link').count(),27);
  await target.locator('.race-bar').click();
  console.log('PASS 27 team configurations and 320px mobile touch targets');
  const race=(await api('snapshot')).topics.find(t=>t.title==='整理发布说明').races[0];
  await api('tasks/'+race.roots[26]+'/reply',{prompt:'fixture-managed-approval',expected_idle:true});
  const request=many(phone).locator('.race-alert').filter({hasText:'AA'});
  await request.waitFor();
  await api('tasks/'+race.roots[1]+'/reply',{prompt:'优化新建项目弹窗的按钮配色和间距。',expected_idle:true});
  const latest=many(phone).locator('.race-preview');
  await latest.filter({hasText:'正在检查深色模式下的对比度'}).waitFor();
  assert.equal(await latest.locator('.race-entry-label').innerText(),'B');
  assert.match(await many(phone).locator('.race-alert').innerText(),/AA/);
  await request.click();
  await phone.locator('.session-request button[data-decision=accept]').first().waitFor();
  console.log('PASS direct Worker approval for an entry beyond the visible grid');
}
check().catch(async e=>{
  console.error(e);
  process.exitCode=1;
  if(phone)await shot(phone,'error-phone').catch(()=>{});
}).finally(async()=>{
  await browser?.close();
  core.kill();
});
