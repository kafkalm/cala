// Run against cala-pair or wrangler dev. Both implement the same Pair API.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtempSync,mkdirSync} from 'node:fs';
import {createServer} from 'node:net';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
const pair=process.env.CALA_PAIR_URL||'http://127.0.0.1:8799';
const root=resolve(import.meta.dirname,'..'),dir=mkdtempSync(join(tmpdir(),'cala-short-pair-'));
const token='pair-smoke-management-token-0000000000',cores=[];
async function request(base,path,body,method=body?'POST':'GET',credential){
 const r=await fetch(base+path,{method,headers:{'Content-Type':'application/json',...(credential?{Authorization:'Bearer '+credential}:{})},body:body===undefined?undefined:JSON.stringify(body)});
 const data=await r.json();
 if(path.startsWith('/v1/pair/'))assert.equal(r.headers.get('cache-control'),'no-store');
 if(path==='/v1/pair/resolve' && r.ok)assert.deepEqual(Object.keys(data).sort(),['expires_at','name','qr_payload']);
 return {status:r.status,data};
}
async function core(name){
 // Core also uses this port for its LAN listener, so it needs a nonzero value.
 const probe=createServer();
 await new Promise((ready,fail)=>probe.once('error',fail).listen(0,'127.0.0.1',ready));
 const {port}=probe.address();
 await new Promise(done=>probe.close(done));
 const base='http://127.0.0.1:'+port;
 const env={...process.env,CALA_LISTEN:'127.0.0.1:'+port,CALA_DATA_DIR:join(dir,name),CALA_TOKEN:token,CALA_PAIR_URL:pair,CALA_DEVICE_NAME:name};
 // This fixture checks LAN-only invitations, even on a host configured for Relay.
 for(const key of ['CALA_REMOTE_URL','CALA_RELAY_URL','CALA_RELAY_HOST_KEY']) delete env[key];
 const child=spawn(join(root,'target/debug/cala-core'),[],{cwd:root,env,stdio:['ignore','ignore','inherit']});cores.push(child);
 for(let i=0;i<100;i++){
  if(child.exitCode!==null)throw Error(name+' exited with '+child.exitCode);
  try{if((await fetch(base+'/health',{headers:{Authorization:'Bearer '+token}})).ok)return base}catch{}
  await new Promise(r=>setTimeout(r,100));
 }
 throw Error(name+' did not start');
}
const api=(base,path,body,method)=>request(base,path,body,method,token);
try{
 const health=await request(pair,'/v1/pair/health');
 assert.equal(health.status,200);assert.deepEqual(health.data,{service:'Cala Pair'});
 const a=await core('Target'),b=await core('Controller');
 // A fresh local-only Core enables its LAN endpoint after explicit Allow.
 const lan=await api(a,'/v1/pairing/code',{});assert.equal(lan.status,200,JSON.stringify(lan));
 const endpoints=await api(a,'/v1/pairing/endpoints');assert.ok(!endpoints.data.local_url.includes('198.18.'));
 assert.equal((await fetch(endpoints.data.local_url+'/v1/pairing/host')).status,200);
 await api(a,'/v1/pairing/code',undefined,'DELETE');
 // The two test processes share one machine; use loopback for this fixture.
 await api(a,'/v1/pairing/endpoints',{local_url:a},'PUT');
 const made=await api(a,'/v1/pairing/code',{});assert.equal(made.status,200,JSON.stringify(made));assert.match(made.data.code,/^\d{8}$/);
 assert.equal(made.data.link,null);
 const resolved=await request(pair,'/v1/pair/resolve',{code:made.data.code});assert.equal(resolved.status,200);assert.equal(resolved.data.name,'Target');
 assert.equal(resolved.data.qr_payload.remote_url,null);
 assert.ok(!resolved.data.qr_payload.relay);
 assert.equal((await api(a,'/v1/peers/code',{code:made.data.code})).status,400);
 const paired=await api(b,'/v1/peers/code',{code:made.data.code.slice(0,4)+' '+made.data.code.slice(4)});assert.equal(paired.status,200,JSON.stringify(paired));
 assert.equal((await api(a,'/v1/pairing/code')).data.state,'paired');
 const repeated=await api(b,'/v1/peers/code',{code:made.data.code});assert.notEqual(repeated.status,200);
 const folder=join(dir,'project');mkdirSync(folder);
 const project=await request(b,'/v1/hosts/'+paired.data.host_id+'/projects',{name:'Remote project',workdir:folder,space_id:'personal'},'POST',token);
 // Cross-host writes need an idempotency key; verify on the real forwarding route.
 assert.equal(project.status,400);
 const r=await fetch(b+'/v1/hosts/'+paired.data.host_id+'/projects',{method:'POST',headers:{Authorization:'Bearer '+token,'Content-Type':'application/json','Idempotency-Key':crypto.randomUUID()},body:JSON.stringify({name:'Remote project',workdir:folder,space_id:'personal'})});assert.equal(r.status,200,await r.text());
 const snapshot=await api(b,'/v1/workspace/spaces/personal/snapshot');assert.ok(snapshot.data.projects.some(p=>p.name==='Remote project'));
 const next=await api(a,'/v1/pairing/code',{});assert.equal(next.status,200);assert.notEqual(next.data.code,made.data.code);
 assert.equal((await api(a,'/v1/pairing/code',undefined,'DELETE')).status,200);
 assert.equal((await request(pair,'/v1/pair/resolve',{code:next.data.code})).status,404);
 assert.notEqual((await request(a,'/v1/pairing/claim',{code:resolved.data.qr_payload.code,device_name:'Replay'})).status,200);
 const invitation=await api(a,'/v1/pairing/code',{});
 const lookup=await request(pair,'/v1/pair/resolve',{code:invitation.data.code});
 assert.equal(lookup.status,200);
 const claim={code:lookup.data.qr_payload.code,device_name:'Phone'};
 assert.equal((await request(b,'/v1/pairing/claim',claim)).status,401);
 const phone=await request(a,'/v1/pairing/claim',claim);
 assert.equal(phone.status,200);
 assert.equal((await request(a,'/v1/pairing/claim',claim)).status,401);
 const fromPhone=(path,method='GET')=>request(a,path,method==='POST'?{}:undefined,method,phone.data.token);
 assert.equal((await fromPhone('/v1/peers/code','POST')).status,403);
 const [first,second]=await Promise.all([fromPhone('/v1/pairing/code','POST'),api(a,'/v1/pairing/code',{})]);
 assert.equal(first.status,200);
 assert.match(first.data.code,/^\d{8}$/);
 assert.equal(first.data.code,second.data.code);
 assert.equal(first.data.host_name,'Target');
 assert.equal((await fromPhone('/v1/pairing/code')).data.code,first.data.code);
 assert.equal((await fromPhone('/v1/pairing/code','DELETE')).status,200);
 assert.equal((await api(a,'/v1/pairing/code')).data.state,'inactive');
 assert.equal((await api(a,'/v1/devices/'+phone.data.device_id,undefined,'DELETE')).status,200);
 assert.equal((await fromPhone('/v1/pairing/code','POST')).status,401);
 const expiry={owner:crypto.randomUUID().replaceAll('-',''),name:'Expiry test',expires_at:Math.floor(Date.now()/1000)+2,qr_payload:resolved.data.qr_payload};
 const short=await request(pair,'/v1/pair/codes',expiry);assert.equal(short.status,201,JSON.stringify(short));
 const retry=await request(pair,'/v1/pair/codes',expiry);assert.equal(retry.data.code,short.data.code);
 assert.equal((await request(pair,'/v1/pair/codes',{code:short.data.code,owner:'wrong'},'DELETE')).status,403);
 await new Promise(r=>setTimeout(r,2100));assert.equal((await request(pair,'/v1/pair/resolve',{code:short.data.code})).status,404);
 assert.equal((await request(pair,'/v1/pair/resolve',{code:'bad'})).status,400);
 let limited=false;for(let i=0;i<31;i++){const result=await request(pair,'/v1/pair/resolve',{code:'00000000'});if(result.status===429){limited=true;break}}assert.ok(limited);
 console.log('PASS: Cala Pair + two Cores; LAN opt-in, pairing, single use, remote project writes, cancellation, phone host binding, expiry, idempotent registration and rate limit. '+dir);
}finally{for(const child of cores)child.kill('SIGTERM')}
