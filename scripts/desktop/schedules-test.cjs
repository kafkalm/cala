// Both entry points use the same editor. Exercise real saves, then inspect Core
// while the panel is still open so a later edit cannot mask an earlier failure.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');

const route = 'bot/schedules';
const cron = '*/15 9-17 * * MON-FRI';
const request = '把巡查改成每 10 分钟';
const startup = 'wait=720 wait=1650 ';
function input(c, name, text) {
  const file = path.join(c.dir, name + '.txt');
  fs.writeFileSync(file, text);
  return 'textfile=' + file;
}
async function session(c) {
  const board = await c.api('workspace/spaces/personal/snapshot?cards=true');
  const project_id = board.projects.find(p => p.name === 'Checkout').id;
  const {task} = await c.api('topics/start', {
    project_id, title:'巡查会话', prompt:'开始跟进', agent:'codex', permission_mode:'ask_for_approval',
  });
  await c.until(async () => (await c.api('tasks/' + task.id)).status === 'completed');
  return task;
}
const openSession = task => startup + 'tap=巡查会话~·~已完成 until=session:true,task_id:' + task.id +
  ',status:completed wait=450 tap=定时任务|top until=schedule_open:true,schedule_scope:' + task.id + ' ';

function scheduleData(bound) {
  return {
    name: bound ? '会话巡查' : '独立简报',
    prompt: bound ? 'fixture-scheduled-turn' : 'fixture-brief',
    shot: bound ? 'session-' : 'bot-',
  };
}

async function editor(c, bound) {
  const task = bound ? await session(c) : null;
  const start = task ? openSession(task) : startup +
    'tap=Cala~Bot until=bot:true,bot_pane:Pulse wait=550 tap=定时任务 until=bot_pane:Schedules ';
  const {name,prompt,shot} = scheduleData(bound);
  const scope = task ? '?task=' + task.id : '';
  const list = async () => (await c.api(route + scope)).items;
  let saved;
  const probes = [];
  const steps = [
    start, 'until=schedule_count:0 tap=新建定时任务|top until=bot_edit:true,schedule_rule:work,schedule_follow:' + bound,
    'text=' + name, 'tap=重复 key=end key=up key=up key=enter until=schedule_rule:every,bot_next:true',
    // Tab from repeat to minutes and then to the prompt.
    'key=tab key=cmd-a text=0 until=bot_next:false,bot_valid:false',
    'key=cmd-a text=5 until=bot_next:true key=tab text=' + prompt,
    'until=bot_valid:true', shot + 'interval', 'tap=保存 until=bot_edit:false,bot_writing:false,schedule_count:1 probe=created',
    'tap=' + name, 'tap=编辑任务 until=bot_edit:true,schedule_rule:every,bot_valid:true,schedule_follow:' + bound,
    'tap=重复 key=end key=enter until=schedule_rule:cron key=tab', input(c,'invalid','0 9 * *'),
    'until=schedule_preview_error:true,bot_next:false,bot_valid:false', shot + 'cron-error',
    'key=cmd-a', input(c,'cron',cron), 'until=schedule_preview_error:false,bot_next:true,bot_valid:true',
    shot + 'cron', 'tap=保存 until=bot_edit:false,bot_writing:false probe=edited',
    'tap=编辑任务 until=schedule_rule:cron,bot_valid:true key=cmd-a text=未保存 tap=取消 until=bot_edit:false',
    'tap=删除 until=bot_remove:true tap=取消 until=bot_remove:false probe=cancelled',
    'tap=删除 until=bot_remove:true tap=确认删除 until=bot_writing:false,schedule_count:0', shot + 'removed',
  ];
  if (bound) steps.push('key=escape until=schedule_open:false expect=session:true,task_id:' + task.id);
  await native(c, steps.join(' ').trim().split(/\s+/), async stage => {
    probes.push(stage);
    const rows = await list();
    assert.equal(rows.length,1);
    const [plan] = rows;
    assert.equal(plan.task,task?.id ?? null);
    assert.equal(plan.name,name);
    assert.equal(plan.prompt,prompt);
    assert.equal(plan.enabled,true);
    assert.ok(plan.next > 0);
    assert.deepEqual(plan.rule,stage === 'created' ? {every:5} : {cron});
    if (stage === 'created') saved = plan;
    else {
      assert.equal(plan.id,saved.id);
      if (stage === 'cancelled') assert.equal(plan.updated,saved.updated);
      saved = plan;
    }
  });
  assert.deepEqual(probes,['created','edited','cancelled']);
  assert.deepEqual(saved.rule,{cron});
  assert.deepEqual((await c.api(route)).items,[]);
}

