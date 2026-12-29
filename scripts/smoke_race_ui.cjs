// Exercise live Race cards with an isolated Core, Electron and paired mobile Chrome.
const { chromium, _electron, devices } = require('../crates/cala-core/browser/node_modules/playwright-core');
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
let base, electron, browser, desktop, phone;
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
  if (page === desktop) {
    await page.getByText('灵感', {exact:true}).first().click();
  } else {
    if (!await page.locator('.cala-mobile-create').count()) {
      await page.getByText('项目', {exact:true}).last().click();
      await page.locator('.mobile-project').first().click();
    }
    await page.locator('.mobile-stages button[data-stage="HITL"]').click();
  }
}

async function connect() {
  const lines = require('node:readline').createInterface({input: core.stderr});
  for await (const line of lines) {
    const address = line.match(/listening on (\S+)/);
    if (address) {base = 'http://'+address[1]; break;}
  }
  assert.ok(base, 'Core failed to start');
  const profile = path.join(dir,'desktop');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile,'setup-complete-v1'),'');
  electron = await _electron.launch({
    executablePath: require('../desktop/node_modules/electron'),
    args:[path.join(root,'desktop'),'--user-data-dir='+profile],
    env:{...process.env, CALA_URL:base, CALA_TOKEN:token},
  });
  desktop = await electron.firstWindow();
  await desktop.waitForLoadState('domcontentloaded');
  await openWorkspace(desktop, process.argv.includes('--progress')?'dark':'light');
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
  return page => page.locator('[id="topic-'+topic.id+'"] .execution-card');
}

async function openAndBack(page, trigger) {
  await trigger.click();
  await page.locator('.session-page').waitFor();
  await page.locator('.session-page .session-back').first().click();
  await page.locator('.session-page').waitFor({state:'hidden'});
  if (page === desktop) await page.waitForFunction(el=>document.activeElement===el,await trigger.elementHandle());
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
  await desktop.locator('.board-new-topic').click();
  await submit(desktop,'新建普通话题');
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await phone.locator('.execution-add').first().tap();
  await submit(phone,'追加普通会话');
  console.log('PASS solo Topic and session use selected Antigravity and permissions');
}

