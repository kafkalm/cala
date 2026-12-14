// Native project binding actions. The Host bearer token stays in Electron's main process.
const {Menu, dialog, clipboard} = require('electron');
const {hostToken} = require('./host-token.cjs');
const path = require('node:path');

function installFeishuMenu() {
  const old = Menu.getApplicationMenu();
  const menu = old || new Menu();
  async function api(route, method='GET', body, idempotencyKey, file=false) {
    const base = process.env.CALA_URL || 'http://127.0.0.1:4318';
    const token = await hostToken();
    // Pairing and remote requests have their own Core-side route and handshake deadlines.
    const coreSetsDeadline = file || route.startsWith('/v1/hosts/') || ((route === '/v1/peers' || route === '/v1/peers/ssh') && method === 'POST');
    const res = await fetch(base+route,{
      method, redirect:'error',signal:coreSetsDeadline?undefined:AbortSignal.timeout(15000),
      headers:{Authorization:'Bearer '+token,'Content-Type':'application/json',...(idempotencyKey?{'Idempotency-Key':idempotencyKey}:{})},
      body:body === undefined ? undefined : JSON.stringify(body)});
    if(file&&res.ok){const mime=res.headers.get('content-type')||'text/plain';return (mime.startsWith('image/')||mime.split(';')[0]==='application/pdf')?{mime,src:'data:'+mime+';base64,'+Buffer.from(await res.arrayBuffer()).toString('base64')}:{mime,text:await res.text()};}
    const text=await res.text();
    const result=text?JSON.parse(text):{};
    if(!res.ok)throw Object.assign(Error('HTTP '+res.status+': '+(result.error||result.state||'Host 请求失败')),{status:res.status,result});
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
    }catch(e){dialog.showErrorBox('无法连接 Cala Core',e.message)}
  }
  const {MenuItem,ipcMain,BrowserWindow}=require('electron');
  const {connect}=require('./feishu-connect.cjs');
  const preview=require('node:url').pathToFileURL(path.resolve(__dirname,'../docs/design/workspace/preview.html')).href;
  const segment=value=>encodeURIComponent(value);
  const accountRoute='/v1/connectors/feishu/accounts';
  const {operations}=require('./workspace-routes.cjs');
  ipcMain.handle('cala:spaces',async(event,op,args)=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview || (!Object.hasOwn(operations,op)&&op!=='connectGmail'&&op!=='sshAliases'))throw Error('Unsupported workspace operation');
    if(op==='spaces')await require('./core-start.cjs').ensureCore();
    const {hostId,idempotencyKey,...body}=args||{};
    if(op==='sshAliases')return require('./ssh-aliases.cjs').aliases();
    if(op==='connectGmail')return require('./gmail-connect.cjs').connectGmail((route,method,payload)=>require('./remote-operation.cjs').remoteOperation(api,{target:hostId?'/v1/hosts/'+segment(hostId)+route.slice(3):route,method:method||'GET',payload,hostId}),url=>require('electron').shell.openExternal(url));
    const [route,method='GET',payload]=operations[op](body);
    if(op==='closePortPreview')return api(route,method,payload);
    const target=hostId?'/v1/hosts/'+segment(hostId)+route.slice(3):route;
    if(op==='terminalTicket'){
      const {path}=await api(target,method,payload);
      return {path:new URL(path,process.env.CALA_URL||'http://127.0.0.1:4318').href};
    }
    if(op==='portPreview')return api(target,method,payload);
    return require('./remote-operation.cjs').remoteOperation(api,{target,method,payload,key:idempotencyKey,hostId,file:op==='sessionFile'});
  });
  ipcMain.handle('cala:feishu:connect',(event,account='default')=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview)return;
    return connect(BrowserWindow.fromWebContents(event.sender),(route,...args)=>api(route+'?account='+encodeURIComponent(account),...args),account);
  });
  menu.append(new MenuItem({label:'飞书',submenu:[{label:'连接飞书…',click:(_,win)=>win?.webContents.send('cala:connect-current')},{label:'管理绑定…',click:(_,win)=>manage(win)}]}));
  Menu.setApplicationMenu(menu);
}
module.exports={installFeishuMenu};