async function queue(c) {
  const task = await session(c);
  const plan = await c.api(route,{task:task.id,name:'三组巡查',prompt:'fixture-scheduled-chat',rule:{every:5}});
  const current = () => c.api(route + '/' + plan.id);
  // The board reports status. Only task details and metrics identify the scheduled turn.
  const metrics = async () => (await c.api('tasks/' + task.id + '?metrics=true')).session;
  let scheduledTurn;
  const steps = [
    openSession(task), 'until=schedule_count:1 tap=三组巡查 tap=立即运行',
    'until=schedule_open:false,status:running,task_id:' + task.id + ' probe=running',
    'wait=480 click=1116,774', input(c,'request',request), 'key=enter',
    'until=queue:1,draft:0,status:running session-scheduled-queue probe=queued',
    'until=queue:0,status:completed,active_schedule:null,error:false session-scheduled-done',
  ];
  await native(c, steps.join(' ').trim().split(/\s+/), async stage => {
    if (stage === 'running') {
      const session = await c.until(async () => {
        const s = await metrics();
        return s.active_turn_id && s;
      });
      assert.equal(session.active_schedule,plan.id);
      scheduledTurn = session.active_turn_id;
      return;
    }
    assert.equal(stage,'queued');
    const prefs = JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
    assert.deepEqual(prefs.queue.filter(m=>m.task===task.id).map(m=>m.text),[request]);
    const held = await current();
    assert.equal(held.busy,true);
    assert.deepEqual(held.rule,{every:5});
    const session = await metrics();
    assert.equal(session.active_schedule,plan.id);
    assert.ok(scheduledTurn);
    assert.equal(session.active_turn_id,scheduledTurn);
    // Release the fixture only after verifying Enter did not steer the scheduled turn.
    await c.api('tasks/' + task.id + '/steer',{prompt:'report progress',expected_turn_id:session.active_turn_id});
  }, {queue_default:false});
  assert.equal((await metrics()).active_schedule,undefined);
  assert.deepEqual((await current()).rule,{every:10});
  const runs = (await c.api(route + '/' + plan.id + '/runs')).items;
  assert.equal(runs.length,1);
  assert.equal(runs[0].task,task.id);
  assert.equal(runs[0].state,'idle');
  const turns = (await c.api('events?task_id=' + task.id)).events.filter(e=>e.kind==='started');
  assert.equal(turns.at(-2).payload.schedule,plan.id);
  assert.equal(turns.at(-1).payload.schedule,undefined);
  assert.equal(turns.at(-1).payload.prompt,request);
  assert.equal(turns.filter(e=>e.payload.prompt===request).length,1);
}

