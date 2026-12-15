import {invalidatePicker} from './pickerCache';
import {mobileHost} from './mobileHost';
import {uiText} from '../i18n';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
export const defaultSpaceIcon='🏝️';
export type Space={
  id:string;name:string;icon?:string;inspiration_id:string;feishu_account:string;
  feishu_connections?:string[]|null;slack_connections?:string[]|null;
};
export const workspaceApi:WorkspaceApi=async <T>(action:string,args?:unknown)=>{
  const result=await (window.calaSpaces??mobileHost)<T>(action,args);
  invalidatePicker(action);
  return result;
};

// Keep Core's error detail, but hide IPC and fetch diagnostics from inline alerts.
export function workspaceError(error:unknown){
  const message=(error instanceof Error?error.message:String(error))
    .replace(/^Error invoking remote method 'cala:spaces': (?:Error: )?/,'');
  return /^(?:TypeError: )?(?:Failed to fetch|fetch failed|Load failed)$/.test(message)
    ?uiText('connectionFailed'):message;
}
