import {readFileSync} from 'node:fs';
import {join} from 'node:path';

export function clients(env, data) {
  const origin = env.CALA_URL || 'http://127.0.0.1:4318';
  const auth = env.CALA_TOKEN || readFileSync(join(data,'token'),'utf8').trim();
  async function request(url, method, body, headers) {
    const res = await fetch(url,{method,headers:{'Content-Type':'application/json',...headers},
      body: body === undefined ? undefined : JSON.stringify(body),signal:AbortSignal.timeout(12000), redirect:'error'});
    const result = await res.json();
    if (result.state==='delivery_unknown'||result.state==='pending') throw Error('操作结果待确认，请在连接恢复后重试');
    if (!res.ok || result.code) throw Error(result.error || result.msg || ('HTTP '+res.status));
    return result;
  }
  const cala = (path,body,method=body===undefined?'GET':'POST',key) =>
    request(origin+path,method,body,{Authorization:'Bearer '+auth,...(key?{'Idempotency-Key':key}:{})});
  let token, expiry=0;
  async function feishu(path,body,method=body===undefined?'GET':'POST') {
    if(Date.now()>=expiry) {
      const result = await request('https://open.feishu.cn/open-apis/auth/v3/tenant_access_token/internal','POST',
        {app_id:env.FEISHU_APP_ID,app_secret:env.FEISHU_APP_SECRET},{});
      token=result.tenant_access_token;
      expiry=Date.now()+(result.expire-120)*1000;
    }
    const result=await request('https://open.feishu.cn/open-apis'+path,method,body,{Authorization:'Bearer '+token});
    return result.data ?? result;
  }
  return {cala,feishu};
}
