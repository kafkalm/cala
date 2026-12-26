const {uiText}=require('./src/i18n/catalog.cjs');
const randomUUID = () => globalThis.crypto.randomUUID();

// Keep the key until the destination confirms the outcome, including across manual retries.
const pending = new Map();

async function remoteOperation(api, {target, method, payload, key, hostId, file = false}) {
  if ((!hostId && !(key && /\/tasks\/[^/]+\/(reply|steer)$/.test(target))) || method === 'GET') return api(target, method, payload, key, file);

  // A pending operation may outlive the settings dialog. Keep credentials out of the retry map.
  let fingerprint = key || JSON.stringify([target, method, payload]);
  if (method === 'PUT' && target.includes('/connectors/slack/setup')) {
    const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(fingerprint));
    fingerprint = new Uint8Array(hash).join('.');
  }
  const id = key || pending.get(fingerprint) || randomUUID();
  if (!key) pending.set(fingerprint, id);
  try {
    const result = await api(target, method, payload, id, file);
    if (result?.operation_id !== id || !['pending', 'delivery_unknown'].includes(result.state)) {
      pending.delete(fingerprint);
      return result;
    }
  } catch (error) {
    if (error.status && error.status < 500) {
      pending.delete(fingerprint);
      throw error;
    }
  }

  let receipt;
  try {
    receipt = await api(!hostId ? '/v1/operations/' + id : (target.startsWith('/v1/workspace/v2/') ? '/v1/workspace/v2/hosts/' : '/v1/hosts/') + encodeURIComponent(hostId) + '/operations/' + id);
  } catch (error) {
    // Failure to read a receipt is not a rejection of the original POST.
  }
  if (receipt?.state === 'finished') {
    pending.delete(fingerprint);
    if (receipt.status >= 400) {
      throw Object.assign(Error('HTTP ' + receipt.status + ': ' + JSON.stringify(receipt.result)), {status:receipt.status});
    }
    return receipt.result;
  }
  throw Error(uiText('operationUnknown',{id}));
}

module.exports = {remoteOperation};
