// A real restart must preserve the last edit, even before autosave fires.
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {branchPrompts} = require('./creation-test.cjs');

const exits = process.platform === 'darwin'
  ? ['key=cmd-q', 'native=terminate', 'native=close'] : ['key=ctrl-q'];
const prefs = c => JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR, 'desktop.json'), 'utf8'));
const openTopic = ['until=connected:true,scoped:true', process.platform === 'darwin' ? 'key=cmd-n' : 'key=ctrl-n', 'until=form_kind:Topic'];
const openQuestion = ['until=connected:true,scoped:true',
  'tap=运行订单回归测试~·~允许重试退款吗？', 'until=pending:1'];

async function topic(c, project) {
  for (const exit of exits) {
    await native(c, [...openTopic, 'text=原稿', 'wait=610', 'expect=prompt:2',
      'text=追加', 'expect=prompt:4', exit], null, {project});
    assert.deepEqual(Object.values(prefs(c).creations || {}).map(d => d.text), ['原稿追加'], exit);
    const reopen = exit === 'native=close' ? ['until=connected:true,scoped:false', 'tap=Checkout'] : [];
    await native(c, [...reopen, ...openTopic, 'expect=prompt:4', 'key=escape', 'until=form:false', exit], null, null);
    assert.deepEqual(Object.keys(prefs(c).creations || {}), [], 'cancel then '+exit);
  }
}
async function storage(c, project) {
  const data = c.env.CALA_DATA_DIR;
  const initial = {project, drafts:{keep:'原草稿'}, telemetry:[true,false,true]};
  let checked = false;
  // Keep the owner alive while the second process tries to take its lock.
  await native(c, [...openTopic, 'text=新草稿', 'wait=500', 'probe=writer', exits[0]], () => {
    const exe = path.join(c.root, 'target', process.env.PROFILE || 'debug', 'examples/capture');
    const second = spawnSync(exe, ['wait=100'], {cwd:c.dir, env:c.env, encoding:'utf8', timeout:5000});
    assert.equal(second.status, 1);
    assert.match(second.stderr, /Cala Desktop is already using/);
    checked = true;
  }, initial);
  assert.ok(checked);
  const backup = fs.readdirSync(data).find(file => file.startsWith('desktop-recovery-'));
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(data, backup))).telemetry, initial.telemetry);
  assert.deepEqual(prefs(c).drafts, initial.drafts);
  await native(c, [...openTopic, 'expect=prompt:3', exits[0]], null, null);
  assert.deepEqual(Object.values(prefs(c).creations).map(d => d.text), ['新草稿']);
}

async function scope(c) {
  // An unscoped topic and a new project group both start without an ID.
  const mac = process.platform === 'darwin';
  const open = ['until=connected:true,scoped:false', mac ? 'key=cmd-n' : 'key=ctrl-n', 'until=form_kind:Topic'];
  await native(c, [...open, 'text=待整理', 'expect=prompt:3', exits[0]]);
  const saved = prefs(c).creations;
  assert.deepEqual(Object.values(saved).map(d => d.text), ['待整理']);
  await native(c, ['until=connected:true', mac ? 'tap=新建项目分组' : 'click=65,209', 'until=form_kind:Group',
    'text=待办分组', 'key=enter', 'until=groups:1,form:false', exits[0]], null, null);
  assert.deepEqual(prefs(c).creations, saved, 'unrelated form removed an interrupted topic');
  await native(c, [...open, 'expect=prompt:3', 'key=escape', 'until=form:false'], null, null);
  assert.deepEqual(Object.keys(prefs(c).creations || {}), []);
}

async function modes(c, _project, before) {
  const add = ['until=connected:true,done_cards:2', 'click=1357,205', 'until=form_kind:Task'];
  const toggle = 'tap=竞赛';
  await native(c, [...add, 'tap=空白会话', 'until=config:true', 'tap=恢复流程', 'until=fork:true,config:false',
    toggle, ...branchPrompts('核对第一条', '再核对第二条'), toggle, 'until=racing:false', 'key=cmd-q']);
  const drafts = Object.values(prefs(c).creations || {});
  assert.equal(drafts.length, 1, 'the hidden branch prompts are the only draft content');
  await native(c, [...add,'until=fork:true,racing:false', toggle, 'until=racing:true,submit:true,prompt:0',
    'key=cmd-enter', 'until=form:false,error:false'], null, null);
  const source = before.tasks.find(t => t.title === '恢复流程');
  const board = await c.api('workspace/spaces/personal/snapshot?cards=true');
  const race = board.topics.find(t => t.id === source.topic_id).races.at(-1);
  const tasks = await Promise.all(race.roots.map(id => c.api('tasks/'+id)));
  assert.deepEqual(tasks.map(t => t.prompt), ['核对第一条', '再核对第二条']);
  assert(tasks.every(t => t.fork_from === source.id));
  assert.deepEqual(Object.keys(prefs(c).creations || {}), []);
}

