// Native project binding actions. The Host bearer token stays in Electron's main process.
const {Menu, dialog, clipboard} = require('electron');
const fs = require('node:fs/promises');
const path = require('node:path');

function installFeishuMenu() {
  const old = Menu.getApplicationMenu();
  const menu = old || new Menu();
  async function api(route, method='GET', body) {
    const token = process.env.CALA_TOKEN || (await fs.readFile(path.join(
      process.env.CALA_DATA_DIR || path.join(__dirname,'../.cala'), 'token'),'utf8')).trim();
    const res = await fetch((process.env.CALA_URL || 'http://127.0.0.1:4318')+route,{
      method, redirect:'error',signal:AbortSignal.timeout(8000),
      headers:{Authorization:'Bearer '+token,'Content-Type':'application/json'},
      body:body && JSON.stringify(body)});
    const result=await res.json();
    if(!res.ok)throw Error(result.error||'Host 请求失败');
    return result;
  }
  async function manage(win) {
    try{
      const [snap,{bindings},spaces]=await Promise.all([api('/v1/snapshot'),api('/v1/connectors/feishu/bindings'),api('/v1/spaces')]);
      const items=[...spaces.map(s=>({...s,kind:'base'})),...snap.projects.map(p=>({...p,kind:'chat',name:spaces.find(s=>s.id===p.space_id)?.name+' / '+p.name}))].map(p=>({label:p.name,submenu:[p.kind].flatMap(kind=>{
        const binding=bindings.find(b=>b.kind===kind&&(kind==='base'?b.space_id:b.project_id)===p.id);
        const label=kind==='chat'?'项目群':'多维表格';
        const run=fn=>async()=>{try{await fn()}catch(e){dialog.showErrorBox('飞书连接',e.message)}};
        const entries=[{label:'绑定'+label+'（从剪贴板）',click:run(async()=>{
          const value=clipboard.readText().trim();
          const target=kind==='chat'?value:value.match(/^https:\/\/[\w-]+\.feishu\.cn\/base\/([a-zA-Z0-9]+)(?:[?#/].*)?$/)?.[1];
          if(!target || (kind==='chat'&&!/^oc_[a-zA-Z0-9]+$/.test(target)))
            throw Error(kind==='chat'?'请先复制机器人欢迎卡上的群 ID':'请先复制专用多维表格的 Base 链接');
          const {response}=await dialog.showMessageBox(win,{message:'将「'+p.name+'」同步到此'+label+'？',detail:target,buttons:['取消','绑定'],cancelId:0});
          if(response===1)await api('/v1/connectors/feishu/bindings','POST',{[kind==='base'?'space_id':'project_id']:p.id,kind,target});
        })}];
        if(binding)entries.push({label:'解除'+label+'绑定',click:run(()=>api('/v1/connectors/feishu/bindings/'+encodeURIComponent(p.id)+'/'+kind,'DELETE'))});
        return entries;
      })}));
      Menu.buildFromTemplate(items).popup({window:win});
    }catch(e){dialog.showErrorBox('无法连接 Cala Server',e.message)}
  }
  const {MenuItem,ipcMain,BrowserWindow}=require('electron');
  const {connect}=require('./feishu-connect.cjs');
  const preview=require('node:url').pathToFileURL(path.resolve(__dirname,'../docs/design/workspace/preview.html')).href;
  const segment=value=>encodeURIComponent(value);
  const accountRoute='/v1/connectors/feishu/accounts';
  const operations={
    spaces:()=>['/v1/spaces'], accounts:()=>[accountRoute],
    createSpace:({name})=>['/v1/spaces','POST',{name}],
    createAccount:({name})=>[accountRoute,'POST',{name}],
    updateSpace:({id,...body})=>['/v1/spaces/'+segment(id),'PATCH',body],
    snapshot:({id})=>['/v1/spaces/'+segment(id)+'/snapshot'],
    project:body=>['/v1/projects','POST',body],
    topic:body=>['/v1/topics','POST',body],
    task:body=>['/v1/tasks','POST',body],
    run:({id})=>['/v1/tasks/'+segment(id)+'/run','POST',{}],
  };
  ipcMain.handle('cala:spaces',(event,op,args)=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview || !Object.hasOwn(operations,op))throw Error('Unsupported workspace operation');
    return api(...operations[op](args));
  });
  ipcMain.handle('cala:feishu:connect',(event,account='default')=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview)return;
    return connect(BrowserWindow.fromWebContents(event.sender),(route,...args)=>api(route+'?account='+encodeURIComponent(account),...args),account);
  });
  menu.append(new MenuItem({label:'飞书',submenu:[{label:'连接飞书…',click:(_,win)=>win?.webContents.send('cala:connect-current')},{label:'管理绑定…',click:(_,win)=>manage(win)}]}));
  Menu.setApplicationMenu(menu);
}
module.exports={installFeishuMenu};
