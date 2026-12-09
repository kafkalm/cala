import {pair} from './pair.mjs';
export {CalaPair} from './pair.mjs';
// Each registered executor owns one named tunnel. Reconcile by name so that a
// failed DNS update or a lost response can be retried with the same identity.
async function provision(env, label, port, hostname) {
  const account = '/accounts/' + env.ACCOUNT_ID + '/cfd_tunnel';
  const zone = '/zones/' + env.ZONE_ID + '/dns_records';
  async function api(path, method = 'GET', body) {
    const res = await fetch('https://api.cloudflare.com/client/v4' + path, {
      method,
      headers: { Authorization: 'Bearer ' + env.CF_TUNNEL_API_TOKEN, 'Content-Type': 'application/json' },
      body: body && JSON.stringify(body)
    });
    if (!res.ok) throw new Error('Cloudflare API ' + res.status);
    return (await res.json()).result;
  }
  const tunnels = await api(account + '?is_deleted=false&name=' + label);
  const tunnel = tunnels.find(t => t.name === label) ??
    await api(account, 'POST', { name: label, config_src: 'cloudflare' });
  const base = account + '/' + tunnel.id;
  await api(base + '/configurations', 'PUT', { config: { ingress: [
    { hostname, path: '^/v1/pairing/channel$', service: 'http://127.0.0.1:' + port },
    { service: 'http_status:404' }
  ] } });
  const records = await api(zone + '?name=' + hostname);
  const content = tunnel.id + '.cfargotunnel.com';
  if (records.length === 0) {
    await api(zone, 'POST', { type: 'CNAME', name: hostname, content, proxied: true });
  } else if (!records.some(r => r.type === 'CNAME' && r.proxied && r.content === content)) {
    throw new Error('Hostname already in use');
  }
  return { token: await api(base + '/token'), hostname };
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if(url.pathname.startsWith('/v1/pair/')) return pair(request,env);
    const headers = { 'Cache-Control': 'no-store' };
    if (url.pathname === '/v1/connect/region' && request.method === 'GET') {
      return Response.json({ country: request.cf?.country ?? null }, { headers });
    }
    if (url.pathname !== '/v1/connect/tunnel' || request.method !== 'POST') {
      return new Response(null, { status: 404 });
    }
    const proof = request.headers.get('Authorization')?.match(/^Bearer ([0-9a-f]{64})$/)?.[1];
    if (!proof) return new Response(null, { status: 401 });
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(proof));
    const id = Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2,'0')).join('');
    if (!env.EXECUTOR_DIGESTS?.split(',').includes(id)) return new Response(null, { status: 403 });
    const port = (await request.json().catch(() => null))?.port;
    if (!Number.isInteger(port) || port < 1 || port > 65535) return new Response(null, { status: 400 });
    const label = 'core-' + id.slice(0,32);
    try {
      return Response.json(await provision(env, label, port, label + '.' + url.hostname), { headers });
    } catch {
      return new Response(null, { status: 503, headers });
    }
  }
};