async function mixedSessions() {
  await api('projects/inspiration/orchestrator',{agent:'codex',model:'fixture-lead'},'PUT');
  const {topic}=await api('topics/start',{project_id:'inspiration',title:'优化结算页',prompt:'定位加载瓶颈',agent:'codex'});
  const card=p=>p.locator('[id="topic-'+topic.id+'"] .execution-card');
  const dialog=p=>p.locator('.topic-create-dialog');
  const add=async(p,prompt)=>{
    await card(p).locator('.execution-add').click();
    const form=dialog(p);
    await form.locator('.task-destination').filter({hasText:topic.title}).waitFor();
    await form.locator('textarea').fill(prompt);
    assert.equal(await form.locator('.topic-switch').getAttribute('aria-checked'),'false');
    return form;
  };
  async function useFixture(p,form){
    for(const trigger of await form.locator('.combined-agent-trigger').all()){
      if((await trigger.innerText()).includes('Codex'))continue;
      await trigger.click();
      const picker=p.locator('.combined-agent-panel');
      await picker.locator('.agent-provider-tabs [aria-label=Codex]').click();
      await p.keyboard.press('Escape');
      await picker.waitFor({state:'hidden'});
    }
    for(const trigger of await form.locator('.combined-agent-trigger').all())assert.match(await trigger.innerText(),/Codex/);
  }
  const team=await add(desktop,'修复首屏加载\nfixture-delegation');
  await team.locator('.race-segments button').last().click();
  const roles=team.locator('.combined-agent-trigger');
  await roles.nth(1).waitFor();
  assert.equal(await roles.count(),2);
  assert.match(await roles.first().innerText(),/fixture-lead/);
  await roles.nth(1).click();
  const panel=desktop.locator('.combined-agent-panel');
  await panel.locator('.agent-model-option').filter({hasText:'fixture-worker'}).click();
  if(await panel.isVisible())await desktop.keyboard.press('Escape');
  await panel.waitFor({state:'hidden'});
  await shot(team,'append-team');
  await team.locator('button[type=submit]').click();
  await desktop.locator('.session-page .session-back').first().click();
  const tree=card(desktop).locator('.session-tree');
  const toggle=tree.locator(':scope > .session-team .session-toggle');
  await toggle.filter({hasText:'2/2'}).waitFor();
  // The commander can still be settling when both delegates have finished.
  await tree.locator(':scope > .session-team[data-state=done]').waitFor();
  await toggle.press('Enter');
  await tree.locator('[data-child] .execution-task-link').first().waitFor();
  assert.equal(await tree.getByRole('button',{name:'执行会话竞赛'}).count(),0);
  await shot(card(desktop),'expanded-team');
  await openAndBack(desktop,tree.locator('[data-child] .execution-task-link').first());
  assert.equal(await toggle.getAttribute('aria-expanded'),'true');
  await toggle.press('Space');
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  const soloRace=await add(phone,'对比缓存策略');
  await soloRace.locator('.mobile-disclosure > summary').tap();
  await soloRace.getByRole('switch',{name:'竞赛',exact:true}).tap();
  await soloRace.locator('.race-agents').waitFor();
  await useFixture(phone,soloRace);
  await soloRace.locator('.combined-agent-trigger').first().tap();
  const mobilePicker=phone.locator('.combined-agent-panel');
  await mobilePicker.waitFor();
  assert.equal(await mobilePicker.getAttribute('data-side'),'top');
  await phone.keyboard.press('Escape');
  await mobilePicker.waitFor({state:'hidden'});
  await shot(soloRace,'append-race');
  await soloRace.locator('button[type=submit]').tap();
  await tree.locator('.race-choose:enabled').first().click();
  await tree.locator('.race-round[data-decided]').waitFor();
  const teamRace=await add(desktop,'验证加载速度');
  await teamRace.locator('.race-segments button').last().click();
  await teamRace.locator('.topic-switch').click();
  await teamRace.locator('.race-teams').waitFor();
  await useFixture(desktop,teamRace);
  await teamRace.locator('button[type=submit]').click();
  await tree.locator('.race-count').filter({hasText:'2/2'}).waitFor();
  assert.deepEqual(await tree.locator(':scope > *').evaluateAll(nodes=>nodes.map(el=>
    el.matches('.race-round')?el.hasAttribute('data-decided')?'past':'active':el.matches('.session-team')?'team':'solo'
  )),['solo','team','past','active']);
  assert.ok(await card(desktop).locator('.execution-add').isEnabled());
  const snapshot=await api('snapshot');
  const races=snapshot.topics.find(t=>t.id===topic.id).races;
  assert.deepEqual(races.map(r=>r.kind),['individual','team']);
  assert.equal(snapshot.tasks.filter(t=>t.topic_id===topic.id).length,8);
  await tree.locator('.race-end').click();
  await tree.locator('.race-round[data-decided]').nth(1).waitFor();
  await phone.locator('.mobile-stages button[data-stage=HITL]').tap();
  console.log('PASS append collaboration, keyboard delegate navigation, mobile solo race, team race and in-place results');
  for(let i=0;i<28;i++){
    await api('tasks',{topic_id:topic.id,title:'Review '+i,prompt:'Review change '+i,agent:'codex'});
  }
  await tree.locator('.execution-task-link').filter({hasText:'Review 27'}).waitFor();
  assert.ok(await tree.evaluate(el=>el.scrollHeight>el.clientHeight));
  const all=card(desktop).locator('.session-directory-trigger');
  await all.filter({hasText:'36'}).waitFor();
  const before=await all.boundingBox();
  const offset=await tree.evaluate(el=>{el.scrollTop=240;return el.scrollTop});
  assert.ok(offset>0);
  await tree.locator('.execution-task-link').filter({hasText:'Review 0'}).waitFor({state:'attached'});
  assert.equal((await all.boundingBox()).y,before.y);
  await all.click();
  const directory=desktop.locator('.session-directory');
  const input=directory.locator('input');
  await input.fill('定位加载瓶颈');
  await directory.getByRole('option').filter({hasText:'定位加载瓶颈'}).waitFor();
  await input.fill('Inspect fixture marker');
  await directory.getByRole('option').filter({hasText:'修复首屏加载'}).waitFor();
  await input.press('Enter');
  await desktop.locator('.session-page .session-back').first().click();
  await desktop.waitForFunction(el=>document.activeElement===el,await all.elementHandle());
  await all.click();
  await input.fill('验证加载速度');
  await directory.getByRole('option').filter({hasText:'竞赛 · 协作 / B'}).waitFor();
  await input.press('Escape');
  await directory.waitFor({state:'hidden'});
  assert.equal(await tree.evaluate(el=>el.scrollTop),offset);
  console.log('PASS scrollable card with fixed directory, search within a collapsed team and a decided race, focus return');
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
  await card(desktop).locator('.race-count').filter({hasText:'1/3'}).waitFor();
  await card(desktop).locator('.execution-task-preview').filter({hasText:'正在检查深色模式下的对比度'}).waitFor();
  await phone.locator('.mobile-stages button[data-stage=EXECUTING]').tap();
  for (const page of [desktop,phone]) {
    const choose = card(page).locator('.race-choose:disabled');
    await choose.waitFor();
    assert.ok(await choose.evaluate(button => {
      const row = button.closest('.execution-task-head');
      const title = row.querySelector('.execution-task-title').getBoundingClientRect();
      const preview = row.querySelector('.execution-task-preview').getBoundingClientRect();
      const rect = button.getBoundingClientRect();
      return rect.bottom <= preview.top && Math.abs(rect.y + rect.height/2 - title.y - title.height/2) <= 1;
    }));
  }
  const form = desktop.locator('.topic-create-dialog');
  const createStyle = () => form.locator('button[type=submit]:enabled').evaluate(button => {
    const style = getComputedStyle(button);
    return [style.color,style.backgroundColor,style.height,style.width,style.borderRadius];
  });
  await desktop.locator('.board-new-topic').click();
  await form.locator('textarea').fill('整理设计记录');
  const topicStyle = await createStyle();
  await form.locator('.sheet-dismiss').click();
  await form.waitFor({state:'hidden'});
  await card(desktop).locator('.execution-add').click();
  await form.locator('textarea').fill('整理设计记录');
  assert.equal(await form.locator('.topic-switch').count(),0);
  assert.deepEqual(await createStyle(),topicStyle);
  await form.locator('button[type=submit]').click();
  await desktop.locator('.session-page .session-back').first().click();
  await card(desktop).locator('.execution-task-name').filter({hasText:'整理设计记录'}).waitFor();
  await card(desktop).locator('.race-choose:disabled').waitFor();
  console.log('PASS new session during a live race, separate from its entries');
  await card(desktop).locator('.execution-task-link').first().click();
  const panes = desktop.locator('.comparison-entry');
  await panes.first().locator('.race-choose:disabled').waitFor();
  await desktop.waitForFunction(()=>!document.querySelector('.workspace-body[data-session-motion]'));
  async function checkRows(count) {
    assert.equal(await panes.count(),count);
    const rows = await panes.evaluateAll(items=>items.map(item=>{
      const footer=item.querySelector('footer').getBoundingClientRect();
      const compose=item.querySelector('.session-compose').getBoundingClientRect();
      return [footer.top,footer.height,compose.top,compose.height];
    }));
    for(const row of rows) assert.deepEqual(row,rows[0]);
  }
  const [a,b,c]=['A','B','C'].map(key=>desktop.locator('.comparison-entry[data-entry="'+key+'"]'));
  await b.getByText('正在检查深色模式下的对比度。').waitFor();
  await c.getByText('已找到共用的主按钮样式，正在对齐间距。').waitFor();
  await a.locator('textarea').fill('保留现在的圆角');
  await b.locator('textarea').fill('深色模式也检查一下');
  await b.locator('.session-compose .chat-send:enabled').waitFor();
  await checkRows(3);
  await shot(desktop,'mixed-three');
  await a.locator('textarea').fill('保持风格一致\n保留现在的圆角\n不要改变其他组件');
  await checkRows(3);
  await a.locator('textarea').fill('保留现在的圆角');
  await panes.first().locator('.entry-pin').click();
  await checkRows(2);
  await shot(desktop,'mixed-pinned');
  await desktop.locator('.entry-list button').nth(2).click();
  assert.equal(await c.locator('textarea').inputValue(),'');
  await desktop.locator('.entry-list button').nth(1).click();
  assert.equal(await b.locator('textarea').inputValue(),'深色模式也检查一下');
  await b.locator('textarea').press('Enter');
  await b.getByText('Steered: 深色模式也检查一下').waitFor();
  assert.equal(await a.locator('textarea').inputValue(),'保留现在的圆角');
  await a.locator('.entry-pin').click();
  await c.getByRole('button',{name:'停止',exact:true}).waitFor();
  assert.equal(await c.locator('textarea').inputValue(),'');
  await checkRows(3);
  await a.locator('textarea').press('Enter');
  await a.getByText('保留现在的圆角',{exact:true}).waitFor();
  assert.equal(await b.getByText('保留现在的圆角',{exact:true}).count(),0);
  await c.getByRole('button',{name:'停止',exact:true}).waitFor();
  console.log('PASS live streams, aligned actions, scoped drafts, pinned pane replacement, steer and reply');
}

