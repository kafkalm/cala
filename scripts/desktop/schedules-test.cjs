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

async function editor(c, bound) {
  const task = bound ? await session(c) : null;
  const start = task ? openSession(task) : startup +
    'click=1355,30 until=bot:true,bot_pane:Pulse wait=550 tap=定时任务 until=bot_pane:Schedules ';
  const name = bound ? '会话巡查' : '独立简报';
  const prompt = bound ? 'fixture-scheduled-turn' : 'fixture-brief';
  const scope = task ? '?task=' + task.id : '';
  const list = async () => (await c.api(route + scope)).items;
  const shot = bound ? 'session-' : 'bot-';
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
  const steps = [
    openSession(task), 'until=schedule_count:1 tap=三组巡查 tap=立即运行',
    'until=schedule_open:false,status:running,active_schedule:' + plan.id + ',task_id:' + task.id,
    'wait=480 click=1150,817', input(c,'request',request), 'key=enter',
    'until=queue:1,draft:0,status:running session-scheduled-queue probe=queued',
    'until=queue:0,status:completed,active_schedule:null,error:false session-scheduled-done',
  ];
  await native(c, steps.join(' ').trim().split(/\s+/), async stage => {
    assert.equal(stage,'queued');
    const prefs = JSON.parse(fs.readFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json')));
    assert.deepEqual(prefs.queue.filter(m=>m.task===task.id).map(m=>m.text),[request]);
    const held = await current();
    assert.equal(held.busy,true);
    assert.deepEqual(held.rule,{every:5});
    const {session} = await c.api('tasks/' + task.id + '?metrics=true');
    assert.equal(session.active_schedule,plan.id);
    // Release the fixture only after verifying Enter did not steer the scheduled turn.
    await c.api('tasks/' + task.id + '/steer',{prompt:'report progress',expected_turn_id:session.active_turn_id});
  }, {queue_default:false});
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

const cases = {botInterval:c=>editor(c,false),sessionInterval:c=>editor(c,true),queue,crossSpace,archivedTarget};
if (require.main===module) (async()=>{
  for (const [name,test] of Object.entries(cases)) {
    if (process.argv.length>2 && !process.argv.includes(name)) continue;
    await withCore(test);
    console.log('PASS',name);
  }
})().catch(e=>{console.error(e);process.exitCode=1});

// Each launch starts in the personal Space with the same isolated Core.
function openGlobalPlan(plan) {
  return (startup + 'click=1355,30 until=bot:true,bot_pane:Pulse wait=550 tap=定时任务 until=bot_pane:Schedules ' +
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
