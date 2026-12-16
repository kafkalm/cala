import {uiText} from '../i18n';
import {workspaceApi} from './workspace';
export type SetupStatus={complete:boolean;platform:string;local:boolean;driver:boolean;systemActions?:boolean};
export type PermissionStatus={
 microphone:'not-determined'|'granted'|'denied'|'restricted'|'unknown';
 driver?:{accessibility?:boolean;screen?:boolean;captureFailed?:boolean};
};
export type DriverStatus={installed:boolean;current?:string;target:string;available?:boolean};
declare global {interface Window {calaSetup?:{
 (action:'permission-status'):Promise<PermissionStatus|undefined>;
 (action:'microphone-status'):Promise<PermissionStatus['microphone']|undefined>;
 (action:'driver-status'):Promise<DriverStatus|undefined>;
 (action:string):Promise<SetupStatus|void>;
};}}
export async function setupStatus():Promise<SetupStatus>{
 if(window.calaSetup){const status=await window.calaSetup('status');if(status)return {...status,systemActions:true};}
 const git=await workspaceApi<{platform:string}>('gitStatus');
 return {complete:localStorage.getItem('cala.setup.complete')==='1',platform:git.platform,local:false,driver:false,systemActions:false};
}
export async function setupAction(action:string){
 if(window.calaSetup)return window.calaSetup(action);
 if(action==='complete'){localStorage.setItem('cala.setup.complete','1');return;}
 throw Error(uiText('systemActionUnavailable'));
}
