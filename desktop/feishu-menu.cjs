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
  const operations={
    portPreview:({id,port})=>['/v1/tasks/'+segment(id)+'/port-preview','POST',{port}],
    closePortPreview:({id})=>['/v1/port-previews/'+segment(id),'DELETE'],
    pairingEndpoints:()=>['/v1/pairing/endpoints'],
    savePairingEndpoints:body=>['/v1/pairing/endpoints','PUT',body],
    pairingInvite:()=>['/v1/pairing/invites','POST',{}],
    gitStatus:()=>['/v1/git'],
    radarScanners:()=>['/v1/radar/scanners'],
    updateRadarScanner:({channel,concurrency})=>['/v1/radar/scanners/'+segment(channel),'PATCH',{concurrency}],
    reorderAccounts:({ids})=>['/v1/device/codex-accounts','PUT',{ids}],
    projectAccount:({id})=>['/v1/projects/'+segment(id)+'/account'],
    setProjectAccount:({id,...body})=>['/v1/projects/'+segment(id)+'/account','POST',body],
    setTaskAccount:({id,...body})=>['/v1/tasks/'+segment(id)+'/account','POST',body],
    renameTopic:({id,...body})=>['/v1/topics/'+segment(id),'PATCH',body],
    archiveTopic:({id,archived})=>['/v1/topics/'+segment(id)+'/archive',archived?'POST':'DELETE'],
    runTopic:({id})=>['/v1/topics/'+segment(id)+'/run','POST',{}],
    spaces:()=>['/v1/spaces'], accounts:()=>[accountRoute],
    codexAccounts:()=>['/v1/codex-accounts'],
    connectionCatalog:()=>['/v1/connection-catalog'],
    externalChannels:({project})=>['/v1/external-channels?project='+segment(project)],
    remoteChannels:({executor,project})=>['/v1/connector-channels?host='+segment(executor)+'&project='+segment(project)],
    channelDestination:body=>['/v1/connector-channels','POST',body],
    feishuBindings:()=>['/v1/connectors/feishu/bindings'],
    slackBindings:()=>['/v1/connectors/slack/bindings'],
    slackAccounts:()=>['/v1/connectors/slack/accounts'],
    startSlack:({id})=>['/v1/connectors/slack/setup?account='+segment(id),'POST',{}],
    stopSlack:({id})=>['/v1/connectors/slack/setup?account='+segment(id),'DELETE'],
    peers:()=>['/v1/peers'],
    pairSshPeer:({target})=>['/v1/peers/ssh','POST',{target}],
    pairPeer:body=>['/v1/peers','POST',body],
    addCodexAccount:body=>['/v1/device/codex-accounts','POST',body],
    loginCodexAccount:({id})=>['/v1/device/codex-accounts/'+segment(id)+'/login','POST',{}],
    feishuStatus:({id})=>['/v1/connectors/feishu/setup?account='+segment(id)],
    configureSlack:({id,...body})=>['/v1/connectors/slack/setup?account='+segment(id),'PUT',body],
    projectSettings:({id,...body})=>['/v1/projects/'+segment(id),'PATCH',body],
    setOrchestrator:({id,config})=>['/v1/projects/'+segment(id)+'/orchestrator','PUT',config],
    saveFeishuBinding:body=>['/v1/connectors/feishu/bindings','POST',body],
    removeFeishuBinding:({id,kind})=>['/v1/connectors/feishu/bindings/'+segment(id)+'/'+segment(kind),'DELETE'],
    deviceSnapshot:()=>['/v1/snapshot'],
    providerPresets:()=>['/v1/provider-presets'],
    agentInstallations:()=>['/v1/agents/installations'],
    installAgent:({agent})=>['/v1/agents/'+segment(agent)+'/install','POST',{}],
    agentInstallLog:({agent})=>['/v1/agents/'+segment(agent)+'/install/log'],
    agentExecutable:({agent,path})=>['/v1/agents/'+segment(agent)+'/executable','PUT',{path}],
    agentDefault:({agent})=>['/v1/agents/'+segment(agent)+'/defaults'],
    saveAgentDefault:({agent,...body})=>['/v1/agents/'+segment(agent)+'/defaults','PUT',body],
    resetAgentDefault:({agent})=>['/v1/agents/'+segment(agent)+'/defaults','DELETE'],
    reorderSubscriptionAccounts:({source='chatgpt',ids})=>['/v1/subscriptions/'+segment(source)+'/accounts/order','PUT',{ids}],
    subscriptionAccounts:({source})=>['/v1/subscriptions/'+segment(source)+'/accounts'],
    addSubscriptionAccount:({source,name})=>['/v1/subscriptions/'+segment(source)+'/accounts','POST',{name}],
    loginSubscriptionAccount:({source,id})=>['/v1/subscriptions/'+segment(source)+'/accounts/'+segment(id)+'/login','POST',{}],
    subscriptionPolicy:({source='chatgpt'})=>['/v1/subscriptions/'+segment(source)+'/policy'],
    saveSubscriptionPolicy:({source='chatgpt',auto_switch})=>['/v1/subscriptions/'+segment(source)+'/policy','PUT',{auto_switch}],
    subscriptionStatus:({id})=>['/v1/providers/'+segment(id)+'/subscription'],
    authorizeSubscription:({id})=>['/v1/providers/'+segment(id)+'/subscription','POST',{}],
    providerUsage:()=>['/v1/providers/usage'],
    providers:({agent})=>['/v1/providers'+(agent?'?agent='+segment(agent):'')],
    createProvider:body=>['/v1/providers','POST',body],
    updateProvider:({id,...body})=>['/v1/providers/'+segment(id),'PATCH',body],
    deleteProvider:({id})=>['/v1/providers/'+segment(id),'DELETE'],
    loginProvider:({id})=>['/v1/providers/'+segment(id)+'/login','POST',{}],
    removePeer:({id})=>['/v1/peers/'+segment(id),'DELETE'],
    devices:()=>['/v1/devices'],
    revokeDevice:({id})=>['/v1/devices/'+segment(id),'DELETE'],
    monitor:({space,from_ms,to_ms,project_id})=>['/v1/spaces/'+segment(space)+'/monitor?from_ms='+segment(from_ms)+'&to_ms='+segment(to_ms)+(project_id?'&project_id='+segment(project_id):'')],
  topicSources:({id,executor,offset=0,target})=>['/v1/workspace/topics/'+segment(id)+'/sources?'+new URLSearchParams({offset:String(offset),...(executor?{host_id:executor}:{}),...(target?{target}:{})})],
  addTopicSource:({id,...body})=>['/v1/topics/'+segment(id)+'/sources','POST',body],
  removeTopicSource:({id,source})=>['/v1/topics/'+segment(id)+'/sources/'+segment(source),'DELETE'],
  workspaceCatalog:()=>['/v1/workspace/connections'],
  workspaceMonitor:({space,from_ms,to_ms,project_id,executor})=>['/v1/workspace/spaces/'+segment(space)+'/monitor?'+new URLSearchParams({from_ms:String(from_ms),to_ms:String(to_ms),...(project_id?{project_id}:{}),...(executor?{host_id:executor}:{})})],
  tokenActivity:({space,boundaries_ms,project_id,executor,group_by='none'})=>['/v1/workspace/spaces/'+segment(space)+'/token-activity?'+new URLSearchParams({boundaries_ms:boundaries_ms.join(','),group_by,...(project_id?{project_id}:{}),...(executor?{host_id:executor}:{})})],
    operation:({id})=>['/v1/operations/'+segment(id)],
    resume:({id})=>['/v1/tasks/'+segment(id)+'/resume','POST',{}],
    radar:({project})=>['/v1/projects/'+segment(project)+'/radar?include_findings=false'],
    radarFindings:({project,...query})=>['/v1/projects/'+segment(project)+'/radar/findings?'+new URLSearchParams(Object.entries(query).filter(([,v])=>v!=null))],
    radarPolicy:({project,...body})=>['/v1/projects/'+segment(project)+'/radar','PATCH',body],
    radarRun:({project,running})=>['/v1/projects/'+segment(project)+'/radar/'+(running?'start':'stop'),'POST',{}],
    radarSource:({project,...body})=>['/v1/projects/'+segment(project)+'/radar/sources','POST',body],
    radarToggle:({project,id,enabled})=>['/v1/projects/'+segment(project)+'/radar/sources/'+segment(id),'PATCH',{enabled}],
    radarRemove:({project,id,kind})=>['/v1/projects/'+segment(project)+'/radar/channels/'+segment(kind)+'/'+segment(id)+'/remove','POST',{}],
    radarEvidence:({project,id,...query})=>['/v1/projects/'+segment(project)+'/radar/findings/'+segment(id)+'/evidence?'+new URLSearchParams(Object.entries(query).filter(([,v])=>v!=null))],
    radarFinding:({project,id,action})=>['/v1/projects/'+segment(project)+'/radar/findings/'+segment(id)+'/'+({start:'start',archive:'archive',restore:'restore'}[action]||'archive'),'POST',{}],
    emailAccounts:()=>['/v1/connectors/email/accounts'],
    emailDiscover:({address})=>['/v1/connectors/email/discover?address='+segment(address)],
    emailConnect:body=>['/v1/connectors/email/accounts','POST',body],
    emailFolders:({address})=>['/v1/connectors/email/folders?address='+segment(address)],
    gmailAccounts:()=>['/v1/connectors/gmail/accounts'],
    gmailLabels:({address})=>['/v1/connectors/gmail/labels?address='+segment(address)],
    gmailPreview:({address})=>['/v1/connectors/gmail/preview?address='+segment(address)],
    orchestrations:({topic})=>['/v1/orchestrations?topic_id='+segment(topic)],
    agents:()=>['/v1/agents'],
    models:({agent,provider_id})=>['/v1/agents/'+segment(agent)+'/models'+(provider_id?'?provider_id='+segment(provider_id):'')],
    compactStatus:({id})=>['/v1/tasks/'+segment(id)+'/session/compact'],
    compactSession:({id})=>['/v1/tasks/'+segment(id)+'/session/compact','POST'],
    sessionConfig:({id})=>['/v1/tasks/'+segment(id)+'/session/config'],
    updateSessionConfig:({id,...config})=>['/v1/tasks/'+segment(id)+'/session/config','PUT',config],
    orchestrator:({id})=>['/v1/projects/'+segment(id)+'/orchestrator'],
    startTopic:body=>['/v1/topics/start','POST',body],
    createSpace:({name,icon})=>['/v1/spaces','POST',{name,icon}],
    createAccount:({name})=>[accountRoute,'POST',{name}],
    updateSpace:({id,...body})=>['/v1/spaces/'+segment(id),'PATCH',body],
    snapshot:({id})=>['/v1/workspace/spaces/'+segment(id)+'/snapshot'],
    project:body=>['/v1/projects','POST',body],
    topic:body=>['/v1/topics','POST',body],
    task:body=>['/v1/tasks','POST',body],
    sessionFile:({id,path})=>['/v1/tasks/'+segment(id)+'/file?path='+encodeURIComponent(path)],
    events:({after=0})=>['/v1/events?after='+encodeURIComponent(after)],
    requests:({id})=>['/v1/tasks/'+segment(id)+'/requests'],
    getTask:({id})=>['/v1/tasks/'+segment(id)],
    uploadAttachment:({name,data})=>['/v1/attachments','POST',{name,data}],
    steer:({id,prompt,attachments,expected_turn_id})=>['/v1/tasks/'+segment(id)+'/steer','POST',{prompt,attachments,expected_turn_id}],
    reply:({id,prompt,attachments,expected_idle})=>['/v1/tasks/'+segment(id)+'/reply','POST',{prompt,attachments,...(expected_idle?{expected_idle:true}:{})}],
    stop:({id})=>['/v1/tasks/'+segment(id)+'/interrupt','POST',{}],
    respond:({id,request,response})=>['/v1/tasks/'+segment(id)+'/requests/'+segment(request)+'/respond','POST',{response}],
    run:({id})=>['/v1/tasks/'+segment(id)+'/run','POST',{}],
  };
  ipcMain.handle('cala:spaces',async(event,op,args)=>{
    if(event.senderFrame!==event.sender.mainFrame || event.senderFrame.url!==preview || (!Object.hasOwn(operations,op)&&op!=='connectGmail'&&op!=='sshAliases'))throw Error('Unsupported workspace operation');
    if(op==='spaces')await require('./core-start.cjs').ensureCore();
    const {hostId,idempotencyKey,...body}=args||{};
    if(op==='sshAliases')return require('./ssh-aliases.cjs').aliases();
    if(op==='connectGmail')return require('./gmail-connect.cjs').connectGmail((route,method,payload)=>require('./remote-operation.cjs').remoteOperation(api,{target:hostId?'/v1/hosts/'+segment(hostId)+route.slice(3):route,method:method||'GET',payload,hostId}),url=>require('electron').shell.openExternal(url));
    const [route,method='GET',payload]=operations[op](body);
    if(op==='closePortPreview')return api(route,method,payload);
    const target=hostId?'/v1/hosts/'+segment(hostId)+route.slice(3):route;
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
