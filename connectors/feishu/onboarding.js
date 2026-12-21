import {dataDir as data} from '../shared/data-dir.js';
// The device grant and its credentials stay on the machine running cala-core.
import {atomic,read,progress} from './setup-state.js';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {registerApp} from '@larksuiteoapi/node-sdk';
import QRCode from 'qrcode';
import {clients} from './client.js';

const subscriptions=['im.chat.member.bot.added_v1','im.message.receive_v1','drive.file.bitable_record_changed_v1'];
const basicScopes={
  tenant:['application:application:self_manage','im:chat.members:bot_access','im:message.group_at_msg:readonly','im:resource','im:message:send_as_bot','im:message:update','docs:event:subscribe','base:table:create','base:table:read','base:field:read','base:view:read','base:view:write_only','base:record:create','base:record:read','base:record:retrieve','base:record:update'],
  user:['base:record:read']
};

function subscribed(app){
  const cb=app?.callback_info??app?.callback;
  return app?.online_version_id && app.event?.subscription_type==='websocket'
    && subscriptions.every(s=>app.event.subscribed_events?.includes(s))
    && cb?.callback_type==='websocket' && cb.subscribed_callbacks?.includes('card.action.trigger');
}
export async function configure(data,env,register=registerApp,apiFor=e=>clients(e,data).feishu){
  const radar=env.CALA_FEISHU_RADAR==='1';
  const scopes=radar ? {...basicScopes,tenant:[...basicScopes.tenant,'im:message:readonly','im:message.group_msg']} : basicScopes;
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
      ...(existing?{appId:existing}:{createOnly:true,appPreset:{name:'Cala',desc:lark?'Manage Cala projects and agent tasks in Lark':'在飞书中管理 Cala 项目和 Agent 任务'}}),
      onQRCodeReady:({url,expireIn})=>{
        const modules=QRCode.create(url,{errorCorrectionLevel:'M'}).modules;
        progress(data,{phase:'scan',qr:Array.from(modules.data).join(''),size:modules.size,expires:Date.now()+expireIn*1000});
      }});
    const tenantBrand=result.user_info?.tenant_brand || (switched?'lark':brand);
    if(tenantBrand!==brand)throw Error('请使用'+name+'账号扫码授权');
    if(existing && result.client_id!==existing)throw Error('授权应用与已保存的应用不一致');
    return result;
  };
  if(account?.FEISHU_TENANT_KEY && (!radar || account.radar_history_granted))return account;
  if(!account){
    const r=await authorize();
    if(!r.client_id||!r.client_secret||!r.user_info?.open_id)throw Error(name+'未返回完整的应用或扫码用户身份');
    account={FEISHU_BRAND:brand,FEISHU_APP_ID:r.client_id,FEISHU_APP_SECRET:r.client_secret,FEISHU_OWNER_OPEN_ID:r.user_info.open_id};
    atomic(file,account);
    if(env.CALA_FEISHU_DRAFT==='1'){
      const {cala}=clients({...env,...account},data);
      const feishu=apiFor({...env,...account});
      // Keep the created app recoverable even if tenant approval is still pending.
      const info=await feishu('/bot/v3/info').catch(()=>null);
      const name=info?.bot?.app_name || info?.bot?.name || account.FEISHU_APP_ID;
      await cala('/v1/connectors/feishu/accounts',{draft:env.CALA_FEISHU_ACCOUNT,name});
    }
  }
  progress(data,{phase:'configure'});
  const api=apiFor({...env,...account});
  const id=encodeURIComponent(account.FEISHU_APP_ID);
  const readApp=async()=>(await api('/application/v6/applications/'+id+'?lang=zh_cn')).app;
  const missing=async()=>{
    const {scopes:grants}=await api('/application/v6/scopes');
    return Object.entries(scopes).flatMap(([type,items])=>items.filter(name=>!grants?.some(g=>g.scope_type===type&&g.scope_name===name&&g.grant_status===1)));
  };
  if((await missing()).length){
    await authorize(account.FEISHU_APP_ID);
    progress(data,{phase:'configure'});
    if((await missing()).length)throw Error(name+'尚未授予全部权限；请等待租户授权后重试。');
  }
  const app=await readApp();
  if(!subscribed(app)){
    const callback=app.callback_info??app.callback;
    const eventIds=new Set(app.event?.subscribed_events||[]);
    const callbackIds=new Set(callback?.subscribed_callbacks||[]);
    if(subscriptions.some(id=>!eventIds.has(id))||!callbackIds.has('card.action.trigger')){
      // Repair missing entries on the dedicated Cala app, retaining existing subscriptions.
      await api('/application/v6/applications/'+id+'?lang=zh_cn',{
        event:{subscription_type:'websocket',subscribed_events:[...new Set([...eventIds,...subscriptions])]},
        callback:{callback_type:'websocket',subscribed_callbacks:[...new Set([...callbackIds,'card.action.trigger'])]}
      },'PATCH');
    }else{
      await api('/application/v7/applications/'+id+'/config',{
        event:{subscription_type:'websocket'},callback:{callback_type:'websocket'}
      },'PATCH');
    }
    let ready=false;
    for(let i=0;i<8&&!ready;i++){await wait(1500);ready=Boolean(subscribed(await readApp()))}
    if(!ready)throw Error(name+'尚未确认已发布的长连接订阅。请稍后重试，将继续使用本次创建的应用。');
  }
  const tenant=(await api('/tenant/v2/tenant/query')).tenant?.tenant_key;
  if(!tenant)throw Error(name+'未返回租户身份');
  account.FEISHU_TENANT_KEY=tenant;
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
