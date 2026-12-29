import {join} from 'node:path';
import {rmSync} from 'node:fs';
import {registerApp} from '@larksuiteoapi/node-sdk';
import QRCode from 'qrcode';
import {atomic,read} from './setup-state.js';

const readScopes='search:message im:chat:read im:message.group_msg:get_as_user im:message.p2p_msg:get_as_user';
const sendScopes=['im:message','im:message.send_as_user'];

function missingPermissions(scopes){
  if(scopes.length===1&&scopes[0]==='im:message.send_as_user')
    return '应用未开通「以本人身份发送消息」（im:message.send_as_user）';
  return '应用缺少权限：'+scopes.join('、');
}

// SDK and OAuth errors may include request data. Only expose the error code.
function failure(stage,err){
  const code=err.cause?.code??err.code;
  if(code==='access_denied')return '授权已取消或被拒绝';
  if(code==='expired_token')return '二维码已过期';
  if(code==='invalid_grant')return '授权已失效，请重新授权';
  if(code==='invalid_client')return '应用凭据无效';
  if(code==='invalid_scope')return '请求的权限无效或未开通';
  if(err.name==='TimeoutError'||code==='ETIMEDOUT')return stage+'超时';
  if(err.message==='fetch failed')return stage+'失败，请检查网络连接';
  return stage+'失败'+(code&&/^[\w.-]{1,64}$/.test(code)?'（'+code+'）':'');
}

