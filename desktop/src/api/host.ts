import type { WorkspaceApi } from './workspace';
import { uiText } from '../i18n';
import { remoteOperation } from '../../remote-operation.cjs';
import { operations as routes } from '../../workspace-routes.cjs';

type NativeReply = { status: number; mime: string; data: string };
type NativeMobile = {
  paired: boolean;
  scope: string;
  call(body: { op: 'scanPairingCode'; title: string; manual: string }): Promise<string>;
  call(body: { op: 'pastePairingLink' }): Promise<string>;
  call(body: { op: 'pair' | 'addHost'; invitation: string; scope: string }): Promise<{ scope: string }>;
  call(body: { op: 'focusInput'; id: string } | { op: 'openCameraSettings' }): Promise<void>;
  call(body: { op: 'request'; path: string; method: string; body?: unknown; key?: string; scope: string }): Promise<NativeReply>;
};
declare global {
  interface Window {
    calaMobile: NativeMobile;
  }
}
const { calaMobile } = window;
export const connectedToCore = () => calaMobile.paired;
export const pairedStorageScope = () => calaMobile.scope;
// Core's /v1/hosts routes require host credentials, including for edits to peer sources.
export const canEditTopicSources = (hostId: string) => !hostId;

const segment = encodeURIComponent;
type Args = Record<string, any>;

async function request(path: string, method = 'GET', body?: unknown, key?: string) {
  const scope = pairedStorageScope();
  const reply = await calaMobile.call({ op: 'request', path, method, body, key, scope });
  if (scope !== calaMobile.scope) throw Error(uiText('pairingChanged'));
  const response = new Response(reply.status === 204 ? null : Uint8Array.from(atob(reply.data), (c) => c.charCodeAt(0)), {
    status: reply.status,
    headers: { 'Content-Type': reply.mime },
  });
  if (response.ok) return response;
  if (response.status === 401 && calaMobile.paired) {
    calaMobile.paired = false;
    calaMobile.scope = '';
    indexedDB.deleteDatabase('cala.mobile.' + scope);
    for (const key of Object.keys(localStorage))
      if (key.startsWith('cala.mobile.' + scope + '.')) localStorage.removeItem(key);
    window.dispatchEvent(new Event('cala:unpaired'));
  }
  const error = await response.json().catch(() => null);
  throw Object.assign(Error('HTTP ' + response.status + (error?.error ? ' · ' + error.error : '')), {
    status: response.status,
  });
}

export function focusPairingInput(id: string) {
  return calaMobile.call({ op: 'focusInput', id });
}

export function scanPairingCode() {
  return calaMobile.call({
    op: 'scanPairingCode',
    title: uiText('scanToPair'),
    manual: uiText('enterPairingCode'),
  });
}

export function openCameraSettings() {
  return calaMobile.call({ op: 'openCameraSettings' });
}

export function pastePairingLink() {
  return calaMobile.call({ op: 'pastePairingLink' });
}

export async function pairDevice(code: string) {
  const result = await calaMobile.call({
    op: calaMobile.paired ? 'addHost' : 'pair', invitation: code, scope: calaMobile.scope,
  });
  calaMobile.scope = result.scope;
  calaMobile.paired = true;
}

async function requestValue(path: string, method = 'GET', payload?: unknown, key?: string, file = false) {
  const response = await request(path, method, payload, key);
  if (file) {
    const mime = response.headers.get('content-type') || 'text/plain';
    if (mime.startsWith('image/') || ['application/pdf', 'application/octet-stream'].includes(mime.split(';')[0])) {
      const blob = await response.blob();
      const src = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result));
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(blob);
      });
      return { mime, src };
    }
    return { mime, text: await response.text() };
  }
  return response.status === 204 ? {} : response.json();
}
const onHost = (id: string, path: string) => '/v1/workspace/v2/hosts/' + segment(id) + path.slice(3);
export const pairedHost: WorkspaceApi = async <T>(op: string, args?: unknown) => {
  const { hostId = '', botOwner, idempotencyKey, ...body } = (args ?? {}) as Args;
  if (!Object.hasOwn(routes, op)) throw Error(uiText('unsupportedOperation', { name: op }));
  const [path, method = 'GET', payload] = routes[op](body);
  const owner = botOwner || hostId;
  const target = owner ? onHost(owner, path) : path;
  // Keep both the write and its receipt lookup on the selected Core's Mesh.
  const send: typeof requestValue = botOwner
    ? (route, ...args) => requestValue(onHost(hostId, route), ...args)
    : requestValue;
  return remoteOperation(send, {
    target,
    method,
    payload,
    key: idempotencyKey,
    hostId: owner,
    file: op === 'sessionFile',
  }) as Promise<T>;
};
