// macOS. Look up distinct historical messages repeatedly in the same desktop
// process. The two clients share events but never a profile or a running Agent.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {setTimeout: wait} = require('node:timers/promises');
const {withCore} = require('./core.cjs');
const {native} = require('./native.cjs');
const {electron} = require('./electron.cjs');
const {footprintSeries} = require('./performance.cjs');

const count = Number(process.env.DIFFERENT || 30);
const passes = Number(process.env.PASSES || 3);
const trials = Number(process.env.TRIALS || 3);
const rest = Number(process.env.CLOSE_MS || 300000);
const turns = Number(process.env.HISTORY_TURNS || 8);
const result = {count, passes, trials, rest, turns, runs:[]};
process.env.PROFILE ||= 'release';
process.env.CALA_DESKTOP_BENCH = '1';
process.env.EMPTY = '1';

async function populate(c) {
  const workdir = path.join(c.dir,'Checkout');
  fs.mkdirSync(workdir);
  const project = await c.api('projects',{workdir, name:'Checkout', space_id:'personal'});
  const visits = [];
  for(let i=0;i<count;i++) {
    const title = '核对客户退款进度 ' + (i+1);
    const {task} = await c.api('topics/start',{project_id:project.id,title,prompt:title,agent:'codex'});
    const complete = async () => {
      for(let n=0;n<400;n++) {
        const {status} = await c.api('tasks/'+task.id);
        if(status==='completed')return;
        assert.notEqual(status,'failed');
        await wait(40);
      }
      throw Error('History fixture did not complete');
    };
    await complete();
    const number = 7800000 + 100*i;
    for(let k=0;k<turns;k++){
      await c.api('tasks/'+task.id+'/reply',{prompt:'核对退款记录 #'+(number+k),expected_idle:true});
      await complete();
    }
    const query = String(number);
    const {items} = await c.api('spaces/personal/archive?kind=task&q='+query);
    assert.equal(items.length,1);
    assert.ok(items[0].event_id);
    visits.push({query, task:task.id, event:items[0].event_id});
    if(visits.length%5===0)console.log('Prepared',visits.length,'sessions');
  }
  const snap = await c.until(async () => {
    const s=await c.api('workspace/spaces/personal/snapshot?cards=true');
    return s.tasks.length===count && s.topics.every(t=>t.status==='done') && s;
  });
  await c.api('tasks/read',Object.fromEntries(snap.tasks.filter(t=>t.unread_event).map(t=>[t.id,t.unread_event])));
  return visits;
}

function itinerary(visits) {
  const steps = [['wait',2600], ['mark','board'], ['wait',6300]];
  for(let i=1;i<=passes;i++){
    steps.push(['mark','start'+i]);
    for(const visit of visits)steps.push(['visit',visit]);
    steps.push(['mark','closed'+i],['wait',i===passes ? rest : 6300]);
  }
  steps.push(['mark','end']);
  return steps;
}

async function gpui(c, steps, stamp) {
  const commands = [];
  for (const [kind,v] of steps) {
    if (kind!=='visit') commands.push(kind+'='+v);
    else commands.push('key=cmd-k','wait=340','until=goto:true','text='+v.query,'wait=630',
      'until=snippets:1','key=up','expect=goto_active:Task','key=enter','wait=840',
      'until=task_id:'+v.task+',find_open:false,find_event:'+v.event+',hit:true,error:false',
      'click=995,86','move=5,3','until=session:false','wait=540');
  }
  await native({...c,timeout:1800000},commands,stamp);
}

async function chromium(c, steps, stamp) {
  await electron({...c,dir:fs.mkdtempSync(path.join(c.dir,'lookup-'))},async({app,page,open,one})=>{
    await open();
    const pid=app.process().pid;
    const chat = one('.session-scroll:visible');
    for (const [kind, v] of steps) {
      if (kind==='mark') stamp(v,pid);
      if (kind==='wait') await wait(v);
      if (kind==='visit') {
        await page.keyboard.press('Meta+k');
        await wait(340);
        await one('.goto-command input').waitFor();
        await page.keyboard.insertText(v.query);
        await wait(630);
        const match=page.locator('.goto-copy small').filter({hasText:v.query});
        await match.waitFor();
        await page.keyboard.press('ArrowUp');
        await page.keyboard.press('Enter');
        await wait(840);
        await chat.getByText('核对退款记录 #'+v.query,{exact:true}).first().waitFor();
        await chat.locator('mark.goto-match').filter({hasText:v.query}).first().waitFor();
        assert.equal(await page.locator('.session-find input').count(),0);
        await one('.session-back').click();
        await chat.waitFor({state:'hidden'});
        await page.mouse.move(5,3);
        await wait(540);
      }
    }
  });
}

withCore(async c=>{
  const visits=await populate(c);
  const steps=itinerary(visits);
  for(let trial=1;trial<=trials;trial++) {
    for(const client of trial%2 ? ['GPUI','Electron'] : ['Electron','GPUI']) {
      const run = client==='GPUI' ? gpui : chromium;
      const trace = await footprintSeries(c,client,stamp=>run(c,steps,stamp));
      assert.equal(Object.keys(trace.markers).length,passes*2+2);
      result.runs.push({client,trial,...trace});
      fs.writeFileSync(path.join(c.out,'history.json'),JSON.stringify(result)+'\n');
      console.log('Measured',client,trial,count*passes,'visits',trace.samples.length,'samples');
    }
  }
  const snap=await c.api('workspace/spaces/personal/snapshot?cards=true');
  assert.equal(snap.tasks.length,count);
  assert.ok(snap.tasks.every(t=>t.status==='completed'));
}).catch(error=>{console.error(error);process.exitCode=1});

