const {uiText}=require('./src/i18n/catalog.cjs');
const {app,ipcMain,Menu,MenuItem,shell}=require('electron');
const fs=require('node:fs/promises');
const path=require('node:path');
const {execFile}=require('node:child_process');
const {promisify}=require('node:util');
const run=promisify(execFile);
const {findDriver,install,driverStatus}=require('./computer-use.cjs');
function registerSetup(){
 const marker=path.join(app.getPath('userData'),'setup-complete-v1');
 const local=['localhost','127.0.0.1','[::1]'].includes(new URL(process.env.CALA_URL||'http://127.0.0.1:4318').hostname);
 let installing;
 ipcMain.handle('cala:setup',async(_event,action)=>{
  if(action==='status'){
   const complete=await fs.stat(marker).then(()=>true,()=>false);
   // First-run Setup queries Core before the workspace loads its spaces.
   if(!complete&&local)await require('./core-start.cjs').ensureCore();
   return {complete,platform:process.platform,local,driver:!!await findDriver()};
  }
  if(action==='complete'){await fs.writeFile(marker,'');return;}
  if(action==='driver-status'){
   if(!local||process.platform!=='darwin')return;
   if(installing)await installing;
   return driverStatus();
  }
  if(action==='install-driver'){
   if(process.platform!=='darwin')throw Error(uiText('setupMacOnly'));
   if(!installing)installing=install().finally(()=>{installing=undefined});
   await installing;return;
  }
  if(action==='screen'||action==='accessibility'){
   if(process.platform!=='darwin')throw Error(uiText('setupPermissions'));
   await shell.openExternal('x-apple.systempreferences:com.apple.preference.security?'+(action==='screen'?'Privacy_ScreenCapture':'Privacy_Accessibility'));return;
  }
  if(action==='grant'){
   const driver=await findDriver();if(!driver)throw Error(uiText('setupInstallFirst'));
   await run(driver,['permissions','grant'],{timeout:60000});return;
  }
  if(action==='install-git'){
   if(process.platform==='darwin'){try{await run('/usr/bin/xcode-select',['--install']);}catch(error){if(!String(error.stderr).includes('already installed'))throw error;}return;}
   await shell.openExternal('https://git-scm.com/install/'+(process.platform==='win32'?'windows':'linux'));return;
  }
  throw Error(uiText('invalidSetup'));
 });
 const menu=Menu.getApplicationMenu();
 const open={label:uiText('openSetup'),click:(_item,window)=>window?.webContents.send('cala:open-setup')};
 const item=new MenuItem({label:uiText('setupMenu'),submenu:[open]});
 menu.append(item);
 Menu.setApplicationMenu(menu);
 return ()=>{
   item.label=uiText('setupMenu');
   item.submenu.items[0].label=uiText('openSetup');
   Menu.setApplicationMenu(menu);
 };
}
module.exports={registerSetup};
