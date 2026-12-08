// Run on the Cala executor. OAuth credentials stay on this host.
import { createServer } from 'node:http';
import { createHash, randomBytes, randomUUID, createPublicKey, verify } from 'node:crypto';
import { readFile, writeFile, mkdir, rename } from 'node:fs/promises';
import { join } from 'node:path';
import { homedir } from 'node:os';
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';

const account = process.env.CALA_CHATGPT_ACCOUNT ?? process.argv[2] ?? 'default';
assert(/^[a-zA-Z0-9_-]+$/.test(account), 'Invalid account');
const dir = join(process.env.CALA_DATA_DIR || join(homedir(), '.cala'), 'chatgpt');
await mkdir(dir, {recursive:true, mode:0o700});
const path = join(dir, account + '.json');
async function optional(path) {
  try {return await readFile(path, 'utf8')} catch (e) {if (e.code !== 'ENOENT') throw e;}
}
const prior = JSON.parse(await optional(path) ?? 'null');
const host = join(dir, 'host-id');
try {await writeFile(host, 'urn:uuid:' + randomUUID(), {mode:0o600, flag:'wx'})}
catch (e) {if (e.code !== 'EEXIST') throw e;}
const random = () => randomBytes(32).toString('base64url');
const state = random(), nonce = random(), verifier = random();
const issuer = 'https://auth.openai.com', resource = 'https://api.openai.com/v1';
const scope = 'openid profile email offline_access resource.invoke chatgpt.tokens.use.direct';
let redirect, pending = false;
const server = createServer(async (req,res) => {
  const callback = new URL(req.url, 'http://127.0.0.1');
  if (pending || callback.pathname !== '/auth/callback' || callback.searchParams.get('state') !== state) {
    res.writeHead(400).end('Invalid callback'); return;
  }
  pending = true;
  try {
    const code = callback.searchParams.get('code');
    const id = callback.searchParams.get('client_id') || prior?.client_id;
    assert(code && id && id !== 'dynamic_agent_client' && (!prior || prior.client_id === id), 'Authorization was declined or incomplete');
    const response = await fetch(issuer + '/api/accounts/oauth/token', {method:'POST', body:new URLSearchParams({
      grant_type:'authorization_code', code, client_id:id, code_verifier:verifier, redirect_uri:redirect, resource
    })});
    assert(response.ok, 'Token exchange failed (' + response.status + ')');
    const token = await response.json();
    assert(token.scope?.split(' ').includes('chatgpt.tokens.use.direct') && token.access_token && token.refresh_token, 'Plan permission missing');
    const [header, payload, sig] = token.id_token.split('.');
    const decode = value => JSON.parse(Buffer.from(value,'base64url'));
    const {kid, alg} = decode(header);
    const keys = await (await fetch(issuer + '/.well-known/jwks.json')).json();
    const jwk = keys.keys.find(k => k.kid === kid && k.kty === 'RSA');
    assert(alg === 'RS256' && jwk && verify('RSA-SHA256',Buffer.from(header+'.'+payload),createPublicKey({key:jwk,format:'jwk'}),Buffer.from(sig,'base64url')), 'Invalid identity signature');
    const claims = decode(payload);
    assert(claims.iss === issuer && [claims.aud].flat().includes(id) && claims.exp > Date.now()/1000 && claims.nonce === nonce && claims.sub && (!prior || prior.sub === claims.sub), 'Identity mismatch');
    assert(Number(token.expires_in)>0, 'Missing token expiry');
    const tmp = path + '.' + randomUUID();
    await writeFile(tmp, JSON.stringify({...token,client_id:id,sub:claims.sub,expires_at:Math.floor(Date.now()/1000)+Number(token.expires_in)}),{mode:0o600,flag:'wx'});
    await rename(tmp,path);
    res.end('Connected to Cala. You can close this window.');
    console.log('ChatGPT connected');
  } catch(e) {console.error(e.message);process.exitCode=1;res.writeHead(400).end('Could not connect. See the Cala terminal.');}
  finally {clearTimeout(timer);server.close();}
});
await new Promise((resolve,reject)=>server.once('error',reject).listen(0,'127.0.0.1',resolve));
redirect = 'http://127.0.0.1:'+server.address().port+'/auth/callback';
const url = new URL(issuer+'/api/accounts/authorize');
url.search = new URLSearchParams({client_id:prior?.client_id || 'dynamic_agent_client',ext_agent_host_id:await readFile(host,'utf8'),...(prior?{id_token_hint:prior.id_token}:{agent_name_hint:'Cala'}),response_type:'code',redirect_uri:redirect,scope,resource,state,nonce,code_challenge_method:'S256',code_challenge:createHash('sha256').update(verifier).digest('base64url')});
const timer = setTimeout(()=>{console.error('Authorization timed out');process.exitCode=1;server.close()},300000);
const opener = process.platform==='darwin'?'open':process.platform==='win32'?'rundll32':'xdg-open';
const child=spawn(opener,process.platform==='win32'?['url.dll,FileProtocolHandler',url.href]:[url.href],{stdio:'ignore'});
child.on('error',()=>console.error('Open the authorization URL on the executor.'));
if (!prior) console.log(url.href);