// The device grant belongs to this app and the same owner as the robot.
// Only the QR matrix and authorization status leave the worker.
export function userAuth(data,env,feishu,register=registerApp) {
  const file=join(data,'feishu-user.json'), status=join(data,'feishu-user-status.json');
  const client_id=env.FEISHU_APP_ID, client_secret=env.FEISHU_APP_SECRET;
  const accounts=feishu.brand==='lark'?'https://accounts.larksuite.com':'https://accounts.feishu.cn';
  let current=read(file), device, grant=read(status)?.grant;
  let pending;
  function report(phase,more={}){atomic(status,{grant,phase,...more})}
  async function oauth(path,body) {
    const headers={'Content-Type':'application/x-www-form-urlencoded'};
    const form=new URLSearchParams({client_id,...body});
    if(path==='/oauth/v1/device_authorization')
      headers.Authorization='Basic '+Buffer.from(client_id+':'+client_secret).toString('base64');
    else form.set('client_secret',client_secret);
    const res=await fetch(accounts+path,{method:'POST',body:form,
      headers,signal:AbortSignal.timeout(12000),redirect:'error'});
    return res.json();
  }
  function scan(url,expires){
    const modules=QRCode.create(url,{errorCorrectionLevel:'M'}).modules;
    report('scan',{expires,qr:Array.from(modules.data).join(''),size:modules.size});
  }
  async function begin(send,signal) {
    const scopes=readScopes.split(' ');
    const readOnly=['im:message:readonly'];
    let warning;
    if(env.CALA_FEISHU_MANAGED==='1'){
      const granted=async()=>{
        const {scopes:all}=await feishu('/application/v6/scopes').catch(err=>{throw Error(failure('查询应用权限',err))});
        return new Set(all.filter(g=>g.scope_type==='user'&&g.grant_status===1).map(g=>g.scope_name));
      };
      const active=await granted();
      const missingSend=sendScopes.filter(name=>!active.has(name));
      // A first scan can enable /ai even when the app cannot send as the owner.
      if(send&&!current&&missingSend.length){
        warning=missingPermissions(missingSend);
        send=false;
      }
      scopes.push(...(send?sendScopes:readOnly));
      const missing=scopes.filter(name=>!active.has(name));
      if(missing.length&&!signal.aborted){
        const result=await register({appId:client_id,source:'cala',domain:new URL(accounts).hostname,signal,
          addons:{preset:false,scopes:{user:missing}},
          onQRCodeReady:({url,expireIn})=>{if(!signal.aborted)scan(url,Date.now()+expireIn*1000)}})
          .catch(err=>{throw Error(missingPermissions(missing)+'。'+failure('申请权限',err))});
        if(signal.aborted)return;
        if(result.client_id!==client_id)throw Error('扫码授权的应用与当前机器人不一致');
        const updated=await granted();
        const remaining=scopes.filter(name=>!updated.has(name));
        if(remaining.length)throw Error(missingPermissions(remaining));
      }
    }else scopes.push(...(send?sendScopes:readOnly));
    if(signal.aborted)return;
    const result=await oauth('/oauth/v1/device_authorization',{scope:[...scopes,'offline_access'].join(' ')})
      .catch(err=>{throw Error(failure('获取授权二维码',err))});
    if(signal.aborted)return;
    const url=result.verification_uri_complete;
    if(!url||!result.device_code)throw Error(failure('获取授权二维码',{code:result.error||result.code}));
    const expires=Date.now()+result.expires_in*1000;
    device={code:result.device_code,expires,interval:(result.interval||5)*1000,next:0,warning};
    scan(url,expires);
  }
  async function exchange(body) {
    const token=await oauth('/oauth/v3/token',body);
    if(device && ['authorization_pending','slow_down'].includes(token.error)){
      if(token.error==='slow_down')device.interval+=5000;
      device.next=Date.now()+device.interval;
      return;
    }
    if(!token.access_token)throw Error(failure(device?'扫码授权':'刷新授权',{code:token.error||token.code}));
    if(device){
      const me=await feishu.user(token.access_token,'/authen/v1/user_info');
      if(me.open_id!==env.FEISHU_OWNER_OPEN_ID||(env.FEISHU_TENANT_KEY&&me.tenant_key!==env.FEISHU_TENANT_KEY))
        throw Error('请使用连接此机器人的本人账号');
    }
    const scopes=new Set((token.scope||current?.scope||'').split(' '));
    current={grant,client_id,access:token.access_token,refresh:token.refresh_token,
      expires:Date.now()+token.expires_in*1000,scope:[...scopes].join(' '),
      canSend:sendScopes.every(s=>scopes.has(s)),since:current?.since??Date.now()};
    atomic(file,current);
    report('connected',{canSend:current.canSend,message:device?.warning});
    device=undefined;
  }
  function clear(){
    pending?.abort();
    pending=current=device=undefined;
    rmSync(file,{force:true});
  }
  function failed(message){
    device=undefined;
    if(current&&current.expires>Date.now())report('connected',{canSend:current.canSend,message});
    else {clear();report('error',{message})}
  }
  return async route=>{
    if(!route.grant){
      if(grant||current){clear();grant=undefined;report('idle')}
      return;
    }
    try{
      if(grant!==route.grant){
        // Keep a valid read grant while requesting permission to send.
        if(route.visibility==='original'&&current&&current.grant===grant&&current.client_id===client_id&&
          !current.canSend&&current.expires>Date.now()){
          pending?.abort();
          device=undefined;
          current.grant=route.grant;
          atomic(file,current);
        }else clear();
        grant=route.grant;
        report('starting');
        const controller=pending=new AbortController();
        // A tenant QR can remain open for minutes. Mentions and existing jobs
        // must keep working while the owner scans or cancels it.
        void begin(route.visibility==='original',controller.signal).catch(err=>{
          if(!controller.signal.aborted)failed(err.message);
        }).finally(()=>{if(pending===controller)pending=undefined});
      }else if(device){
        if(device.expires<=Date.now())throw Error('二维码已过期');
        if(device.next<=Date.now())await exchange({grant_type:'urn:ietf:params:oauth:grant-type:device_code',device_code:device.code});
      }else if(!pending&&(!current||current.grant!==grant||current.client_id!==client_id)){
        if(read(status)?.phase!=='error')report('error',{message:'请重新授权'});
        return;
      }else if(!pending&&current.expires<=Date.now()+90000){
        if(!current.refresh)throw Error('请重新授权');
        await exchange({grant_type:'refresh_token',refresh_token:current.refresh});
      }
      if(!current||current.expires<=Date.now())return;
      const access=current.access;
      return Object.assign(feishu.user.bind(null,access),{canSend:current.canSend,since:current.since,
        resource:item=>feishu.resource(item,access)});
    }catch(err){
      if((err instanceof TypeError||err.name==='TimeoutError')&&(device||current))return;
      if(device)failed(err.message);
      else {clear();report('error',{message:err.message})}
    }
  };
}
