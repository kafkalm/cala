import {dataDir as data} from '../shared/data-dir.js';
// The device grant and its credentials stay on the machine running cala-core.
import {atomic,read,progress} from './setup-state.js';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {registerApp} from '@larksuiteoapi/node-sdk';
import QRCode from 'qrcode';
import {clients} from './client.js';
import {botProfile} from './profile.js';

const subscriptions=['im.message.receive_v1'];
const basicScopes=['application:application:self_manage','im:chat:read','im:message.group_at_msg:readonly',
  'im:message.p2p_msg:readonly','im:message:send_as_bot'];

async function readSubscriptions(api,id){
  const path='/application/v6/applications/'+id;
  const {app}=await api(path+'?lang=zh_cn');
  const cb=app.callback_info??app.callback;
  let events=app.event?.subscribed_events;
  // Some existing apps expose their subscriptions only on the published version.
  if(!events&&app.online_version_id){
    const {app_version}=await api(path+'/app_versions/'+encodeURIComponent(app.online_version_id)+'?lang=zh_cn');
    events=app_version.event_infos?.map(info=>info.event_type);
  }
  return {
    published:!!app.online_version_id,
    mode:app.event?.subscription_type,
    missing:subscriptions.filter(s=>!events?.includes(s)),
    callbackMode:cb?.callback_type,
    callback:cb?.subscribed_callbacks?.includes('card.action.trigger')
  };
}
export async function configure(data,env,register=registerApp,apiFor=e=>clients(e,data).feishu){
  const radar=env.CALA_FEISHU_RADAR==='1';
  const scopes={tenant:radar?[...basicScopes,'im:message:readonly','im:message.group_msg']:basicScopes};
  const addons={preset:false,scopes,events:{items:{tenant:subscriptions}},callbacks:{items:['card.action.trigger']}};
  const file=join(data,'feishu-account.json');
  let account=read(file);
  const brand=account?.FEISHU_BRAND || env.FEISHU_BRAND || 'feishu';
  const lark=brand==='lark';
  const name=lark?'Lark':'飞书';
  const authorize=async(existing)=>{
    let switched=false;
    const result=await register({source:'cala',addons,
      domain:lark?'accounts.larksuite.com':'accounts.feishu.cn',
      onStatusChange:({status})=>{if(status==='domain_switched')switched=true},
      ...(existing?{appId:existing}:{appPreset:{name:'Cala',desc:lark?'Manage Cala projects and agent tasks in Lark':'在飞书中管理 Cala 项目和 Agent 任务'}}),
      onQRCodeReady:({url,expireIn})=>{
        const modules=QRCode.create(url,{errorCorrectionLevel:'M'}).modules;
        progress(data,{phase:'scan',qr:Array.from(modules.data).join(''),size:modules.size,expires:Date.now()+expireIn*1000});
      }});
    const tenantBrand=result.user_info?.tenant_brand || (switched?'lark':brand);
    if(tenantBrand!==brand)throw Error('请使用'+name+'账号扫码授权');
    if(existing && result.client_id!==existing)throw Error('授权应用与已保存的应用不一致');
    return result;
  };
  // Keep existing group bots online during a background update. An explicit
  // reconnect checks the new direct-message permission on the same app.
  if(env.CALA_FEISHU_RESTORE==='1' && (account?.configured || account?.FEISHU_TENANT_KEY))return account;
  if(account?.direct_messages_granted && (!radar || account.radar_history_granted))return account;
  if(!account){
    const r=await authorize();
    if(!r.client_id||!r.client_secret||!r.user_info?.open_id)throw Error(name+'未返回完整的应用或扫码用户身份');
    account={FEISHU_BRAND:brand,FEISHU_APP_ID:r.client_id,FEISHU_APP_SECRET:r.client_secret,FEISHU_OWNER_OPEN_ID:r.user_info.open_id};
    atomic(file,account);
    if(env.CALA_FEISHU_DRAFT==='1'){
      const {cala}=clients({...env,...account},data);
      const feishu=apiFor({...env,...account});
      // Keep the app recoverable even if tenant approval is still pending.
      void botProfile(data,account.FEISHU_APP_ID,feishu).refresh();
      await cala('/v1/connectors/feishu/accounts',{draft:env.CALA_FEISHU_ACCOUNT,name:'Cala'});
    }
  }
  progress(data,{phase:'configure'});
  const api=apiFor({...env,...account});
  const id=encodeURIComponent(account.FEISHU_APP_ID);
  const granted=async()=>{
    const {scopes}=await api('/application/v6/scopes');
    return new Set(scopes.filter(g=>g.scope_type==='tenant'&&g.grant_status===1).map(g=>g.scope_name));
  };
  let grants=await granted();
  if(scopes.tenant.some(name=>!grants.has(name))){
    await authorize(account.FEISHU_APP_ID);
    progress(data,{phase:'configure'});
    grants=await granted();
    const remaining=scopes.tenant.filter(name=>!grants.has(name));
    if(remaining.length)throw Error(name+'尚未授予权限：'+remaining.join('、')+'。请等待租户授权后重试。');
  }
  let current=await readSubscriptions(api,id);
  const patch={};
  // A published app may omit event mode. Never rewrite its subscriptions just to probe it.
  if(current.mode==='webhook'||current.missing.length){
    patch.event={subscription_type:'websocket'};
    if(current.missing.length)patch.event.add_events=current.missing;
  }
  if(current.callbackMode!=='websocket'||!current.callback){
    patch.callback={callback_type:'websocket'};
    if(!current.callback)patch.callback.add_callbacks=['card.action.trigger'];
  }
  if(patch.event||patch.callback){
    if(!grants.has('application:application:patch'))
      throw Error('请在'+name+'开放平台将事件和回调设为长连接，订阅接收消息和卡片回传交互，发布后重试。');
    await api('/application/v7/applications/'+id+'/config',patch,'PATCH');
  }
  const ready=()=>current.published&&!current.missing.length&&current.callback&&
    current.callbackMode==='websocket'&&current.mode!=='webhook';
  for(let i=0;i<8&&!ready();i++){await wait(1500);current=await readSubscriptions(api,id)}
  if(!ready())throw Error(name+'尚未确认已发布的长连接订阅。请稍后重试，将继续使用同一应用。');
  account.direct_messages_granted=true;
  if(radar)account.radar_history_granted=true;
  atomic(file,account);
  return account;
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href){
  try{
    Object.assign(process.env,await configure(data,process.env));
    process.env.CALA_FEISHU_MANAGED='1';
    await import('./index.js');
  }catch(err){
    const message=err.code==='access_denied'?'已取消授权':err.code==='expired_token'?'二维码已过期，请重新连接':String(err.description||err.message||'连接失败');
    progress(data,{phase:'error',message:message.slice(0,400)});
    process.exitCode=1;
  }
}