async function comparison() {
  const web = await browser.newPage({locale:'zh-CN', viewport:{width:1360,height:860}});
  web.setDefaultTimeout(10000);
  await web.addInitScript(() => {
    localStorage.setItem('cala.setup.complete','1');
    localStorage.setItem('cala.workspace.theme','dark');
  });
  const invite = await api('pairing/invites', {local_url:base});
  await web.goto(base + '/app');
  await web.getByLabel('配对码', {exact:true}).fill(invite.qr_payload.code);
  await web.getByRole('button', {name:'配对',exact:true}).click();
  await web.locator('.space-workspace').waitFor();
  await web.getByText('灵感',{exact:true}).first().click();
  const prompt='设置页的模型连接怎么分组？先给我看设计稿。';
  const card=await start(3,prompt,'设置页改版');
  const wait = p => p.locator('.comparison-entry .session-scroll h3').nth(2).waitFor();
  for(const page of [desktop,web]){
    await card(page).locator('.race-count').filter({hasText:'3/3'}).waitFor();
    await checkAdoptionPalette(card(page));
    await card(page).locator('.execution-task-link').nth(1).click();
    await wait(page);
    assert.deepEqual(await page.locator('.comparison-entry h3').allTextContents(),['按 Agent 分组','按连接分组','按用途分组']);
    await page.waitForFunction(()=>!document.querySelector('.workspace-body[data-session-motion]'));
    await checkAdoptionPalette(page.locator('.race-compare'));
    await shot(page, page===desktop?'compare-desktop':'compare-web');
    await page.locator('.race-mode [role=tab]').last().click();
    await page.locator('.session-page .race-choose').filter({hasText:'采用 B'}).waitFor();
    await checkAdoptionPalette(page.locator('.race-session-action'));
    const draft = page.locator('.session-compose textarea').first();
    await draft.fill('只发给 B');
    await page.locator('.entry-switch [role=tab]').nth(2).click();
    await page.locator('.session-page .race-choose').filter({hasText:'采用 C'}).waitFor();
    assert.equal(await draft.inputValue(),'');
    await page.locator('.entry-switch [role=tab]').nth(1).click();
    assert.equal(await draft.inputValue(),'只发给 B');
    await draft.fill('');
    await page.locator('.race-mode [role=tab]').first().click();
    await wait(page);
  }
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
  await desktop.locator('.comparison-entry textarea').first().fill('A 的草稿');
  await desktop.locator('.comparison-entry .race-choose').nth(1).click();
  await desktop.locator('.session-page[data-expanded=true] h1 .race-entry-label').filter({hasText:'B'}).waitFor();
  await desktop.locator('.session-page').getByText('采用这个方案，按原要求继续。已完成的部分无需重复。',{exact:true}).waitFor();
  assert.equal(await desktop.locator('.session-page .session-compose').count(),1);
  assert.equal(await desktop.locator('.session-page .session-compose textarea').inputValue(),'');
  await desktop.locator('.session-work-area').evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
  await shot(desktop,'adopt-desktop');
  for(const page of [desktop,web,phone]){
    await page.locator('.race-compare').waitFor({state:'hidden'});
    await page.locator('.session-page .session-back').first().click();
  }
  await card(desktop).locator('.race-round[data-decided]').waitFor();
  const large=await start(20,prompt,'模型连接的多种方案','team');
  await large(desktop).locator('.race-count').filter({hasText:'20/20'}).waitFor({timeout:30000});
  await large(desktop).locator('.race-cell').nth(1).click();
  await desktop.locator('.comparison-entry h3').nth(1).waitFor();
  await desktop.locator('.entry-pin').nth(1).click();
  await desktop.locator('.entry-list button').nth(19).click();
  assert.deepEqual(await desktop.locator('.comparison-entry').evaluateAll(nodes=>nodes.map(n=>n.dataset.entry)),['B','T']);
  await desktop.locator('.comparison-entry .markdown-content').nth(1).evaluate(el =>
    Promise.all(el.getAnimations().map(animation=>animation.finished.catch(()=>{}))));
  await shot(desktop,'compare-20');
  await desktop.locator('.entry-search input').fill('fixture-worker');
  const matches=await desktop.locator('.entry-list button').count();
  assert.ok(matches>0 && matches<20);
  await desktop.locator('.entry-search input').fill('');
  await desktop.locator('.entry-directory [role=tab]').nth(1).click();
  await desktop.locator('.entry-list [role=status]').waitFor();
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
  await desktop.locator('.session-page .session-back').first().click();
  const images=await start(2,'fixture-race-images','对比图标');
  await images(web).locator('.race-count').filter({hasText:'2/2'}).waitFor();
  await web.route('**/v1/events?*task_id=*requests=true*', route=>route.abort(), {times:1});
  await images(web).locator('.execution-task-link').first().click();
  await web.locator('.race-compare [role=alert] button').click();
  const previews=web.locator('.comparison-entry img[alt=Proposal][src]');
  await previews.nth(1).waitFor();
  const sources=await previews.evaluateAll(nodes=>nodes.map(n=>n.src));
  assert.notEqual(sources[0],sources[1]);
  await previews.first().click();
  await web.locator('.session-picture img').waitFor();
  await web.keyboard.press('Escape');
  await web.locator('.session-picture').waitFor({state:'hidden'});
  const columns=web.locator('.comparison-entry .session-scroll');
  const otherScroll=await columns.nth(1).evaluate(el=>el.scrollTop);
  await columns.first().evaluate(el=>el.scrollTop=250);
  await web.waitForFunction(()=>document.querySelector('.comparison-entry .session-scroll').scrollTop===250);
  assert.equal(await columns.nth(1).evaluate(el=>el.scrollTop),otherScroll);
  await web.locator('.race-mode [role=tab]').last().click();
  await web.locator('.session-page .session-scroll img[alt=Proposal][src]').waitFor();
  await web.locator('.race-mode [role=tab]').first().click();
  await web.waitForFunction(()=>document.querySelector('.comparison-entry .session-scroll')?.scrollTop===250);
  const b=web.locator('.comparison-entry[data-entry=B]');
  await b.locator('textarea').fill('只保留草稿');
  const adoption=new Promise(resolve=>web.route('**/v1/races/*/adopt',route=>resolve(route),{times:1}));
  await b.locator('.race-choose').click();
  const route=await adoption;
  await b.getByText('正在采用 B',{exact:true}).waitFor();
  assert.equal(await web.locator('.comparison-entry .race-choose:enabled').count(),0);
  await route.abort();
  await b.locator('footer [role=alert]').waitFor();
  assert.equal(await b.locator('textarea').inputValue(),'只保留草稿');
  await b.locator('.race-choose').click();
  await web.locator('.session-page h1 .race-entry-label').filter({hasText:'B'}).waitFor();
  assert.equal(await web.locator('.session-page textarea').inputValue(),'只保留草稿');
  await web.close();
  console.log('PASS 2/3/20 entries, drafts, pinning, search, filters, adoption, retry, image isolation and scroll restoration');
}

