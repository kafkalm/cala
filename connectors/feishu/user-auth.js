import {join} from 'node:path';
import {rmSync} from 'node:fs';
import {registerApp} from '@larksuiteoapi/node-sdk';
import QRCode from 'qrcode';
import {atomic,read} from './setup-state.js';

const readScopes='search:message im:chat:read im:message.group_msg:get_as_user im:message.p2p_msg:get_as_user';
const sendScopes='im:message im:message.send_as_user';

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
    if(path==='/oauth/v1/device_authorization')
      headers.Authorization='Basic '+Buffer.from(client_id+':'+client_secret).toString('base64');
    const res=await fetch(accounts+path,{method:'POST',body:new URLSearchParams({client_id,client_secret,...body}),
      headers,signal:AbortSignal.timeout(12000),redirect:'error'});
    return res.json();
  }
  function scan(url,expires){
    const modules=QRCode.create(url,{errorCorrectionLevel:'M'}).modules;
    report('scan',{expires,qr:Array.from(modules.data).join(''),size:modules.size});
  }
  async function begin(send,signal) {
    const scopes=[...readScopes.split(' '),...(send?sendScopes.split(' '):['im:message:readonly'])];
    if(env.CALA_FEISHU_MANAGED==='1'){
      const granted=async()=>{
        const {scopes:all}=await feishu('/application/v6/scopes');
        return scopes.filter(name=>!all?.some(g=>g.scope_type==='user'&&g.scope_name===name&&g.grant_status===1));
      };
      const missing=await granted();
      if(missing.length&&!signal.aborted){
        const result=await register({appId:client_id,source:'cala',domain:new URL(accounts).hostname,signal,
          addons:{preset:false,scopes:{user:missing}},
          onQRCodeReady:({url,expireIn})=>{if(!signal.aborted)scan(url,Date.now()+expireIn*1000)}});
        if(signal.aborted)return;
        if(result.client_id!==client_id||(await granted()).length)throw Error('应用权限未开通，请确认授权后重试');
      }
    }
    if(signal.aborted)return;
    const result=await oauth('/oauth/v1/device_authorization',{scope:[...scopes,'offline_access'].join(' ')});
    if(signal.aborted)return;
    const url=result.verification_uri_complete;
    if(!url||!result.device_code)throw Error('请检查应用的用户授权权限');
    const expires=Date.now()+result.expires_in*1000;
    device={code:result.device_code,expires,interval:(result.interval||5)*1000,next:0};
    scan(url,expires);
  }
  async function exchange(body) {
    const token=await oauth('/oauth/v3/token',body);
    if(device && ['authorization_pending','slow_down'].includes(token.error)){
      if(token.error==='slow_down')device.interval+=5000;
      device.next=Date.now()+device.interval;
      return;
    }
    if(!token.access_token)throw Error('授权已取消或失效，请重新授权');
    if(device){
      const me=await feishu.user(token.access_token,'/authen/v1/user_info');
      if(me.open_id!==env.FEISHU_OWNER_OPEN_ID||(env.FEISHU_TENANT_KEY&&me.tenant_key!==env.FEISHU_TENANT_KEY))
        throw Error('请使用连接此机器人的本人账号');
    }
    const scopes=new Set((token.scope||current?.scope||'').split(' '));
    current={grant,client_id,access:token.access_token,refresh:token.refresh_token,
      expires:Date.now()+token.expires_in*1000,scope:[...scopes].join(' '),
      canSend:sendScopes.split(' ').every(s=>scopes.has(s)),since:current?.since??Date.now()};
    atomic(file,current);
    device=undefined;
    report('connected',{canSend:current.canSend});
  }
  function clear(){
    pending?.abort();
    pending=current=device=undefined;
    rmSync(file,{force:true});
  }
  return async route=>{
    if(!route.grant){
      if(grant||current){clear();grant=undefined;report('idle')}
      return;
    }
    try{
      if(grant!==route.grant){
        clear();grant=route.grant;
        report('starting');
        const controller=pending=new AbortController();
        // A tenant QR can remain open for minutes. Mentions and existing jobs
        // must keep working while the owner scans or cancels it.
        void begin(route.visibility==='original',controller.signal).catch(()=>{
          if(!controller.signal.aborted)report('error',{message:'无法授权，请检查应用权限后重试'});
        }).finally(()=>{if(pending===controller)pending=undefined});
      }else if(pending){
        return;
      }else if(device){
        if(device.expires<=Date.now())throw Error('二维码已过期');
        if(device.next<=Date.now())await exchange({grant_type:'urn:ietf:params:oauth:grant-type:device_code',device_code:device.code});
      }else if(!current||current.grant!==grant||current.client_id!==client_id){
        if(read(status)?.phase!=='error')report('error',{message:'请重新授权'});
        return;
      }else if(current.expires<=Date.now()+90000){
        if(!current.refresh)throw Error('请重新授权');
        await exchange({grant_type:'refresh_token',refresh_token:current.refresh});
      }
      if(!current)return;
      return Object.assign(feishu.user.bind(null,current.access),{canSend:current.canSend,since:current.since});
    }catch(err){
      if((err instanceof TypeError||err.name==='TimeoutError')&&(device||current))return;
      clear();
      report('error',{message:err.message});
    }
  };
}
