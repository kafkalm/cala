import { withMesh } from './mesh';
import { pairedHost } from './host';
import { uiText } from '../i18n';
export type WorkspaceApi = <T>(action: string, args?: unknown) => Promise<T>;
declare global {
  interface Window {
    calaSpaces: WorkspaceApi;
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
export const workspaceApi: WorkspaceApi = withMesh(pairedHost);
window.calaSpaces = workspaceApi;

export function workspaceError(error: unknown) {
  const message = error instanceof Error ? error.message : String(error);
  return /^(?:TypeError: )?(?:Failed to fetch|fetch failed|Load failed)$/.test(message)
    ? uiText('connectionFailed')
    : message;
}
