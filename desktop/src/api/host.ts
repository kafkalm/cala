import type { WorkspaceApi } from './workspace';
import { uiText } from '../i18n';
import { remoteOperation } from '../../remote-operation.cjs';
import { operations as routes } from '../../workspace-routes.cjs';
import { newId } from '../ui/newId';

type NativeReply = { scope?: string; status: number; mime: string; data: string };
type NativeMobile = {
  paired: boolean;
  scope: string;
  call(body: { op: 'scanPairingCode'; title: string; manual: string }): Promise<string>;
  call(body: { op: 'pastePairingLink' }): Promise<string>;
  call(body: Record<string, unknown>): Promise<NativeReply>;
};
export type DirectoryChoice = { name: string; path?: string };
export type DockIconMode = 'light' | 'dark';
type HostWindow = Window & {
  calaMobile?: NativeMobile;
  calaDockIcon?: (mode?: DockIconMode) => Promise<DockIconMode>;
  calaWorkspace?: {
    revealFile: (path: string) => Promise<void>;
    openTerminalPath: (path: string) => Promise<string>;
    pickDirectory: (defaultPath?: string) => Promise<DirectoryChoice | null>;
    pickExtension: (kind: 'zip' | 'directory') => Promise<string | null>;
  };
};

export const { calaMobile: nativeMobile, calaDockIcon: dockIcon, calaWorkspace: filePicker } = window as HostWindow;
export const supportsTerminal = !nativeMobile;
const tokenKey = 'cala.mobile.deviceToken';
export const deviceToken = () =>
  nativeMobile ? (nativeMobile.paired ? 'native' : null) : sessionStorage.getItem(tokenKey);
// Host administration follows the connection, independently of which UI is open.
// For example, /app can be paired to another machine and still has desktop navigation.
export const canManageDevices = () => !deviceToken();
// Core's /v1/hosts routes require host credentials, including for edits to peer sources.
export const canEditTopicSources = (hostId: string) => !hostId || canManageDevices();

const browserScopeKey = 'cala.mobile.browserScope';
export function pairedStorageScope() {
  if (nativeMobile) return nativeMobile.scope;
  if (!deviceToken()) return '';
  const existing = sessionStorage.getItem(browserScopeKey);
  if (existing) return existing;
  const scope = 'browser.' + newId();
  sessionStorage.setItem(browserScopeKey, scope);
  return scope;
}
const segment = encodeURIComponent;
type Args = Record<string, any>;

async function request(path: string, method = 'GET', body?: unknown, key?: string) {
  const scope = pairedStorageScope();
  const token = path === '/v1/pairing/claim' ? null : deviceToken();
  const response = nativeMobile
    ? await nativeMobile.call({ op: 'request', path, method, body, key, scope }).then(
        (reply) =>
          new Response(reply.status === 204 ? null : Uint8Array.from(atob(reply.data), (c) => c.charCodeAt(0)), {
            status: reply.status,
            headers: { 'Content-Type': reply.mime },
          }),
      )
    : await fetch(path, {
        method,
        redirect: 'error',
        cache: 'no-store',
        signal: path === '/v1/race-criteria' || (path === '/v1/projects' && body && typeof body === 'object' && 'clone_url' in body && body.clone_url) || /^\/v1\/connectors\/[^/]+\/install$/.test(path)
          ? undefined
          : AbortSignal.timeout(
              path === '/v1/peers/ssh' ? 180000 : /^\/v1\/(peers\/code|pairing\/code)/.test(path) ? 60000 : 15000,
            ),
        headers: {
          ...(token ? { Authorization: 'Bearer ' + token } : {}),
          ...(key ? { 'Idempotency-Key': key } : {}),
          ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
        },
        body: body === undefined ? undefined : JSON.stringify(body),
      });
  if (nativeMobile && scope !== nativeMobile.scope) throw Error(uiText('pairingChanged'));
  if (response.ok) return response;
  const error = await response.json().catch(() => null);
  if (response.status === 401 && token && deviceToken() === token) {
    if (nativeMobile) {
      nativeMobile.paired = false;
      nativeMobile.scope = '';
      if (scope) indexedDB.deleteDatabase('cala.mobile.' + scope);
    }
    if (scope)
      for (const key of Object.keys(localStorage))
        if (key.startsWith('cala.mobile.' + scope + '.')) localStorage.removeItem(key);
    sessionStorage.removeItem(browserScopeKey);
    sessionStorage.removeItem(tokenKey);
    window.dispatchEvent(new Event('cala:unpaired'));
  }
  throw Object.assign(Error('HTTP ' + response.status + (error?.error ? ' · ' + error.error : '')), {
    status: response.status,
  });
}

export function focusPairingInput(id: string) {
  return nativeMobile!.call({ op: 'focusInput', id });
}

export function scanPairingCode() {
  return nativeMobile!.call({
    op: 'scanPairingCode',
    title: uiText('scanToPair'),
    manual: uiText('enterPairingCode'),
  });
}

export function openCameraSettings() {
  return nativeMobile!.call({ op: 'openCameraSettings' });
}

export function pastePairingLink() {
  return nativeMobile!.call({ op: 'pastePairingLink' });
}

export async function pairDevice(code: string, deviceName = uiText('toolsBrowser')) {
  if (nativeMobile) {
    const result = await nativeMobile.call({
      op: nativeMobile.paired ? 'addHost' : 'pair', invitation: code, scope: nativeMobile.scope,
    });
    nativeMobile.scope = result.scope || '';
    nativeMobile.paired = true;
    return;
  }
  const response = await request(
    code.startsWith('cala://pair#') || /^\d{8}$/.test(code.replace(/[\s-]/g, '')) ? '/v1/pairing/code/claim' : '/v1/pairing/claim',
    'POST',
    { code, device_name: deviceName },
  );
  const { token, device_id } = await response.json();
  sessionStorage.setItem(browserScopeKey, 'browser.' + (device_id || newId()));
  sessionStorage.setItem(tokenKey, token);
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
  const { hostId = '', botOwner, idempotencyKey, meshRoute: _meshRoute, ...body } = (args ?? {}) as Args;
  if (!Object.hasOwn(routes, op)) throw Error(uiText('unsupportedOperation', { name: op }));
  const [path, method = 'GET', payload] = routes[op](body);
  const owner = botOwner || hostId;
  const target = owner && op !== 'closePortPreview' ? onHost(owner, path) : path;
  if (op === 'terminalTicket' || op === 'portPreview' || op === 'closePortPreview')
    return requestValue(target, method, payload) as Promise<T>;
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
