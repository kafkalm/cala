import { withMesh } from './mesh';
import { pairedHost, deviceToken } from './host';
import { uiText } from '../i18n';
export type WorkspaceApi = <T>(action: string, args?: unknown) => Promise<T>;
declare global {
  interface Window {
    calaSpaces?: WorkspaceApi;
  }
}
export const defaultSpaceIcon = '🏝️';
export type Space = {
  id: string;
  name: string;
  icon?: string;
  inspiration_id: string;
  feishu_account: string;
  feishu_connections?: string[] | null;
  slack_connections?: string[] | null;
};
export const needsConnection = !window.calaSpaces;
export function connectedToCore() {
  return !needsConnection || Boolean(deviceToken());
}
export const workspaceApi: WorkspaceApi = withMesh(window.calaSpaces ?? pairedHost);
if (needsConnection) window.calaSpaces = workspaceApi;

// Keep Core's error detail, but hide IPC and fetch diagnostics from inline alerts.
export function workspaceError(error: unknown) {
  const message = (error instanceof Error ? error.message : String(error)).replace(
    /^Error invoking remote method 'cala:spaces': (?:Error: )?/,
    '',
  );
  return /^(?:TypeError: )?(?:Failed to fetch|fetch failed|Load failed)$/.test(message)
    ? uiText('connectionFailed')
    : message;
}
