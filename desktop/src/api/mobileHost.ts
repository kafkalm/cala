import {newId} from '../ui/newId';
import type {WorkspaceApi} from '../features/topics/AgentPicker';

type NativeReply={scope?:string;status:number;mime:string;data:string};
type NativeMobile={paired:boolean;scope:string;call:(body:Record<string,unknown>)=>Promise<NativeReply>};
export const nativeMobile=(window as Window & {calaMobile?:NativeMobile}).calaMobile;
export const mobileHostPage=Boolean(nativeMobile)||location.pathname==='/mobile';
const tokenKey='cala.mobile.deviceToken';
export const mobileDeviceToken=()=>nativeMobile?(nativeMobile.paired?'native':null):sessionStorage.getItem(tokenKey);
const browserScopeKey='cala.mobile.browserScope';
export function mobileStorageScope(){
  if(nativeMobile)return nativeMobile.scope;
  if(!mobileHostPage||!mobileDeviceToken())return '';
  const existing=sessionStorage.getItem(browserScopeKey);
  if(existing)return existing;
  const scope='browser.'+newId();
  sessionStorage.setItem(browserScopeKey,scope);
  return scope;
}
const segment=encodeURIComponent;
type Args=Record<string,any>;
type Route=[path:string, method?:string, body?:unknown];
const taskPath=(id:string)=>'/v1/tasks/'+segment(id);
const topicPath=(id:string)=>'/v1/topics/'+segment(id);
const projectPath=(id:string)=>'/v1/projects/'+segment(id);
const routes:Record<string,(args:Args)=>Route>={
  topicSources:({id,executor,offset=0,target})=>['/v1/workspace/topics/'+segment(id)+'/sources?'+new URLSearchParams({offset:String(offset),...(executor?{host_id:executor}:{}),...(target?{target}:{})})],
  addTopicSource:({id,...body})=>['/v1/topics/'+segment(id)+'/sources','POST',body],
  removeTopicSource:({id,source})=>['/v1/topics/'+segment(id)+'/sources/'+segment(source),'DELETE'],
  workspaceCatalog:()=>['/v1/workspace/connections'],
  workspaceMonitor:({space,from_ms,to_ms,project_id,executor})=>['/v1/workspace/spaces/'+segment(space)+'/monitor?'+new URLSearchParams({from_ms:String(from_ms),to_ms:String(to_ms),...(project_id?{project_id}:{}),...(executor?{host_id:executor}:{})})],
  tokenActivity:({space,boundaries_ms,project_id,executor,group_by='none'})=>['/v1/workspace/spaces/'+segment(space)+'/token-activity?'+new URLSearchParams({boundaries_ms:boundaries_ms.join(','),group_by,...(project_id?{project_id}:{}),...(executor?{host_id:executor}:{})})],
  gitStatus:()=>['/v1/git'],
  spaces:()=>['/v1/spaces'],
  snapshot:({id})=>['/v1/workspace/spaces/'+segment(id)+'/snapshot'],
  agents:()=>['/v1/agents'],
  providers:({agent})=>['/v1/providers'+(agent?'?agent='+segment(agent):'')],
  models:({agent,provider_id})=>['/v1/agents/'+segment(agent)+'/models'+(provider_id?'?provider_id='+segment(provider_id):'')],
  orchestrator:({id})=>[projectPath(id)+'/orchestrator'],
  orchestrations:({topic})=>['/v1/orchestrations?topic_id='+segment(topic)],
  startTopic:body=>['/v1/topics/start','POST',body],
  renameTopic:({id,...body})=>[topicPath(id),'PATCH',body],
  archiveTopic:({id,archived})=>[topicPath(id)+'/archive',archived?'POST':'DELETE'],
  runTopic:({id})=>[topicPath(id)+'/run','POST',{}],
  task:body=>['/v1/tasks','POST',body],
  getTask:({id})=>[taskPath(id)],
  events:({after=0,task_id,before,tail})=>['/v1/events?'+new URLSearchParams({after:String(after),...(task_id?{task_id}:{}),...(before?{before:String(before)}:{}),...(tail?{tail:'true'}:{})})],
  sessionConfig:({id})=>[taskPath(id)+'/session/config'],
  updateSessionConfig:({id,...body})=>[taskPath(id)+'/session/config','PUT',body],
  setTaskAccount:({id,...body})=>[taskPath(id)+'/account','POST',body],
  compactStatus:({id})=>[taskPath(id)+'/session/compact'],
  compactSession:({id})=>[taskPath(id)+'/session/compact','POST'],
  requests:({id})=>[taskPath(id)+'/requests'],
  respond:({id,request,response})=>[taskPath(id)+'/requests/'+segment(request)+'/respond','POST',{response}],
  sessionFile:({id,path})=>[taskPath(id)+'/file?path='+segment(path)],
  uploadAttachment:body=>['/v1/attachments','POST',body],
  reply:({id,...body})=>[taskPath(id)+'/reply','POST',body],
  steer:({id,...body})=>[taskPath(id)+'/steer','POST',body],
  stop:({id})=>[taskPath(id)+'/interrupt','POST',{}],
  resume:({id})=>[taskPath(id)+'/resume','POST',{}],
  run:({id})=>[taskPath(id)+'/run','POST',{}],
};

