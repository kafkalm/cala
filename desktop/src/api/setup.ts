import {workspaceApi} from './workspace';
export type SetupStatus={complete:boolean;platform:string;local:boolean;driver:boolean;systemActions?:boolean};
export type DriverStatus={installed:boolean;current?:string;target:string;available?:boolean};
declare global {interface Window {calaSetup?:{
 (action:'driver-status'):Promise<DriverStatus|undefined>;
 (action:string):Promise<SetupStatus|void>;
};CalaSetupImage:string}}
export async function setupStatus():Promise<SetupStatus>{
 if(window.calaSetup){const status=await window.calaSetup('status');if(status)return {...status,systemActions:true};}
 const git=await workspaceApi<{platform:string}>('gitStatus');
 return {complete:localStorage.getItem('cala.setup.complete')==='1',platform:git.platform,local:false,driver:false,systemActions:false};
}
export async function setupAction(action:string){
 if(window.calaSetup)return window.calaSetup(action);
 if(action==='complete'){localStorage.setItem('cala.setup.complete','1');return;}
 throw Error(document.documentElement.lang==='zh-CN'?'当前设备不支持此系统操作。':'This system action is unavailable on this device.');
}
