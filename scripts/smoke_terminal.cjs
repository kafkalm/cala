// Two isolated Cores, real local and paired PTYs. Run with Node 22+ on Unix.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {once} = require('node:events');
const {setTimeout:delay} = require('node:timers/promises');
const root = path.resolve(__dirname,'..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(),'cala-term-'));
const children = [];

async function host(name,env={}) {
  const token = crypto.randomUUID();
  const child = spawn(path.join(root,'target/debug/cala-core'),[],{
    env:{...process.env,CALA_LISTEN:'127.0.0.1:0',CALA_DEVICE_NAME:name,CALA_TOKEN:token,
      CALA_DATA_DIR:path.join(dir,name),CALA_CODEX_BIN:path.join(root,'scripts/fixtures/codex.py'),SHELL:'/bin/sh',...env}
  });
  children.push(child);
  // A stderr chunk can end mid-address, even after just "127".
  const lines = require('node:readline').createInterface({input:child.stderr});
  let base;
  for await (const line of lines) {
    const address = line.match(/listening on (\S+)/);
    if(address) { base = 'http://'+address[1]; break; }
  }
  assert.ok(base,'Core failed to start');
  async function api(route,body) {
    const response = await fetch(base+route,{method:body?'POST':'GET',
      headers:{Authorization:'Bearer '+token,'Content-Type':'application/json',...(route.endsWith('/processes/stop')?{'Idempotency-Key':crypto.randomUUID()}:{})},body:JSON.stringify(body)});
    const data = await response.json();
    assert.ok(response.ok,JSON.stringify(data));
    return data;
  }
  return {base,token,api};
}

async function task({api}) {
  const project = await api('/v1/projects',{name:'Cala Test'});
  const topic = await api('/v1/topics',{project_id:project.id,title:'Worktree'});
  const item = await api('/v1/tasks',{topic_id:topic.id,title:'Verify terminal',prompt:'hello'});
  await api('/v1/tasks/'+item.id+'/run',{});
  for(let i=0;i<150;i++){
    const value=await api('/v1/tasks/'+item.id);
    if(value.status==='completed')return value;
    await delay(80);
  }
  throw Error('Task failed to complete');
}

async function open(client,route,resume) {
  const ticket=await client.api(route,{});
  const ws=new WebSocket(client.base.replace('http:','ws:')+ticket.path);
  ws.binaryType='arraybuffer';
  const data={ws,text:'',seq:resume?.seq??0};
  ws.onmessage=e=>{
    if(typeof e.data==='string'){Object.assign(data,JSON.parse(e.data));return}
    const seq=new DataView(e.data).getUint32(0);
    assert.equal(seq,data.seq+1);data.seq=seq;
    data.text+=Buffer.from(e.data,4).toString();
    ws.send(JSON.stringify({ack:seq}));
  };
  await once(ws,'open',{signal:AbortSignal.timeout(10000)});
  assert.equal((await fetch(client.base+ticket.path)).status,401);
  ws.send(JSON.stringify({cols:90,rows:30,resume:resume?.id,after:data.seq}));
  await until(()=>data.id||data.expired||data.error,data);
  assert.ok(!data.error,data.error);
  return data;
}

async function until(predicate,session) {
  for(let i=0;i<250;i++){if(predicate())return;await delay(30)}
  throw Error('Terminal timeout: '+JSON.stringify(session).slice(-450));
}

async function checkZsh(shell) {
  const dot=path.join(dir,'zsh config');
  fs.mkdirSync(dot);
  fs.writeFileSync(path.join(dot,'.zshenv'),'export ORDER=env\n');
  fs.writeFileSync(path.join(dot,'.zprofile'),'ORDER+=profile\n');
  const rc="ORDER+=rc\nPROMPT='ready-$ORDER> '\nsetopt promptsubst\n";
  fs.writeFileSync(path.join(dot,'.zshrc'),rc);
  const local=await host('zsh',{SHELL:shell,ZDOTDIR:dot});
  const item=await task(local);
  const route='/v1/tasks/'+item.id+'/terminal';
  const session=await open(local,route);
  await until(()=>session.text.includes('ready-envprofilerc> '),session);
  assert.ok(session.text.includes('\x1b]1337;CurrentDir='+item.worktree+'\x07'));
  session.ws.send(Buffer.from("mkdir 'two words' && cd 'two words'\r"));
  await until(()=>session.text.includes('CurrentDir='+item.worktree+'/two words\x07'),session);
  session.ws.send(Buffer.from("cd ..\r"));
  await until(()=>session.text.split('CurrentDir='+item.worktree+'\x07').length===3,session);
  session.ws.send(Buffer.from("echo --flag '中文'"));
  await until(()=>['32','35','33'].every(color=>session.text.includes('\x1b['+color+'m')),session);
  session.ws.send(Buffer.from('\x15cala_no_such_command'));
  await until(()=>session.text.includes('\x1b[31m'),session);
  session.ws.send(Buffer.from('\x15print -r -- "$ZDOTDIR" > result; exit\r'));
  await until(()=>'exit' in session,session);
  assert.equal(fs.readFileSync(path.join(item.worktree,'result'),'utf8').trim(),dot);
  assert.equal(fs.readFileSync(path.join(dot,'.zshrc'),'utf8'),rc);

  // An already loaded highlighter must keep its own styles.
  const plugin=path.join(root,'crates/cala-core/vendor/zsh-syntax-highlighting');
  fs.writeFileSync(path.join(dot,'.zshrc'),rc+"typeset -gA ZSH_HIGHLIGHT_STYLES\nZSH_HIGHLIGHT_STYLES[arg0]=fg=cyan\nsource \""+plugin+"/zsh-syntax-highlighting.zsh\"\n");
  const custom=await open(local,route);
  await until(()=>custom.text.includes('ready-envprofilerc> '),custom);
  custom.ws.send(Buffer.from('echo --flag'));
  await until(()=>custom.text.includes('\x1b[36m'),custom);
  assert.ok(!custom.text.includes('\x1b[35m'));
  custom.ws.send('"close"');
  console.log('PASS zsh startup, live ANSI styles, invalid input, existing plugin');
}

async function checkControls(client, prefix, item, session, shell, live, other) {
  const path = id => prefix+'/tasks/'+id+'/session/processes';
  const stop = (row, tree=false, force, id=item.id) => client.api(path(id)+'/stop',{
    pid:row.pid,target:tree?row.tree:row.stop,tree,force
  });
  const agent=live.find(row=>row.kind==='agent'&&row.parent===null);
  assert.equal(agent.stop,null);
  assert.equal(shell.stop,null);
  const sleep=live.find(row=>row.parent===shell.pid&&row.name==='sleep');
  assert.ok(sleep.stop,JSON.stringify(live));
  await assert.rejects(stop({...sleep,pid:agent.pid}),/Process changed/);
  await assert.rejects(stop(sleep,false,undefined,other.id),/Process changed/);
  await assert.rejects(stop(sleep,false,'fake'),/Process changed/);
  assert.equal((await client.api(path(item.id))).processes.find(r=>r.pid===sleep.pid).stop,sleep.stop);
  session.ws.send(Buffer.from([3]));
  session.ws.send(Buffer.from('echo $MARK-ctrlc\r'));
  await until(()=>session.text.includes('live-ctrlc'),session);
  await assert.rejects(stop(sleep),/Process changed/);

  async function snapshot(match) {
    let rows;
    for(let i=0;i<30;i++) {
      rows=(await client.api(path(item.id))).processes;
      const result=match(rows);
      if(result)return result;
      await delay(100);
    }
    throw Error(JSON.stringify(rows));
  }
  session.ws.send(Buffer.from("sh -c 'sleep 30 & sleep 30 & sleep 30 & wait'\r"));
  const tree=await snapshot(rows=>rows.find(r=>r.parent===shell.pid&&r.count===4&&r.tree));
  const child=await snapshot(rows=>rows.find(r=>r.parent===tree.pid&&r.name==='sleep'));
  assert.equal((await stop(child)).force,null);
  await assert.rejects(stop(tree,true),/Process changed/);
  const smaller=await snapshot(rows=>rows.find(r=>r.pid===tree.pid&&r.count===3&&r.tree));
  assert.equal((await stop(smaller,true)).force,null);
  session.ws.send(Buffer.from(`sh -c 'trap "" TERM; exec sleep 30'\r`));
  const stubborn=await snapshot(rows=>rows.find(r=>r.parent===shell.pid&&r.name==='sleep'));
  const {force}=await stop(stubborn);
  assert.ok(force);
  assert.equal((await stop(stubborn,false,force)).force,null);
  session.ws.send(Buffer.from(`python3 -c 'import socket,time; s=socket.socket(); s.bind(("127.0.0.1",0)); s.listen(); print("port",s.getsockname()[1],flush=True); time.sleep(20)'\r`));
  await until(()=>/port [0-9]+/.test(session.text), session);
  const port=Number(session.text.match(/port ([0-9]+)/)[1]);
  const listener=await snapshot(rows=>rows.find(r=>r.parent===shell.pid&&r.ports.includes(port)));
  if(prefix==='/v1'){
    const {processes,sessions}=await client.api('/v1/device/processes?ports=true');
    const server=processes.find(row=>row.pid===listener.pid);
    assert.equal(server.owner,item.id);
    assert.ok(server.ports.includes(port));
    assert.equal(sessions[item.id].title,item.title);
    assert.ok(sessions[item.id].space);
  }
  assert.equal((await stop(listener)).force,null);
  const after=(await client.api(path(item.id))).processes;
  assert.ok([shell,agent].every(root=>after.some(r=>r.pid===root.pid)));
  console.log('PASS protected roots, wrong session, stale PID/tree, single, subtree, explicit force, listener');
}

async function main() {
  const zsh=['/bin/zsh','/usr/bin/zsh'].find(fs.existsSync);
  if(zsh)await checkZsh(zsh);
  const a=await host('local'),b=await host('executor');
  const home=await open(a,'/v1/terminal');
  assert.equal(home.cwd,os.homedir());
  home.ws.send(Buffer.from('export MARK=standalone; pwd\r'));
  await until(()=>home.text.includes(home.cwd),home);
  home.ws.send(Buffer.from('sleep 30\r'));
  const resources=async()=> (await a.api('/v1/device/processes')).processes;
  let child;
  for(let n=0;n<20&&!child;n++){
    await delay(100);
    const rows=await resources();
    assert.equal(new Set(rows.map(row=>row.pid)).size,rows.length);
    assert.ok(rows.some(row=>row.group==='cala'&&!row.stop));
    assert.ok(rows.some(row=>row.group==='terminal'&&!row.stop));
    child=rows.find(row=>row.group==='terminal'&&row.name==='sleep');
  }
  assert.ok(child?.stop);
  const request={pid:child.pid,target:child.stop,tree:false};
  const stop=owner=>a.api('/v1/device/processes/stop',{owner,request});
  await assert.rejects(stop('different-owner'),/Process changed/);
  assert.equal((await stop(child.owner)).force,null);
  assert.ok(!(await resources()).some(row=>row.pid===child.pid));
  console.log('PASS host-wide resources and standalone PTY child control');
  const disconnected=once(home.ws,'close',{signal:AbortSignal.timeout(5000)});
  home.ws.close();await disconnected;
  const resumed=await open(a,'/v1/terminal',home);
  resumed.ws.send(Buffer.from('echo $MARK-resumed; exit 0\r'));
  await until(()=>resumed.text.includes('standalone-resumed')&&'exit' in resumed,resumed);
  console.log('PASS standalone terminal without projects, home directory and resume');
  const invite=await b.api('/v1/pairing/invites',{local_url:b.base});
  const peer=await a.api('/v1/peers',{qr_payload:invite.qr_payload,device_name:'local',name:'executor'});
  for(const [target,prefix] of [[a,'/v1'],[b,'/v1/hosts/'+peer.host_id]]){
    const item=await task(target),other=await task(target);
    console.log("opening",prefix);
    const route=prefix+'/tasks/'+item.id+'/terminal';
    assert.equal((await fetch(a.base+route,{method:'POST'})).status,401);
    const one=await open(a,route);
    assert.equal(one.cwd,fs.realpathSync(item.worktree));
    console.log("attached",one.shell);
    one.ws.send(JSON.stringify({resize:{rows:33,cols:99}}));
    one.ws.send(Buffer.from("export MARK=live; stty size; pwd; printf '中文\\n'; sleep 30\r"));
    await until(()=>one.text.includes('33 99')&&one.text.includes(one.cwd),one);
    const processes=()=>a.api(prefix+'/tasks/'+item.id+'/session/processes');
    const live=(await processes()).processes;
    const shell=live.find(row=>row.kind==='terminal'&&row.parent===null);
    assert.ok(shell && live.some(row=>row.parent===shell.pid&&row.name==='sleep'), JSON.stringify(live));
    assert.ok(live.some(row=>row.kind==='agent'&&row.parent===null));
    assert.ok(live.every(row=>row.rss_kib>=0&&row.cpu>=0&&!row.name.includes('/')));
    await checkControls(a,prefix,item,one,shell,live,other);
    const closed=once(one.ws,'close',{signal:AbortSignal.timeout(5000)});one.ws.close();await closed;
    const two=await open(a,route,one);
    assert.equal(two.id,one.id);
    two.ws.send(Buffer.from('echo $MARK-resumed; exit 0\r'));
    await until(()=>two.text.includes('live-resumed')&&'exit' in two,two);
    const dead=await open(a,route,two);
    assert.equal(dead.expired,true);
    assert.ok((await processes()).processes.every(row=>row.kind!=='terminal'));
    const fresh=await open(a,route);
    const done=once(fresh.ws,'close',{signal:AbortSignal.timeout(5000)});
    fresh.ws.send(Buffer.from("seq 1 150000; echo $((3+4))-finished\r"));
    await until(()=>fresh.text.includes('7-finished'),fresh);
    assert.ok(fresh.seq>32);
    fresh.ws.send('"close"');
    await done;
    assert.ok((await open(a,route,fresh)).expired);
    console.log('PASS',prefix,one.device,one.shell,'worktree, resize, Ctrl+C, reconnect, exit');
  }
}
main().catch(e=>{console.error(e);process.exitCode=1}).finally(async()=>{
  await Promise.all(children.map(async child=>{if(child.exitCode===null){child.kill();await once(child,'exit')}}));
  fs.rmSync(dir,{recursive:true,force:true});
});