async function request(path:string,method='GET',body?:unknown,key?:string){
  const scope=mobileStorageScope();
  const token=path==='/v1/pairing/claim'?null:mobileDeviceToken();
  const response=nativeMobile?await nativeMobile.call({op:'request',path,method,body,key}).then(reply=>new Response(
    reply.status===204?null:Uint8Array.from(atob(reply.data),c=>c.charCodeAt(0)),{status:reply.status,headers:{'Content-Type':reply.mime}}
  )):await fetch(path,{
    method,redirect:'error',cache:'no-store',signal:AbortSignal.timeout(15000),
    headers:{...(token?{Authorization:'Bearer '+token}:{}),...(key?{'Idempotency-Key':key}:{}),...(body===undefined?{}:{'Content-Type':'application/json'})},
    body:body===undefined?undefined:JSON.stringify(body),
  });
  if(nativeMobile && scope!==nativeMobile.scope)throw Error('配对已更换');
  if(response.ok)return response;
  const error=await response.json().catch(()=>null);
  if(response.status===401&&token&&mobileDeviceToken()===token){
    if(nativeMobile){
      nativeMobile.paired=false;nativeMobile.scope='';
      if(scope)indexedDB.deleteDatabase('cala.mobile.'+scope);
    }
    if(scope)for(const key of Object.keys(localStorage))if(key.startsWith('cala.mobile.'+scope+'.'))localStorage.removeItem(key);
    sessionStorage.removeItem(browserScopeKey);
    sessionStorage.removeItem(tokenKey);
    window.dispatchEvent(new Event('cala:mobile-unpaired'));
  }
  throw Error('HTTP '+response.status+(error?.error?' · '+error.error:''));
}

export async function pairMobile(code:string,deviceName:string){
  if(nativeMobile){const result=await nativeMobile.call({op:'pair',invitation:code,deviceName:'Cala iPhone'});nativeMobile.scope=result.scope||'';nativeMobile.paired=true;return;}
  const response=await request('/v1/pairing/claim','POST',{code,device_name:deviceName});
  const {token,device_id}=await response.json();
  sessionStorage.setItem(browserScopeKey,'browser.'+(device_id||newId()));
  sessionStorage.setItem(tokenKey,token);
}

export const mobileHost:WorkspaceApi=async <T>(op:string,args?:unknown)=>{
  // A paired browser is scoped to its executor. Peer management uses Host credentials.
  if(op==='peers')return {peers:[]} as T;
  const {hostId='',idempotencyKey,...body}=(args??{}) as Args;
  if(hostId||!Object.hasOwn(routes,op))throw Error('This operation is available on Cala desktop.');
  const [path,method,payload]=routes[op](body);
  const response=await request(path,method,payload,idempotencyKey);
  if(op==='sessionFile'){
    const mime=response.headers.get('content-type')||'text/plain';
    if(mime.startsWith('image/')||mime.split(';')[0]==='application/pdf'){
      const blob=await response.blob();
      const src=await new Promise<string>((resolve,reject)=>{
        const reader=new FileReader();
        reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(reader.error);reader.readAsDataURL(blob);
      });
      return {mime,src} as T;
    }
    return {mime,text:await response.text()} as T;
  }
  return response.json();
};
