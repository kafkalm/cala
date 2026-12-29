import {readFileSync} from 'node:fs';
import {join} from 'node:path';

export function clients(env, data) {
  const lark = env.FEISHU_BRAND === 'lark';
  const base = lark ? 'https://open.larksuite.com/open-apis' : 'https://open.feishu.cn/open-apis';
  const origin = env.CALA_URL || 'http://127.0.0.1:4318';
  const auth = env.CALA_TOKEN || readFileSync(join(data,'token'),'utf8').trim();
  async function request(url, method, body, headers) {
    const res = await fetch(url,{method,headers:{'Content-Type':'application/json',...headers},
      body: body === undefined ? undefined : JSON.stringify(body),signal:AbortSignal.timeout(12000), redirect:'error'});
    const result = await res.json();
    if (result.state==='delivery_unknown'||result.state==='pending') throw Error('操作结果待确认，请在连接恢复后重试');
    if (!res.ok || result.code) {
      const detail=[result.msg,result.error?.message,result.error].find(s=>typeof s==='string'&&s.trim());
      const message=detail||('HTTP '+res.status);
      throw Object.assign(Error(result.code?result.code+' · '+message:message),{code:result.code});
    }
    return result;
  }
  const cala = (path,body,method=body===undefined?'GET':'POST',key) =>
    request(origin+path,method,body,{Authorization:'Bearer '+auth,...(key?{'Idempotency-Key':key}:{})});
  let token, expiry=0;
  async function authorize() {
    if(Date.now()>=expiry) {
      const result = await request(base+'/auth/v3/tenant_access_token/internal','POST',
        {app_id:env.FEISHU_APP_ID,app_secret:env.FEISHU_APP_SECRET},{});
      token=result.tenant_access_token;
      expiry=Date.now()+(result.expire-120)*1000;
    }
  }
  async function feishu(path,body,method=body===undefined?'GET':'POST') {
    await authorize();
    const result=await request(base+path,method,body,{Authorization:'Bearer '+token});
    return result.data ?? result;
  }
  feishu.user=async (access,path,body,method=body===undefined?'GET':'POST')=>{
    const result=await request(base+path,method,body,{Authorization:'Bearer '+access});
    return result.data ?? result;
  };
  feishu.brand=lark?'lark':'feishu';
  feishu.resource=async ({message,key,type},access)=>{
    if(!access)await authorize();
    const path='/im/v1/messages/'+encodeURIComponent(message)+'/resources/'+encodeURIComponent(key)+'?type='+type;
    const response=await fetch(base+path,{headers:{Authorization:'Bearer '+(access||token)},redirect:'error',signal:AbortSignal.timeout(20000)});
    if(!response.ok)throw Error('无法下载附件，请检查资源读取权限');
    const chunks=[];let size=0;
    for await(const chunk of response.body){
      size+=chunk.length;
      if(size>8*1024*1024)throw Error('单个附件上限为 8 MiB');
      chunks.push(chunk);
    }
    return Buffer.concat(chunks);
  };
  return {cala,feishu};
}