async function attention() {
  const title = '优化下主按钮配色、字体大小。';
  if (process.argv.includes('--cli')) {
    const {topic,task} = await api('topics/start', {project_id:'inspiration', title, prompt:'fixture-topic-race', agent:'codex'});
    for (let i=0; i<150 && (await api('tasks/'+task.id)).status==='running'; i++) await pause(100);
    assert.equal((await api('tasks/'+task.id+'/result')).summary,'collaboration verified');
    for (const page of [desktop,phone]) {
      const card=page.locator('[id="topic-'+topic.id+'"] .execution-card');
      await card.locator('.race-bar').filter({hasText:'2/2'}).waitFor();
      await shot(card,page===desktop?'cli-desktop':'cli-mobile');
    }
    console.log('PASS cross-agent race from a normal session on both boards');
  } else await start(3, title, title);
  const bell = desktop.locator('.notification-trigger[data-panel=attention]');
  const tab = phone.locator('.mobile-tabs [data-tab=attention]');
  await bell.locator('strong').filter({hasText:/^1$/}).waitFor();
  await tab.locator('b').filter({hasText:/^1$/}).waitFor();
  await bell.click();
  await tab.tap();
  for (const [page, selector] of [[desktop,'.wm-pending-item'],[phone,'.mobile-request']]) {
    // iOS labels an existing Topic's race with its assignment.
    const label = page===phone && process.argv.includes('--cli') ? 'Draft two alternatives' : title;
    const item = page.locator(selector).filter({hasText:label});
    await item.getByText('待选方案').waitFor();
    await shot(item, page===desktop?'desktop-decision':'mobile-decision');
    await item.click();
    await page.locator('.comparison-entry .race-choose:enabled').nth(1).waitFor();
  }
  await phone.locator('.comparison-entry .race-choose').first().tap();
  await phone.locator('.race-compare').waitFor({state:'hidden'});
  await desktop.locator('.race-compare').waitFor({state:'hidden'});
  for (const page of [phone,desktop]) await page.locator('.session-page .session-back').first().click();
  await bell.waitFor();
  await tab.waitFor();
  await bell.locator('strong').waitFor({state:'hidden'});
  await tab.locator('b').waitFor({state:'hidden'});
  console.log('PASS one global decision, direct comparison and removal after adoption on both clients');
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
  await desktop.locator('[id="topic-'+topic.id+'"] .execution-task-link').first().click();
  for(const p of [desktop,phone]){
    const mobile=p===phone;
    const act=locator=>mobile?locator.tap():locator.click();
    const form=p.locator('.topic-create-dialog');
    const fork=p.locator('.chat-assistant .message-actions').getByRole('button',{name:'Fork',exact:true});
    await fork.nth(1).waitFor();
    assert.equal(await fork.count(),2);
    assert.equal(await p.locator('.chat-user button[aria-label=Fork]').count(),0);
    await fork.first().scrollIntoViewIfNeeded();
    if(!mobile)await fork.first().hover();
    await shot(p,mobile?'turn-ios':'turn-desktop');
    await act(fork.first());
    await form.locator('.fork-source button').getByText('Research complete').waitFor();
    const input=form.locator('textarea').first();
    const prompt=mobile?'检查查询结果':'对比索引方案';
    await input.fill(prompt);
    await act(form.locator('.sheet-dismiss'));
    await act(fork.last());
    await form.locator('.fork-source button').getByText('Fixture completed').waitFor();
    assert.equal(await input.inputValue(),'');
    await act(form.locator('.sheet-dismiss'));
    await act(fork.first());
    await form.locator('.fork-source button').getByText('Research complete').waitFor();
    if(mobile)assert.equal(await input.inputValue(),prompt);
    else await input.fill(prompt);
    await pause(350);
    await shot(p,mobile?'turn-form-ios':'turn-form-desktop');
    await act(form.locator('button[type=submit]'));
    const history=p.locator('.session-scroll .fork-history').first();
    await act(history.locator('summary'));
    await history.getByText('Research complete',{exact:true}).waitFor();
    assert.doesNotMatch(await history.innerText(),/只在后续讨论中出现/);
    const child=(await api('snapshot')).tasks.find(row=>row.topic_id===topic.id&&row.prompt===prompt);
    assert.equal(child.fork_from,task.id);
    assert.equal(child.fork_at,first);
    console.log('PASS turn fork, bounded history and separate drafts',mobile?'iOS':'desktop');
  }
}