async function reference(ctx, bound) {
  const {electron} = require('./electron.cjs');
  const task = bound ? await session(ctx) : null;
  const {name,prompt,shot:prefix} = scheduleData(bound);
  await electron(ctx,async ({page,one,open,shot}) => {
    await open(process.env.THEME || 'light');
    if (task) {
      const card = page.locator('[id="topic-' + task.topic_id + '"]');
      await card.locator('.execution-title').waitFor();
      const link = card.locator('.execution-task-link[data-board-task="' + task.id + '"]');
      if (!await link.isVisible()) await card.locator('.execution-title').click();
      await link.click();
      await one('.session-toolbar .schedule-clock').click();
    } else {
      await one('.bot-trigger').click();
      await one('.bot-overview-title [data-pane=schedules]').click();
    }
    const panel = page.locator(bound ? '.schedule-pop' : '.bot-tools');
    const header = panel.locator(bound ? '.schedule-pop-head' : '.bot-collection-head');
    await header.getByRole('button',{name:'新建定时任务',exact:true}).click();
    const form = panel.locator('.schedule-form-shell');
    const repeat = form.locator('.schedule-time-row select');
    const save = form.locator('[type=submit]:enabled');
    await form.locator('input[maxlength="120"]').fill(name);
    await repeat.selectOption('every');
    const minutes = form.locator('input[type=number]');
    await minutes.fill('0');
    await form.locator('[type=submit]:disabled').waitFor();
    await minutes.fill('5');
    await form.locator('textarea').fill(prompt);
    await save.waitFor();
    await shot(prefix+'interval');
    await save.click();

    await panel.locator('.schedule-row-btn').filter({hasText:name}).click();
    const detail = panel.locator('.schedule-detail-shell');
    const edit = detail.locator('.schedule-actions .bot-secondary');
    await edit.click();
    await repeat.selectOption('cron');
    const expression = form.locator('.schedule-time-row input[type=text]');
    await expression.fill('0 9 * *');
    await form.getByRole('alert').waitFor();
    await shot(prefix+'cron-error');
    await expression.fill(cron);
    await save.waitFor();
    await shot(prefix+'cron');
    await save.click();

    await detail.locator('.schedule-spec-value').filter({hasText:cron}).waitFor();
    await edit.click();
    await form.locator('input[maxlength="120"]').fill('未保存');
    await form.getByRole('button',{name:'取消',exact:true}).click();
    const remove = detail.locator('.schedule-icon-danger');
    await remove.click();
    await detail.getByRole('button',{name:'取消',exact:true}).click();
    await remove.click();
    await detail.getByRole('button',{name:'确认删除',exact:true}).click();
    await panel.locator('.bot-schedule').waitFor({state:'hidden'});
    await panel.locator('button.bot-primary').filter({hasText:'新建定时任务'}).waitFor();
    await shot(prefix+'removed');
  });
}

