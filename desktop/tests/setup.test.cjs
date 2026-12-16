const test=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const fs=require('node:fs');
const path=require('node:path');
function fixture({mic='not-determined',permissions,remote=false}={}){
 const calls=[],handlers={},files=new Set();
 let driver=permissions!==undefined;
 const menu={append:item=>calls.push(['menu',item])};
 const electron={app:{getPath:()=>'/profile'},ipcMain:{handle:(name,fn)=>handlers[name]=fn},Menu:{getApplicationMenu:()=>menu,setApplicationMenu:()=>{}},MenuItem:class{constructor(options){Object.assign(this,options)}},shell:{openExternal:async url=>calls.push(['open',url])}};
 electron.systemPreferences={
  getMediaAccessStatus:type=>{assert.equal(type,'microphone');return mic},
  askForMediaAccess:async type=>{calls.push(['ask',type]);mic='granted';return true}
 };
 const run=async(...args)=>{calls.push(['run',...args]);return {stdout:JSON.stringify(permissions)}};
 const sandbox={module:{exports:{}},process:{platform:'darwin',env:remote?{CALA_URL:'https://core.example'}:{}},require:name=>{
  if(name==='./src/i18n/catalog.cjs')return require('../src/i18n/catalog.cjs');
  if(name==='electron')return electron;
  if(name==='./core-start.cjs')return {ensureCore:async()=>{}};
  if(name==='node:fs/promises')return {stat:async p=>{if(!files.has(p))throw Error('missing');return{}},writeFile:async p=>files.add(p)};
  if(name==='node:path')return path;
  if(name==='node:child_process')return {execFile:run};
  if(name==='node:util')return {promisify:fn=>fn};
  if(name==='./computer-use.cjs')return {driverStatus:async()=>({installed:driver}),findDriver:async()=>driver?'/bin/cua-driver':undefined,install:async()=>{calls.push(['install']);driver=true}};
  throw Error(name);
 },URL};
 vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../setup.cjs'),'utf8'),sandbox);
 sandbox.module.exports.registerSetup();
 return {calls,call:action=>handlers['cala:setup']({},action)};
}
test('startup detects without installing or requesting permission; completion persists',async()=>{
 const f=fixture();assert.equal((await f.call('status')).complete,false);assert.equal((await f.call('status')).driver,false);
 assert.equal(f.calls.filter(c=>c[0]!=='menu').length,0);
 await f.call('complete');assert.equal((await f.call('status')).complete,true);
});
test('component install and permission grant remain separate explicit actions',async()=>{
 const f=fixture();await assert.rejects(f.call('grant'),/Install/);
 assert.equal((await f.call('permission-status')).driver,undefined);
 await f.call('install-driver');assert.equal((await f.call('status')).driver,true);assert.equal(f.calls.some(c=>c[0]==='run'),false);
 await Promise.all([f.call('grant'),f.call('grant')]);
 assert.equal(f.calls.filter(c=>c[0]==='run').length,1);
 assert.deepEqual(Array.from(f.calls.find(c=>c[0]==='run')[2]),['permissions','grant']);
});
test('Git uses Apple installer and obsolete direct privacy links are unavailable',async()=>{
 const f=fixture();await f.call('install-git');assert.equal(f.calls.find(c=>c[0]==='run')[1],'/usr/bin/xcode-select');
 await assert.rejects(f.call('screen'),/Unknown/);await assert.rejects(f.call('accessibility'),/Unknown/);
 await assert.rejects(f.call('invalid'),/Unknown/);
});

test('driver recheck reports installation without granting permissions',async()=>{
 const f=fixture();
 assert.equal((await f.call('driver-status')).installed,false);
 await f.call('install-driver');
 assert.equal((await f.call('driver-status')).installed,true);
 assert.equal(f.calls.filter(c=>c[0]==='install').length,1);
 assert.equal(f.calls.some(c=>c[0]==='run'),false);
});

test('microphone requests are explicit and denied access goes to macOS Settings',async()=>{
 const f=fixture();
 assert.equal((await f.call('permission-status')).microphone,'not-determined');
 assert.equal(f.calls.length,1); // application menu only
 await f.call('microphone');
 assert.equal((await f.call('permission-status')).microphone,'granted');
 assert.equal(await f.call('microphone-status'),'granted');
 await f.call('microphone');
 assert.deepEqual(f.calls.slice(1),[['ask','microphone']]);
 const denied=fixture({mic:'denied'});
 await denied.call('microphone');
 assert.equal(denied.calls.at(-1)[0],'open');
 assert.match(denied.calls.at(-1)[1],/Privacy_Microphone$/);
 const blocked=fixture({mic:'restricted'});
 await blocked.call('microphone');
 assert.equal(blocked.calls.length,1);

});

test('Setup reads only local CuaDriver grants and preserves unknown status',async()=>{
 const permissions={accessibility:true,screen_recording:false,source:{attribution:'driver-daemon'}};
 const f=fixture({permissions});
 const {driver}=await f.call('permission-status');
 assert.equal(driver.accessibility,true);
 assert.equal(driver.screen,false);
 assert.deepEqual(Array.from(f.calls.at(-1)[2]),['permissions','status','--json']);
 permissions.screen_recording=true;
 assert.equal((await f.call('permission-status')).driver.screen,true);
 permissions.screen_recording_capturable=false;
 assert.equal((await f.call('permission-status')).driver.captureFailed,true);
 const calls=f.calls.length;
 await f.call('microphone-status');
 assert.equal(f.calls.length,calls);
 permissions.source.attribution='caller';
 assert.equal((await f.call('permission-status')).driver.accessibility,undefined);
 assert.equal((await fixture({permissions:{status:'unknown'}}).call('permission-status')).driver.screen,undefined);
 const remote=fixture({permissions,remote:true});
 assert.equal((await remote.call('permission-status')).driver,undefined);
 await assert.rejects(remote.call('grant'),/unavailable/i);
 assert.equal(remote.calls.some(c=>c[0]==='run'),false);
});
