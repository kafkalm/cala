// One registry for both cala.now and the cala.net.cn forwarding endpoint.
// The invitation is temporary; device credentials stay on the two Cores.
const json = (body, status = 200) => Response.json(body, {status, headers:{'Cache-Control':'no-store'}});
export class CalaPair {
  constructor(state) { this.storage = state.storage; }
  async fetch(request) {
    const path = new URL(request.url).pathname;
    const now = Math.floor(Date.now()/1000);
    const input = await request.json().catch(()=>null);
    if (!input) return json({error:'Invalid request'},400);
    const ip = request.headers.get('X-Pair-Client') || 'unknown';
    return this.storage.transaction(async storage => {
      const rateKey = 'rate:' + ip;
      let rate = await storage.get(rateKey);
      if (!rate || rate.expires_at <= now) rate = {count:0,expires_at:now+60};
      if (++rate.count > 30) return json({error:'Too many attempts. Try again in a minute.'},429);
      await storage.put(rateKey,rate);
      const alarm=await storage.getAlarm();
      if(!alarm || alarm>(now+60)*1000) await storage.setAlarm((now+60)*1000);
      if(path === '/v1/pair/codes' && request.method === 'POST') {
        const {qr_payload, name, owner, expires_at} = input;
        if (!qr_payload || ![1,2].includes(qr_payload.version) || typeof qr_payload.host_id !== 'string' ||
            typeof qr_payload.code !== 'string' || typeof qr_payload.local_url !== 'string' ||
            typeof name !== 'string' || !name.trim() || name.length>80 ||
            !/^[a-f0-9]{32}$/.test(owner) || !Number.isInteger(expires_at) || expires_at<=now || expires_at>now+300 ||
            JSON.stringify(qr_payload).length>8192) return json({error:'Invalid invitation'},400);
        const previous = await storage.get('owner:'+owner);
        if(previous && previous.expires_at>now) return json(previous);
        let code;
        do {
          // Rejection sampling keeps all eight-digit strings equally likely.
          let number;
          do { number=crypto.getRandomValues(new Uint32Array(1))[0]; } while(number>=4200000000);
          code=String(number%100000000).padStart(8,'0');
        } while(await storage.get('code:'+code));
        const receipt={code,expires_at};
        await storage.put('code:'+code,{qr_payload,name:name.trim(),owner,expires_at});
        await storage.put('owner:'+owner,receipt);
        return json(receipt,201);
      }
      if(path === '/v1/pair/resolve' && request.method === 'POST') {
        if(!/^\d{8}$/.test(input.code)) return json({error:'Enter an eight-digit code'},400);
        const row=await storage.get('code:'+input.code);
        if(!row || row.expires_at<=now) return json({error:'Code expired or not found'},404);
        // Resolving does not consume the invitation: an offline host can be retried.
        // Core atomically consumes the underlying secret when pairing succeeds.
        return json({qr_payload:row.qr_payload,name:row.name,expires_at:row.expires_at});
      }
      if(path === '/v1/pair/codes' && request.method === 'DELETE') {
        const row=await storage.get('code:'+input.code);
        if(row && row.owner!==input.owner) return json({error:'Invalid owner'},403);
        if(row) await storage.delete(['code:'+input.code,'owner:'+row.owner]);
        return json({ok:true});
      }
      return json({error:'Not found'},404);
    });
  }
  async alarm() {
    const now=Math.floor(Date.now()/1000);
    let startAfter;
    let hasLiveRows = false;
    do {
      const page = await this.storage.transaction(async storage => {
        const rows = await storage.list({limit:128, ...(startAfter ? {startAfter} : {})});
        const keys = [...rows.keys()];
        const expired = keys.filter(key => rows.get(key).expires_at <= now);
        if (expired.length) await storage.delete(expired);
        return {next:keys.length === 128 ? keys.at(-1) : undefined, live:keys.length > expired.length};
      });
      startAfter = page.next;
      hasLiveRows ||= page.live;
    } while (startAfter);
    if (hasLiveRows) await this.storage.setAlarm((now+60)*1000);
  }
}
export async function pair(request,env) {
  const path=new URL(request.url).pathname;
  if(path==='/v1/pair/health') return json({service:'Cala Pair',country:request.cf?.country??null});
  if(Number(request.headers.get('Content-Length'))>12288) return json({error:'Request too large'},413);
  const body=await request.text();
  if(body.length>12288) return json({error:'Request too large'},413);
  const headers=new Headers({'Content-Type':'application/json'});
  const proxied=env.PAIR_PROXY_SECRET && request.headers.get('X-Pair-Proxy')===env.PAIR_PROXY_SECRET;
  headers.set('X-Pair-Client',proxied?request.headers.get('X-Pair-Client')||'proxy':request.headers.get('CF-Connecting-IP')||'unknown');
  return env.PAIR.get(env.PAIR.idFromName('cala-pair-v1')).fetch(new Request(request.url,{method:request.method,headers,body:body||undefined}));
}
