import {pair} from './pair.mjs';
export {CalaPair} from './pair.mjs';

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname.startsWith('/v1/pair/')) return pair(request, env);
    return new Response(null, {status: 404});
  }
};
