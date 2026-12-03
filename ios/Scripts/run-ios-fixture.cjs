const {spawn}=require('node:child_process');
const fs=require('node:fs');
const assert=require('node:assert/strict');
const {setTimeout:sleep}=require('node:timers/promises');
const root=require('node:path').resolve(__dirname,'../..'),folder=fs.mkdtempSync('/tmp/cala-mobile-host-');
const networkTest=process.env.CALA_CACHE_NETWORK_TEST==='1';
const listen='127.0.0.1:'+(networkTest?'5168':'5165');
const origin='http://'+listen, pairingOrigin=networkTest?'http://127.0.0.1:5166':origin;
const token='cala-mobile-fixture-only-1234567890';
const env={...process.env,CALA_LISTEN:listen,CALA_URL:origin,CALA_TOKEN:token,CALA_DATA_DIR:folder,CALA_CODEX_BIN:root+'/scripts/fixtures/codex.py',CALA_MOBILE_HTML:root+'/docs/design/workspace/preview.html'};
delete env.ELECTRON_RUN_AS_NODE;
async function api(path,method='GET',body){
  const r=await fetch(origin+path,{method,headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},body:body&&JSON.stringify(body)});
  const result=await r.json();assert(r.ok,JSON.stringify(result));return result;
}
(async()=>{
 const host=spawn(root+'/target/debug/cala-core',[],{env,cwd:folder,stdio:['ignore','ignore','inherit']});
 for(let retry=0;;retry++){try{await api('/health');break;}catch(e){if(retry===30)throw e;await sleep(100)}}
 const project=await api('/v1/projects','POST',{name:'Cala iOS acceptance',workdir:folder,space_id:'personal'});
 const first=await api('/v1/topics/start','POST',{project_id:project.id,title:'Review native iPhone app',prompt:'approve'});
 await api('/v1/topics/start','POST',{project_id:project.id,title:'Clarify implementation',prompt:'question'});
 await api('/v1/pairing/endpoints','PUT',{local_url:pairingOrigin,remote_url:null});
 const invite=await api('/v1/pairing/invites','POST',{});
 fs.writeFileSync('/tmp/cala-ios-invite.json',JSON.stringify(invite.qr_payload));
 fs.writeFileSync('/tmp/cala-ios-fixture.json',JSON.stringify({folder,project,first,origin,pid:host.pid}));
 console.log('Isolated iOS Core ready on '+origin);
 console.log('Pairing invitation: /tmp/cala-ios-invite.json');
 process.on('SIGINT',()=>{host.kill();process.exit(0)});
 process.on('SIGTERM',()=>{host.kill();process.exit(0)});
})();