async function held(c, project) {
  // B has an unanswered question. Opening A also preloads B in the second column.
  const title = '分栏答案';
  const contestants = ['fixture-lead','fixture-worker'].map(model => ({agent:{agent:'codex',model}}));
  await c.api('topics/start', {title, prompt:title, project_id:project, agent:'codex',
    race:{kind:'individual', contestants}});
  const snapshot = () => c.api('workspace/spaces/personal/snapshot?cards=true');
  const [a,b] = await c.until(async () => {
    const board = await snapshot();
    const ids = board.topics.find(t => t.title === title)?.races?.[0]?.roots;
    return ids?.length===2 && ids.every(id => board.tasks.some(t => t.id===id && t.status==='completed')) && ids;
  });
  await c.api('tasks/'+b+'/reply', {prompt:'question', expected_idle:true});
  const q = await c.until(async () => (await snapshot()).requests.find(r => r.task_id===b));
  const initial = ['until=connected:true,scoped:true'];
  const openB = [...initial, 'tap=B~·~Codex~·~fixture-worker~超高', 'until=task_id:'+b+',pending:1'];
  const text='右栏的回答';
  await native(c, [...openB, 'text='+text, 'until=answer_ready:true', 'key=cmd-q'], null, {project});
  const saved = prefs(c).answers[b+':'+q.id];
  assert.ok(JSON.stringify(saved)?.includes(text));
  await native(c, [...initial, 'tap=A~·~Codex~·~fixture-lead~超高', 'until=task_id:'+a+',comparison:true,columns:2',
    'until=held_pending:1', 'key=cmd-q'], null, null);
  assert.deepEqual(prefs(c).answers[b+':'+q.id], saved, 'reading A removed B’s draft');
  await native(c, [...openB, 'expect=answer_ready:true', 'key=enter', 'until=pending:0,answered:1'], null, null);
  const {events}=await c.api('events?task_id='+b+'&tail=true&requests=true');
  assert.deepEqual(events.filter(e=>e.kind==='request.answered' && e.payload.id===q.id)
    .map(e=>e.payload.reply.answers[0].text), [text]);
}

async function answers(c, project, snapshot) {
  const q = snapshot.requests.find(r => r.interaction.kind === 'question');
  for (const exit of exits) {
    await native(c, [...openQuestion, 'text=普通答案待核对', 'expect=answer_ready:true', exit], null, {project});
    assert(JSON.stringify(prefs(c).answers || {}).includes('普通答案待核对'), exit);
  }
  await native(c, ['until=connected:true,scoped:false', 'tap=Checkout', ...openQuestion, 'expect=answer_ready:true', 'key=enter', 'until=answered:1,pending:0,status:completed'], null, null);
  const {events} = await c.api('events?task_id='+q.task_id+'&tail=true&requests=true');
  assert.deepEqual(events.filter(e => e.kind === 'request.answered' && e.payload.id === q.id)
    .map(e => e.payload.reply.answers[0].text), ['普通答案待核对']);
  assert(!JSON.stringify(prefs(c).answers || {}).includes('普通答案待核对'));
}

async function secret(c, project, snapshot, exit) {
  const {id} = snapshot.tasks.find(t => t.title === '核对退款金额');
  const steps = ['until=connected:true,scoped:true', 'tap=核对退款金额~·~已完成',
    'until=task_id:'+id+',config_ready:true', 'text=secret', 'key=enter', 'until=pending:1',
    'expect=answer_ready:false', 'text=合成样本', 'until=answer_ready:true', exit];
  await native(c, steps, null, {project});
  const {requests} = await c.api('tasks/'+id+'/requests');
  assert(requests.some(r => r.interaction.questions.some(q => q.secret)), 'expected a private question');
  assert(!JSON.stringify(prefs(c)).includes('合成样本'), 'secret saved on '+exit);
}

(async () => {
  for (const [name, run] of Object.entries({topic, answers, secret, scope, modes, held, storage})) {
    if (process.argv.length > 2 && !process.argv.includes(name)) continue;
    for (const exit of run === secret ? exits : [null]) await withCore(async c => {
      const board = await c.api('workspace/spaces/personal/snapshot?cards=true');
      await run(c, board.projects.find(p => p.name === 'Checkout').id, board, exit);
    });
    console.log('PASS', name);
  }
})().catch(e => {console.error(e); process.exitCode=1});
