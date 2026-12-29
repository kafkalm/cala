const {uiText}=require('./src/i18n/catalog.cjs');
// Native project binding actions. The Host bearer token stays in Electron's main process.
const {Menu, dialog, clipboard} = require('electron');
const {hostToken} = require('./host-token.cjs');
const path = require('node:path');

// Core's 128 KiB limit applies to the entire JSON body. Count each pair
// once and stop at the first gap so the retained context is contiguous.
function recentSideHistory({prompt,history}) {
  const limit=128*1024;
  const bytes=value=>Buffer.byteLength(JSON.stringify(value));
  let remaining=prompt.length>limit ? -1 : limit-bytes({prompt,history:[]});
  if(remaining<0)throw Error(uiText('sideQuestionTooLong'));
  let start=history.length;
  while(start>0){
    const pair=history[start-1];
    if(pair[0].length+pair[1].length>remaining)break;
    const cost=bytes(pair)+(start<history.length?1:0);
    if(cost>remaining)break;
    remaining-=cost;
    start--;
  }
  return history.slice(start);
}

function installFeishuMenu() {
  const old = Menu.getApplicationMenu();
  const menu = old || new Menu();
  async function api(route, method='GET', body, idempotencyKey, file=false) {
    const base = process.env.CALA_URL || 'http://127.0.0.1:4318';
    const token = await hostToken();
    // Pairing and remote requests have their own Core-side route and handshake deadlines.
    const coreSetsDeadline = file || (route === '/v1/projects' && body?.clone_url) || /^\/v1\/extensions\//.test(route) || route.startsWith('/v1/providers/usage?') || route.startsWith('/v1/agents/codex/models') || route.startsWith('/v1/hosts/') || ((route === '/v1/peers' || route === '/v1/peers/ssh') && method === 'POST');
    const res = await fetch(base+route,{
      method, redirect:'error',signal:coreSetsDeadline?undefined:AbortSignal.timeout(15000),
      headers:{Authorization:'Bearer '+token,'Content-Type':'application/json',...(idempotencyKey?{'Idempotency-Key':idempotencyKey}:{})},
      body:body === undefined ? undefined : JSON.stringify(body)});
    if(file&&res.ok){const mime=res.headers.get('content-type')||'text/plain';return (mime.startsWith('image/')||['application/pdf','application/octet-stream'].includes(mime.split(';')[0]))?{mime,src:'data:'+mime+';base64,'+Buffer.from(await res.arrayBuffer()).toString('base64')}:{mime,text:await res.text()};}
    const text=await res.text();
    const result=text?JSON.parse(text):{};
    if(!res.ok)throw Object.assign(Error('HTTP '+res.status+': '+(result.error||result.state||uiText('hostFailed'))),{status:res.status,result});
    return result;
  }
  async function manage(win) {
    try{
      const [snap,{bindings},spaces,{feishu}]=await Promise.all([api('/v1/snapshot?projects_only=true'),api('/v1/connectors/feishu/bindings'),api('/v1/spaces'),api('/v1/connection-catalog')]);
      const byId=new Map(spaces.map(s=>[s.id,s]));
      const items=[...spaces.map(s=>({...s,kind:'base'})),...snap.projects.map(p=>({...p,kind:'chat',name:byId.get(p.space_id)?.name+' / '+p.name}))].map(p=>({label:p.name,submenu:[p.kind].flatMap(kind=>{
        const binding=bindings.find(b=>b.kind===kind&&(kind==='base'?b.space_id:b.project_id)===p.id);
        const label=kind==='chat'?uiText('projectGroup'):uiText('feishuBase');
        const run=fn=>async()=>{try{await fn()}catch(e){dialog.showErrorBox(uiText('feishuAndLark'),e.message)}};
        const entries=[{label:uiText('bindFromClipboard',{target:label}),click:run(async()=>{
          const value=clipboard.readText().trim();
          const target=kind==='chat'?value:value.match(/^https:\/\/[\w-]+\.(?:feishu\.cn|larksuite\.com)\/base\/([a-zA-Z0-9]+)(?:[?#/].*)?$/)?.[1];
          if(!target || (kind==='chat'&&!/^oc_[a-zA-Z0-9]+$/.test(target)))
            throw Error(kind==='chat'?uiText('copyGroupId'):uiText('copyBase'));
          const space=kind==='base'?p:byId.get(p.space_id);
          const brand=kind==='base'?(value.includes('.larksuite.com/base/')?'lark':'feishu'):null;
          const choices=feishu.filter(a=>(!brand||(a.brand||'feishu')===brand)&&(!space?.feishu_connections||space.feishu_connections.includes(a.id)));
          if(!choices.length)throw Error(uiText('noConnectionEnabledInThisSpace'));
          let account=choices[0].id;
          if(choices.length>1){
            const {response}=await dialog.showMessageBox(win,{message:uiText('connection'),buttons:[uiText('cancelEdit'),...choices.map(a=>(a.brand==='lark'?'Lark':uiText('feishu'))+' · '+a.name)],cancelId:0});
            if(!response)return;
            account=choices[response-1].id;
          }
          const {response}=await dialog.showMessageBox(win,{message:uiText('confirmBinding',{name:p.name,target:label}),detail:target,buttons:[uiText('cancelEdit'),uiText('bindTarget')],cancelId:0});
          if(response===1)await api('/v1/connectors/feishu/bindings','POST',{[kind==='base'?'space_id':'project_id']:p.id,kind,target,account});
        })}];
        if(binding)entries.push({label:uiText('unlinkTarget',{target:label}),click:run(()=>api('/v1/connectors/feishu/bindings/'+encodeURIComponent(p.id)+'/'+kind,'DELETE'))});
        return entries;
      })}));
      Menu.buildFromTemplate(items).popup({window:win});
    }catch(e){dialog.showErrorBox(uiText('coreUnavailable'),e.message)}
  }
  const {MenuItem,ipcMain}=require('electron');
  const preview=require('node:url').pathToFileURL(path.resolve(__dirname,'dist/index.html')).href;
  const segment=value=>encodeURIComponent(value);
  const {operations}=require('./workspace-routes.cjs');
  ipcMain.handle('cala:spaces',async(event,op,args)=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview || (!Object.hasOwn(operations,op)&&op!=='connectGmail'&&op!=='sshAliases'))throw Error(uiText('unsupportedOperation',{name:op}));
    if(op==='spaces')await require('./core-start.cjs').ensureCore();
    const {hostId,idempotencyKey,meshRoute,...body}=args||{};
    if(op==='sshAliases')return require('./ssh-aliases.cjs').aliases();
    if(op==='connectGmail')return require('./gmail-connect.cjs').connectGmail((route,method,payload)=>require('./remote-operation.cjs').remoteOperation(api,{target:hostId?'/v1/hosts/'+segment(hostId)+route.slice(3):route,method:method||'GET',payload,hostId}),url=>require('electron').shell.openExternal(url));
    const [route,method='GET',payload]=operations[op](body);
    if(op==='sideAsk')payload.history=recentSideHistory(payload);
    if(op==='resourceUsage') {
      const {processes,sessions} = await api(route);
      return {...require('./resource-usage.cjs').snapshot(processes),sessions};
    }
    if(op==='stopResource')return api(route,method,payload);
    if(op==='closePortPreview')return api(route,method,payload);
    const target=hostId?(meshRoute||op.startsWith('bot')?'/v1/workspace/v2/hosts/':'/v1/hosts/')+segment(hostId)+route.slice(3):route;
    if(op==='terminalTicket'){
      const {path}=await api(target,method,payload);
      return {path:new URL(path,process.env.CALA_URL||'http://127.0.0.1:4318').href};
    }
    if(op==='portPreview')return api(target,method,payload);
    return require('./remote-operation.cjs').remoteOperation(api,{target,method,payload,key:idempotencyKey,hostId,file:op==='sessionFile'});
  });
  const connectLabel=brand=>uiText('nativeFeishu',{brand})+'…';
  const item=new MenuItem({label:uiText('feishuAndLark'),submenu:[
    {label:connectLabel(uiText('feishu')),click:(_,win)=>win?.webContents.send('cala:connect-current','feishu')},
    {label:connectLabel('Lark'),click:(_,win)=>win?.webContents.send('cala:connect-current','lark')},
    {label:uiText('manageBindings'),click:(_,win)=>manage(win)}
  ]});
  menu.append(item);
  Menu.setApplicationMenu(menu);
  return ()=>{
    item.label=uiText('feishuAndLark');
    item.submenu.items[0].label=connectLabel(uiText('feishu'));
    item.submenu.items[1].label=connectLabel('Lark');
    item.submenu.items[2].label=uiText('manageBindings');
  };
}
module.exports={installFeishuMenu};
