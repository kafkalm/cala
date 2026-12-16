const test=require('node:test');
const assert=require('node:assert/strict');
const vm=require('node:vm');
const fs=require('node:fs');
const path=require('node:path');
function fixture(){
 const calls=[],handlers={},files=new Set();
 let driver=false;
 const menu={append:item=>calls.push(['menu',item])};
 const electron={app:{getPath:()=>'/profile'},ipcMain:{handle:(name,fn)=>handlers[name]=fn},Menu:{getApplicationMenu:()=>menu,setApplicationMenu:()=>{}},MenuItem:class{constructor(options){Object.assign(this,options)}},shell:{openExternal:async url=>calls.push(['open',url])}};
 const run=async(...args)=>{calls.push(['run',...args]);return {stdout:''}};
 const sandbox={module:{exports:{}},process:{platform:'darwin',env:{}},require:name=>{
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
 await f.call('install-driver');assert.equal((await f.call('status')).driver,true);assert.equal(f.calls.some(c=>c[0]==='run'),false);
 await f.call('grant');assert.deepEqual(Array.from(f.calls.find(c=>c[0]==='run')[2]),['permissions','grant']);
});
test('Git uses Apple installer and privacy actions target their specific settings',async()=>{
 const f=fixture();await f.call('install-git');assert.equal(f.calls.find(c=>c[0]==='run')[1],'/usr/bin/xcode-select');
 await f.call('screen');await f.call('accessibility');assert.ok(f.calls.some(c=>c[0]==='open'&&c[1].endsWith('Privacy_ScreenCapture')));assert.ok(f.calls.some(c=>c[0]==='open'&&c[1].endsWith('Privacy_Accessibility')));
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