async function project(c) {
  const board = await c.api('workspace/spaces/personal/snapshot?cards=true');
  const id = board.projects.find(p => p.name === 'Checkout').id;
  const list = async () => (await c.api('schedules?project=' + id)).items;
  const steps = [
    startup, 'until=connected:true project-board tap=Checkout until=scoped:true wait=420 project-actions',
    'button=雷达 tap=定时任务 button=新建定时任务 tap=返回看板 button=雷达 tap=定时任务 wait=420 project-empty',
    'tap=新建定时任务 until=bot_edit:true text=三组巡查 key=tab text=fixture-brief project-editor',
    'tap=继续会话 until=bot_valid:true project-continue tap=保存 until=bot_edit:false,plan_count:1,plan_name:三组巡查',
    'project-plans tap=暂停~·~三组巡查 until=plan_enabled:false tap=立即运行',
    'until=plan_state:idle,plan_enabled:false project-result tap=运行历史 until=plan_history:true,plan_runs:1,plan_state:idle',
    'tap=执行参数 project-history tap=查看这一轮 until=session:true,status:completed project-turn',
    'tap=三组巡查|right until=session:false,plan_name:三组巡查,plan_runs:1',
  ];
  await native(c,steps.join(' ').trim().split(/\s+/));
  const [plan] = await list();
  assert.equal(plan.owner,'project');
  assert.equal(plan.execution,'continue_session');
  assert.equal(plan.enabled,false);
  assert.ok(plan.target_task);
  const {items} = await c.api('schedule-runs?project=' + id);
  assert.equal(items.length,1);
  assert.equal(items[0].task,plan.target_task);
}
async function sources(c) {
  const task = await session(c);
  const plan = await c.api('schedules', {task:task.id,name:'评审提醒',prompt:'跟进评审结论',rule:{every:30}});
  const project = plan.project;
  const create = (name, params, every) => c.api('schedules', {
    project, name, prompt:'检查支付、退款和对账三组任务的新失败，列出需要跟进的订单。', rule:{every}, ...params
  });
  const external = await create('支付链路巡查',{execution:'continue_session',target_task:task.id},10);
  await create('整理发布说明',{execution:'new_session',topic:task.topic_id},20);
  await create('同步夜间集成测试结果到发布记录',{execution:'new_session'},60);
  for (let i=1; i<=42; i++) {
    await create('归档核对 '+i,{execution:'new_session',enabled:false},60+i);
  }
  const steps = [
    openSession(task), 'until=schedule_count:2 session-groups tap=支付链路巡查',
    'until=plan_name:支付链路巡查,plan_count:40 project-mixed',
    'move=455,595 wait=300 scroll=-160,455,595 wait=500 project-page-two until=plan_count:46',
    'tap=编辑 until=bot_edit:true,bot_valid:true key=cmd-a text=支付链路复查 tap=保存',
    'until=plan_name:支付链路复查,bot_edit:false tap=运行历史 until=plan_history:true',
    'tap=失败 tap=近~7~天 project-filter',
  ];
  await native(c,steps.join(' ').trim().split(/\s+/));
  const current = await c.api('schedules/'+external.id);
  assert.equal(current.target_task,task.id);
  assert.equal(current.name,'支付链路复查');
}
const cases = {project,sources,botInterval:c=>editor(c,false),sessionInterval:c=>editor(c,true),queue,crossSpace,archivedTarget};
if (require.main===module) (async()=>{
  if (process.argv[2]==='reference') {
    for (const bound of [true,false]) await withCore(ctx=>reference(ctx,bound));
    return;
  }
  for (const [name,test] of Object.entries(cases)) {
    if (process.argv.length>2 && !process.argv.includes(name)) continue;
    await withCore(test);
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

// Each launch starts in the personal Space with the same isolated Core.
function openGlobalPlan(plan) {
  return (startup + 'tap=Cala~Bot until=bot:true,bot_pane:Pulse wait=550 tap=定时任务 until=bot_pane:Schedules ' +
    (plan.archived ? 'tap=已归档|right ' : 'until=schedule_count:1 ') +
    'tap=' + plan.name + ' until=bot_detail:1').split(/\s+/);
}
async function crossSpace(c) {
  const space = await c.api('spaces',{name:'验收空间',icon:'⛵'});
  const project = await c.api('projects',{space_id:space.id,name:'巡查验收'});
  const {task} = await c.api('topics/start',{
    project_id:project.id,title:'跨空间巡查',prompt:'开始巡查',agent:'codex',
  });
  await c.until(async () => (await c.api('tasks/'+task.id)).status==='completed');
  const plan = await c.api(route,{task:task.id,name:'跨空间计划',prompt:'fixture-scheduled-turn',rule:{every:60}});
  assert.equal(plan.space,space.id);
  const visit = async (action,extra='') => native(c,[...openGlobalPlan(plan),action,
    'until=session:true,task_id:'+task.id+',error:false,bot_error:false'+extra],null,{space:'personal'});
  await visit('tap='+plan.taskName.replaceAll(' ','~'));
  await visit('tap=立即运行');
  const runs = async () => (await c.api(route+'/'+plan.id+'/runs')).items;
  const run = await c.until(async () => (await runs()).find(r=>r.state==='idle'));
  assert.equal(run.task,task.id);
  assert.ok(run.start>0);
  await visit('tap=已完成|right',',hit:true');
  assert.deepEqual((await runs()).map(r=>r.start),[run.start]);
}

async function archivedTarget(c) {
  const task = await session(c);
  const plan = await c.api(route,{task:task.id,name:'原巡查计划',prompt:'巡查',rule:{every:60}});
  await c.api('topics/'+plan.topic+'/archive',{});
  // Identical titles must not steal the selection from the original Topic on page two.
  for(let i=0;i<50;i++){
    const row=await c.api('topics',{project_id:plan.project,title:'巡查会话',prompt:'巡查'});
    await c.api('topics/'+row.id+'/archive',{});
  }
  const archived=await c.api(route+'/'+plan.id);
  assert.equal(archived.archived,true);
  await native(c,[...openGlobalPlan(archived),'tap='+archived.taskName.replaceAll(' ','~'),
    'until=archive_rows:51,archive_selected:50,archive_topic:'+plan.topic+',archive_error:false']);
}
