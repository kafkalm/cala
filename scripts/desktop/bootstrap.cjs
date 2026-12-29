// Run a relocated package with an empty home. Check the Core it starts, then
// restart the client while the same Core is still alive. Uses a private port.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const {createHash} = require('node:crypto');
const path = require('node:path');
const net = require('node:net');
const http = require('node:http');
const { once } = require('node:events');
const { spawn, execFileSync } = require('node:child_process');
const { setTimeout: wait } = require('node:timers/promises');
const { isolated } = require('./core.cjs');

async function listen(server) {
  server.listen(0, '127.0.0.1');
  await once(server,'listening');
  return 'http://127.0.0.1:' + server.address().port;
}
function processes(group) {
  const rows=execFileSync('ps',['-ax','-o','pgid=,pid=,ppid=,stat=,comm='],{encoding:'utf8'}).trim().split('\n');
  return rows.map(line=>line.trim().split(/\s+/))
    .filter(r=>+r[0]===group&&!r[3].startsWith('Z'))
    .map(([pg,pid,ppid,,...exe])=>[pg,pid,ppid,path.basename(exe.join(' '))]);
}
function signal(pid) {
  try { process.kill(pid, 'SIGTERM'); }
  catch(e) { if(e.code!=='ESRCH') throw e; }
}
async function browser(dir,api,group,corePid) {
  const server=http.createServer((_,res)=>{
    res.setHeader('Content-Type','text/html; charset=utf-8');
    res.end('<label>Title<input></label><button onclick="document.querySelector(\'output\').textContent=document.querySelector(\'input\').value">Save</button><output></output>');
  });
  const workdir=path.join(dir,'project');
  fs.mkdirSync(workdir);
  const project=await api('projects',{name:'Packaging',workdir});
  const topic=await api('topics',{project_id:project.id,title:'Private'});
  const task=await api('tasks',{topic_id:topic.id,prompt:'Local browser check',title:'Local'});
  const route='tasks/'+task.id+'/browser';
  try {
    await api(route+'/open',{url:await listen(server)});
    // Check the script path on the worker only. A source checkout may be
    // present on the build machine, and could silently mask missing resources.
    const workers=processes(group).filter(r=>r[2]===corePid);
    assert.ok(workers.some(r=>execFileSync('ps',['-ww','-p',r[1],'-o','args='],{
      encoding:'utf8'}).includes('/Resources/browser/worker.mjs')),'Package worker missing');
    await api(route+'/fill',{role:'textbox',name:'Title',value:'Cala 桌面端'});
    await api(route+'/click',{role:'button',name:'Save'});
    assert.match((await api(route+'/snapshot',{})).snapshot,/Cala 桌面端/);
    const image=await api(route+'/screenshot',{});
    assert.ok(image.data?.startsWith('iVBORw0KGgo'));
  } finally {
    server.close();
    await api(route,null,'DELETE').catch(()=>{});
  }
}
isolated(async({dir,env,out,root,until})=>{
  const mac=process.platform==='darwin';
  const bin=process.env.CALA_TEST_DESKTOP_BIN||process.env.CALA_X11_TEST_BIN||path.join(root,'.cala/delivery/Cala GPUI.app/Contents/MacOS/cala-desktop');
  assert.ok(path.isAbsolute(bin)&&fs.existsSync(bin));
  const cli=path.join(path.dirname(bin),'cala');
  for(const key of ['CALA_TOKEN','CALA_BROWSER_WORKER','CALA_TEST_BOT_THREAD','CALA_TEST_README','CALA_CODEX_BIN'])delete env[key];
  const socket=net.createServer();
  env.CALA_URL=await listen(socket);
  await new Promise(resolve=>socket.close(resolve));
  if(mac)env.PATH='/usr/bin:/bin:/usr/sbin:/sbin';
  const groups=[];
  const metrics={};
  const launch=()=>{
    const app=spawn(bin,[],{env,cwd:dir,stdio:'ignore',detached:true});
    assert.ok(app.pid>1);
    const done=once(app,'close');
    groups.push(app.pid);
    return {app,done};
  };
  const file=path.join(env.CALA_DATA_DIR,'token');
  const running=()=>fetch(env.CALA_URL+'/health',{signal:AbortSignal.timeout(900)})
    .then(r=>r.ok||r.status===401).catch(()=>false);
  async function api(route,body,method=body?'POST':'GET') {
    const r=await fetch(env.CALA_URL+'/v1/'+route,{method,headers:{
      Authorization:'Bearer '+fs.readFileSync(file,'utf8').trim(),'Content-Type':'application/json'},
      body:body?JSON.stringify(body):undefined,signal:AbortSignal.timeout(30000)});
    assert.ok(r.ok,route+' '+r.status);
    const text=await r.text();
    return text?JSON.parse(text):null;
  }
  try {
    const start=performance.now();
    const first=launch();
    await until(async()=>{
      if(first.app.exitCode!==null||first.app.signalCode!==null) throw Error('Client exited '+(first.app.exitCode??first.app.signalCode));
      return fs.existsSync(file)&&await running();
    }).catch(e=>{
      const log=path.join(env.CALA_DATA_DIR,'core.log');
      const startup=fs.existsSync(log)?fs.readFileSync(log,'utf8'):'';
      const state=!fs.existsSync(log)?'no Core log':startup.match(/listening on 127\.0\.0\.1:\d+/)?.[0]||('startup failure ('+startup.length+' bytes)');
      throw Error(e.message+' · '+state+' · token file '+fs.existsSync(file));
    });
    metrics.coreReadyMs=Math.round(performance.now()-start);
    const core=processes(first.app.pid).find(r=>r.at(-1).endsWith('cala-core'));
    assert.equal(Number(core?.[2]),first.app.pid,'Expected a Core spawned by this package');
    const spaces=await api('spaces');
    assert.ok(spaces.length);
    const fromCli=JSON.parse(execFileSync(cli,['--json','space','list'],{cwd:dir,env,encoding:'utf8',timeout:8000,stdio:['ignore','pipe','ignore']}));
    assert.deepEqual(fromCli,spaces);
    metrics.cli=true;
    await wait(2100);
    assert.equal(first.app.exitCode,null);
    assert.equal(first.app.signalCode,null);
    first.app.kill();
    await first.done;
    assert.ok(await running());
    const second=launch();
    await wait(2300);
    assert.equal(second.app.exitCode,null);
    assert.equal(second.app.signalCode,null);
    assert.equal(processes(second.app.pid).filter(r=>r.at(-1).endsWith('cala-core')).length,0);
    assert.ok(processes(first.app.pid).some(r=>r[1]===core[1]));
    assert.deepEqual(await api('spaces'),spaces);
    metrics.coreReused=true;
    if(env.CALA_CHROMIUM_BIN) {
      await browser(dir,api,first.app.pid,core[1]);
      metrics.browser=true;
    }
    second.app.kill();
    await second.done;
  } finally {
    for(const group of groups.reverse()) if(processes(group).length) signal(-group);
    await until(async()=>!await running() && groups.every(g=>!processes(g).some(r=>r.at(-1).startsWith('cala-'))));
  }
  metrics.stopped=true;
  metrics.sha256={};
  for(const file of [bin,path.join(path.dirname(bin),'cala-core')]){
    metrics.sha256[path.basename(file)]=createHash('sha256').update(fs.readFileSync(file)).digest('hex');
  }
  fs.writeFileSync(path.join(out,'bootstrap.json'),JSON.stringify(metrics)+'\n');
  console.log('PASS',metrics);
}).catch(e=>{console.error(e.message);process.exitCode=1;});
