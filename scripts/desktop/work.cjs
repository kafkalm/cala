// Match operation counts and start-to-start periods without relying on a
// visible display. Measure driver round trips to observable UI state, not
// monitor refresh time. Electron uses CDP and GPUI uses the capture pipe.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const fs = require('node:fs');
const path = require('node:path');
const {createInterface} = require('node:readline');
const {setTimeout: wait} = require('node:timers/promises');
const {withCore,scrollbarArgs} = require('./core.cjs');
const {electron} = require('./electron.cjs');
const {longSession} = require('./performance.cjs');
const {sampleCPU,delta} = require('./interaction.cjs');

const turns = Number(process.env.TURNS || 120);
const period = 34;
const pause = Number(process.env.IDLE_MS || 18000);
const trials = Number(process.env.TRIALS || 3);
const input = '核对第7行Cala'.repeat(10);
const results = [];
const cpu = (c, ids) => sampleCPU(ids.filter(pid => pid !== c.corePid),c.corePid);

async function actions(c, record, ids, driver) {
  record.window = await driver.window();
  const idle = cpu(c,ids);
  await wait(pause);
  record.idle = delta(idle,cpu(c,ids));
  for (const op of ['up','down','typing']) {
    if (op === 'typing') await driver.focus();
    const start = cpu(c,ids);
    const times = [];
    const n = op === 'typing' ? input.length : 90;
    for (let index=0; index<n; index++) {
      const t = performance.now();
      await driver.event(op,index);
      times.push(performance.now()-t);
      const gap = period - (performance.now()-t);
      if (gap>0) await wait(gap);
    }
    const stats = delta(start,cpu(c,ids));
    await wait(op==='up'?370:620);
    const check = await driver.check(op);
    record[op] = {n,...stats,check,inputMs:times};
  }
  record.endWindow = await driver.window();
}

async function gpui(c,record) {
  fs.writeFileSync(path.join(c.env.CALA_DATA_DIR,'desktop.json'),JSON.stringify({installed:true,theme:'light',locale:'zh-CN'}));
  const bin=path.join(c.root,'target',process.env.PROFILE,'examples','capture');
  const start=performance.now();
  const app=spawn(bin,[...scrollbarArgs(),'interactive=1'],{cwd:c.dir,env:c.env,stdio:['pipe','pipe','inherit'],timeout:180000});
  const closed=once(app,'close');
  const lines=createInterface({input:app.stdout})[Symbol.asyncIterator]();
  let anchor,focus;
  async function step(command) {
    if(command)app.stdin.write(command+'\n');
    for(;;){
      const {done,value}=await lines.next();
      assert(!done,'GPUI closed before responding');
      if(value.startsWith('anchor '))anchor=JSON.parse(value.split(' ')[2]);
      if(value.startsWith('active '))focus={active:value.includes('active true'),visible:value.includes('visible true')};
      if(value.startsWith('ASSERT FAILED'))throw Error(value.split(', view ')[0]);
      if(value.startsWith('ready '))return JSON.parse(value.slice(6));
    }
  }
  try {
    let state=await step();
    while(!state?.connected)state=await step('wait=16');
    record.boardMs=performance.now()-start;
    await step('wait=1320 click=65,354 wait=380');
    const opened=performance.now();
    state=await step('click=1150,302 wait=0');
    while(!state.session||state.turns<1||state.status!=='completed')state=await step('wait=16');
    record.openMs=performance.now()-opened;
    await step('wait=1400 wait=620 anchor=end expect=draft:0');
    const end=anchor;
    await actions(c,record,[app.pid],{
      async window(){await step('window=state');return focus},
      async focus(){await step('click=1367,773 wait=320 expect=draft:0')},
      async event(op,i){
        if(op==='typing'){
          const state=await step('text='+input[i]+' window=draw');
          assert.equal(state.draft,i+1);
        }else {
          // The outer loop paces both clients. Disable the capture helper's
          // delay between scroll steps, including after a single wheel tick.
          await step('scroll='+(op==='up'?1:-1)+',1180,436,86,0');
        }
      },
      async check(op){
        if(op==='typing')return (await step('expect=draft:'+input.length)).draft;
        await step('wait=0 anchor='+(op==='up'?'page':'end'));
        if(op==='up'){assert(!anchor[2]);assert.notEqual(anchor[0],end[0])}
        else assert.equal(anchor[0],end[0]);
        return anchor;
      }
    });
    app.stdin.end('exit\n');
    const [code]=await closed;
    assert.equal(code,0);
  }finally{
    if(app.exitCode===null&&app.signalCode===null){app.kill();await closed}
  }
}

async function chromium(c,record){
  const start=performance.now();
  await electron(c,async({app,page,one})=>{
    await one('.board-task-link').waitFor();
    record.boardMs=performance.now()-start;
    await wait(1320);
    await page.locator('.project-name').filter({hasText:/^Checkout$/}).first().click();
    await wait(380);
    const now=performance.now();
    await one('[data-stage=SHIPPED] .board-task-link').click();
    await page.getByText('核对退款记录 #'+turns,{exact:true}).last().waitFor();
    record.openMs=performance.now()-now;
    await wait(2020);
    const ids=await app.evaluate(({app})=>app.getAppMetrics().map(p=>p.pid));
    await actions(c,record,ids,{
      window:()=>page.evaluate(()=>({active:document.hasFocus(),visible:document.visibilityState==='visible'})),
      async focus(){await one('.session-compose textarea').focus();await wait(320)},
      async event(op,i){
        const n=await page.evaluate(({op,char})=>{
          const el=document.querySelector('.session-scroll');
          if(op==='typing'){
            const field=document.querySelector('.session-compose textarea');
            if(document.activeElement!==field||!document.execCommand('insertText',false,char))throw Error('no focus');
            field.getBoundingClientRect();
            return field.value.length;
          }
          el.scrollBy(0,op==='up'?-86:86);
          return el.scrollTop;
        },{op,char:input[i]});
        if(op==='typing')assert.equal(n,i+1);
      },
      async check(op){
        if(op==='typing'){
          const value=await one('.session-compose textarea').inputValue();
          assert.equal(value,input);
          return value.length;
        }
        const pos=await page.evaluate(()=>{
          const s=document.querySelector('.session-scroll');
          return {top:s.scrollTop,bottom:s.scrollHeight-s.scrollTop-s.clientHeight};
        });
        assert(op==='up'?pos.bottom>200:Math.abs(pos.bottom)<=1,JSON.stringify(pos));
        return pos;
      }
    });
  });
}

async function run(c){
  await longSession(c,turns);
  for(let trial=1;trial<=trials;trial++)for(const client of trial%2?['GPUI','Electron']:['Electron','GPUI']){
    const t={trial,client};
    const ctx={...c,dir:fs.mkdtempSync(path.join(c.dir,'work-'))};
    await (client==='GPUI'?gpui:chromium)(ctx,t);
    results.push(t);
    console.log(trial,client,'idle',t.idle.clientPct.toFixed(2),'scroll CPU ms',t.up.clientMs+t.down.clientMs,
      'draft',t.typing.check,'p95 ms',[...t.typing.inputMs].sort((a,b)=>a-b)[Math.ceil(.95*input.length)-1].toFixed(2),t.window,t.endWindow);
    fs.writeFileSync(path.join(c.out,'work.json'),JSON.stringify({turns,period,pause,results},null,2));
  }
}
process.env.PROFILE=process.env.PROFILE||'release';
process.env.CALA_DESKTOP_BENCH='1';
withCore(run).catch(e=>{console.error(e);process.exitCode=1});