async function forkSessions() {
  const running=await api('topics/start',{project_id:'inspiration',title:'工作中的会话',prompt:'hold',agent:'codex'});
  const active=p=>p.locator('[id="topic-'+running.topic.id+'"] .execution-task[data-state=working]');
  await phone.locator('.mobile-stages button[data-stage=EXECUTING]').tap();
  for(const p of [desktop,phone]){
    if(p===desktop)await active(p).locator('.execution-task-link').click({button:'right'});
    else await active(p).locator('.session-git-more').tap();
    const fork=p.getByRole('menuitem',{name:'Fork',exact:true});
    await fork.waitFor();
    assert.ok(await fork.isDisabled());
    assert.ok(await fork.evaluate(el=>Number(getComputedStyle(el).opacity)<.6));
    assert.equal(await p.getByRole('menuitem',{name:'查看 Topic 改动'}).count(),0);
    await pause(200);
    await shot(p,p===desktop?'working-menu':'working-mobile');
    await p.keyboard.press('Escape');
    await fork.waitFor({state:'hidden'});
  }
  await api('tasks/'+running.task.id+'/interrupt',{});
  console.log('PASS disabled Fork in the working Session menu');
  const title='调研搜索索引 · 中文匹配和长内容检索在两个工作区的表现';
  const {topic,task}=await api('topics/start',{project_id:'inspiration',title,prompt:'fixture-long-handoff',agent:'codex'});
  const card=p=>p.locator('[id="topic-'+topic.id+'"] .execution-card');
  await phone.locator('.mobile-stages button[data-stage=SHIPPED]').tap();
  await card(phone).locator('.execution-task[data-state=done]').first().waitFor();
  fs.writeFileSync(path.join((await api('tasks/'+task.id)).worktree,'topic.txt'),'shared checkout');

  for(const p of [phone,desktop]){
    const mobile=p===phone;
    const form=p.locator('.topic-create-dialog');
    const row=card(p).locator('.execution-task-link').first();
    if(mobile)await card(p).locator('.topic-more').tap();
    else await card(p).locator('.execution-title').click({button:'right'});
    await p.getByRole('menuitem',{name:'查看 Topic 改动'}).click();
    const changes=p.locator('.git-changes');
    await changes.locator('.change-file[title="topic.txt"]').click();
    await changes.locator('.full-diff').getByText(/shared checkout/).first().waitFor();
    await changes.locator('.sheet-dismiss').click();
    await changes.waitFor({state:'hidden'});
    if(mobile)await card(p).locator('.session-git-more').first().tap();
    else await row.click({button:'right'});
    await p.getByRole('menuitem',{name:'Fork',exact:true}).waitFor();
    assert.equal(await p.getByRole('menuitem',{name:/查看.*改动/}).count(),0);
    await p.getByRole('menuitem',{name:'Fork',exact:true}).click();
    const source=form.locator('.fork-source button');
    await source.getByText(title,{exact:true}).waitFor();
    await source.click();
    await p.getByRole('menuitemradio',{name:'空白会话',exact:true}).click();
    assert.equal(await source.innerText(),'');
    assert.equal(await form.getByRole('button',{name:'分叉自',exact:true}).count(),1);
    await source.click();
    await p.getByRole('menuitemradio',{name:title,exact:true}).click();
    await source.getByText(title,{exact:true}).waitFor();
    assert.equal(await form.locator('textarea').first().inputValue(),'');
    if(mobile)await form.locator('.mobile-disclosure > summary').tap();
    const toggle=form.locator('.topic-switch');
    await toggle.click();
    await form.locator('.branch-prompt').first().fill('对比前缀索引');
    await form.locator('.branch-prompt').last().fill('验证全文索引');
    for(const [i,name] of ['Claude','Pi'].entries()){
      await form.locator('.combined-agent-trigger').nth(i).click();
      await p.locator('.agent-provider-tabs [aria-label='+name+']').click();
      await p.keyboard.press('Escape');
      await p.locator('.combined-agent-panel').waitFor({state:'hidden'});
    }
    await toggle.click();
    await toggle.click();
    assert.equal(await form.locator('.branch-prompt').last().inputValue(),'验证全文索引');
    await pause(350);
    await shot(p,mobile?'fork-mobile':'fork-desktop');
    if(mobile){
      await p.keyboard.press('Escape');
      await form.waitFor({state:'hidden'});
    } else await form.locator('button[type=submit]').click();
  }
  await phone.locator('.mobile-stages button[data-stage=HITL]').tap();
  for(const p of [phone,desktop]){
    const round=card(p).locator('.race-round');
    await round.locator('.race-count').filter({hasText:'2/2'}).waitFor();
    if(p===phone){
      await p.setViewportSize({width:320,height:700});
      await pause(220);
      await shot(p,'fork-actions-narrow');
      await round.locator('.session-git-more').first().tap();
    }
    else await round.locator('.execution-task-link').first().click({button:'right'});
    await p.getByRole('menuitem',{name:'查看工作区改动'}).click();
    const changes=p.locator('.git-changes');
    await changes.locator('.session-changes header small').waitFor();
    assert.equal(await changes.locator('.change-file[title="topic.txt"]').count(),0);
    await changes.locator('.sheet-dismiss').click();
    await changes.waitFor({state:'hidden'});
    if(p===phone)await p.setViewportSize(devices['iPhone 13'].viewport);
    await round.locator('.execution-task-link').first().click();
    if(p===phone)await phone.locator('.mobile-compare').tap();
    const compare=p.locator('.race-compare');
    await compare.locator('.fork-review button:enabled').waitFor();
    await pause(350);
    await shot(p,p===phone?'fork-result-mobile':'fork-result-desktop');
    if(p===desktop){
      const history=compare.locator('.fork-history').first();
      await history.locator('summary').click();
      await history.getByText('Research complete',{exact:true}).first().waitFor();
      await compare.locator('.fork-review button').click();
      await compare.waitFor({state:'hidden'});
      await desktop.locator('.session-scroll').getByText(/cala race get/).first().waitFor();
    }
  }
  const result=await api('tasks/'+task.id+'/result');
  assert.match(result.prompt,/cala race get/);
  const web=await browser.newPage({locale:'zh-CN',viewport:{width:1360,height:860}});
  web.setDefaultTimeout(10000);
  await web.addInitScript(()=>localStorage.setItem('cala.setup.complete','1'));
  const invite=await api('pairing/invites',{local_url:base});
  await web.goto(base+'/app');
  await web.getByLabel('配对码',{exact:true}).fill(invite.qr_payload.code);
  await web.getByRole('button',{name:'配对',exact:true}).click();
  await web.locator('.space-workspace').waitFor();
  await web.getByText('灵感',{exact:true}).first().click();
  const prompt='完整调研结论\n'+'编辑器与会话窗口中的搜索'.repeat(110)+'结束标记';
  const single=await api('topics/start',{project_id:'inspiration',title:'单路分叉',prompt,agent:'codex'});
  const soloCard=web.locator('[id="topic-'+single.topic.id+'"] .execution-card');
  await soloCard.locator('.execution-task[data-state=done]').first().waitFor();
  await soloCard.locator('.execution-add').click();
  const sheet=web.locator('.topic-create-dialog');
  assert.equal(await sheet.locator('.fork-source button').innerText(),'');
  await sheet.locator('.topic-switch').click();
  await web.waitForFunction(text=>document.querySelector('.topic-create-dialog textarea')?.value===text,prompt);
  await sheet.locator('.fork-source button').click();
  await web.getByRole('menuitemradio',{name:'单路分叉'}).click();
  assert.equal(await sheet.locator('textarea').first().inputValue(),'');
  for(let i=2;i<20;i++)await sheet.locator('.race-add').click();
  assert.equal(await sheet.locator('.branch-prompt').count(),20);
  await sheet.locator('.branch-prompt').last().fill('最后一路的额外要求'.repeat(20));
  await shot(web,'fork-twenty');
  await sheet.locator('.topic-switch').click();
  await sheet.locator('textarea').first().fill('在独立工作区继续');
  await sheet.locator('button[type=submit]').click();
  await web.locator('.session-scroll .fork-history').first().waitFor();
  const tasks=(await api('snapshot')).tasks.filter(t=>t.topic_id===single.topic.id);
  assert.equal(tasks.length,2);
  assert.equal(tasks[1].parent_task_id,tasks[0].id);
  assert.notEqual(tasks[0].worktree,tasks[1].worktree);
  await web.close();
  console.log('PASS web add, full prompt, 20 entries and independent single fork');
  console.log('PASS desktop and paired iOS fork, different agents, branch-only instructions, parent history and comparison');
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
  await mixedSessions();
  const card = await start(4,'PDF','修复 PDF 导出中文字体丢失');
  const round = card(desktop);
  const bar = round.locator('.race-bar');
  await bar.filter({hasText:'4/4'}).waitFor();
  const cells = round.locator('.race-cell');
  assert.equal(await cells.count(),4);
  assert.equal(await round.locator('.execution-task').count(),0);
  await bar.focus();
  await desktop.keyboard.press('Tab');
  assert.equal(await cells.first().evaluate(el=>el.matches(':focus-visible')), true);
  await cells.nth(1).hover();
  const preview=round.locator('.race-preview');
  await preview.filter({hasText:'fixture-worker'}).waitFor();
  assert.equal(await preview.locator('.race-entry-label').innerText(),'B');
  const hover = await cells.nth(2).boundingBox();
  await cells.nth(2).hover();
  await pause(340);
  assert.deepEqual(await cells.nth(2).boundingBox(), hover);
  await shot(round, 'hover');
  await bar.click({delay:95});
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  await bar.click();
  await round.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  await openAndBack(desktop,cells.nth(2));
  await bar.focus();
  await desktop.keyboard.press('Enter');
  await round.locator('.race-panel[data-moving]').waitFor({state:'attached'});
  await desktop.keyboard.press('Space');
  await desktop.keyboard.press('Enter');
  await round.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  assert.equal(await round.locator('.execution-task').count(),4);
  assert.match(await round.locator('.execution-task-name').first().innerText(),/Codex.*fixture-lead/);
  assert.equal(await round.locator('.execution-task-preview').count(),4);
  const raceId=(await api('snapshot')).topics.find(t=>t.title==='修复 PDF 导出中文字体丢失').races[0].roots[0];
  await api('tasks/'+raceId+'/reply',{prompt:'context sample',expected_idle:true});
  await round.locator('.execution-metrics').first().locator('span').nth(1).waitFor();
  await bar.filter({hasText:'4/4'}).waitFor();
  async function checkMetrics(target) {
    const rows=await target.locator('.execution-task-meta').evaluateAll(nodes=>nodes.map(el=>{
      const agent=el.closest('.execution-task').querySelector('.execution-task-name').getBoundingClientRect();
      const metrics=el.querySelector('.execution-metrics').getBoundingClientRect();
      return [metrics.y-agent.y,el.querySelectorAll('.execution-metrics>span').length];
    }));
    assert.deepEqual(rows.map(r=>r[1]),[2,1,1,1]);
    assert.ok(rows.every(([offset])=>Math.abs(offset-rows[0][0])<1));
  }
  await checkMetrics(round);
  await shot(round,'expanded');
  await openAndBack(desktop,round.locator('.execution-task-link').nth(2));
  assert.equal(await bar.getAttribute('aria-expanded'),'true');
  await bar.click();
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
  const decided=round.locator('.race-round[data-decided]');
  await decided.locator('.race-result').filter({hasText:'B'}).waitFor();
  await phone.locator('.session-page .race-session-action').waitFor({state:'detached'});
  await shot(phone,'adopted');
  await phone.locator('.session-page .session-back').first().tap();
  await phone.emulateMedia({reducedMotion:'no-preference'});
  await decided.locator('.execution-task-link .execution-task-preview').waitFor();
  assert.equal(await decided.locator('.execution-task-link').count(),1);
  assert.match(await decided.locator('.session-agent').innerText(),/fixture-worker/);
  await decided.locator('.race-bar').click();
  await decided.locator('.race-panel[data-moving]').waitFor({state:'detached'});
  assert.equal(await decided.locator('.execution-task-link').count(),4);
  await decided.locator('.execution-task-link').first().click();
  await desktop.locator('.session-page').waitFor();
  assert.equal(await desktop.locator('.session-page :is(.race-choose,.session-compose-wrap)').count(),0);
  await desktop.locator('.session-page .session-back').first().click();
  console.log('PASS direct session, keyboard, reverse transition, motion preference, mobile adoption and read-only history');
  const many = await start(27,'Docs','整理发布说明','team');
  await many(desktop).locator('.race-count').filter({hasText:'27/27'}).waitFor({timeout:30000});
  await phone.locator('.mobile-stages button[data-stage="HITL"]').tap();
  await phone.setViewportSize({width:320,height:620});
  for (const page of [desktop,phone]) {
    const target=many(page);
    const more=target.locator('.race-more');
    await more.waitFor();
    await pause(350);
    assert.equal(await more.textContent(),'+8');
    assert.equal(await target.locator('.race-grid').evaluate(el=>el.clientWidth>=el.scrollWidth),true);
    assert.equal(await target.locator('.race-cell').evaluateAll(cells=>cells.every(c=>c.clientWidth>=44&&c.clientHeight>=44)),true);
    await shot(target,page===desktop?'large':'narrow');
    await more.click();
    assert.equal(await target.locator('.execution-task-link').count(),27);
    await target.locator('.race-bar').click();
  }
  console.log('PASS 27 team configurations and 320px mobile touch targets');
  const race=(await api('snapshot')).topics.find(t=>t.title==='整理发布说明').races[0];
  await api('tasks/'+race.roots[26]+'/reply',{prompt:'fixture-managed-approval',expected_idle:true});
  const request=many(desktop).locator('.race-alert').filter({hasText:'AA'});
  await request.waitFor();
  await api('tasks/'+race.roots[1]+'/reply',{prompt:'优化新建项目弹窗的按钮配色和间距。',expected_idle:true});
  for(const page of [desktop,phone]){
    const latest=many(page).locator('.race-preview');
    await latest.filter({hasText:'正在检查深色模式下的对比度'}).waitFor();
    assert.equal(await latest.locator('.race-entry-label').innerText(),'B');
    assert.match(await many(page).locator('.race-alert').innerText(),/AA/);
  }
  await request.click();
  await desktop.locator('.session-request button[data-decision=accept]').first().waitFor();
  console.log('PASS direct Worker approval for an entry beyond the visible grid');
}
check().catch(async e=>{
  console.error(e);
  process.exitCode=1;
  if(desktop)await shot(desktop,'error-desktop').catch(()=>{});
  if(phone)await shot(phone,'error-phone').catch(()=>{});
}).finally(async()=>{
  await browser?.close();
  await electron?.close();
  core.kill();
});
