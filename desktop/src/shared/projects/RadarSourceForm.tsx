import type {Account} from '../../api/accounts';
import {radarConnections} from './radarData';
import {accountChoice} from '../settings/ConnectionIcon';
import type {Space,WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import {Button} from '@base-ui/react/button';
import {ToggleGroup} from '@base-ui/react/toggle-group';
import {Toggle} from '@base-ui/react/toggle';
import {ExternalLink,LoaderCircle,Mail,RefreshCw} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';

export function RadarSourceForm({api,hostId,project,kind,saved,space,projectAccount,onBusy}:{api:WorkspaceApi;hostId:string;project:string;kind:string;saved:()=>void;space:Space;projectAccount?:string;onBusy:(value:boolean)=>void}){

 const [target,setTarget]=useState(''),[account,setAccount]=useState(''),[accounts,setAccounts]=useState<string[]>([]),[folders,setFolders]=useState<{value:string;label:string}[]>([]),[address,setAddress]=useState(''),[password,setPassword]=useState(''),[discovery,setDiscovery]=useState<{host?:string;port?:number;supported?:boolean;auth?:string}>(),[hostname,setHostname]=useState(''),[port,setPort]=useState(993),[busy,setBusy]=useState(false),[loadingAccounts,setLoadingAccounts]=useState(false),[loadingFolders,setLoadingFolders]=useState(false),[error,setError]=useState(''),[readError,setReadError]=useState(''),[operation,setOperation]=useState<'connect'|'save'>('connect'),[saveFailed,setSaveFailed]=useState(false),[sample,setSample]=useState<string|null|undefined>(),[revision,setRevision]=useState(0),[connecting,setConnecting]=useState(false),[group,setGroup]=useState('project');
 const gmail=kind==='gmail'||kind==='x-mail',mail=gmail||kind==='email';
 const [feishuAccounts,setFeishuAccounts]=useState<Account[]>();
 const {choices,connection,hasProjectGroup}=radarConnections(feishuAccounts,space,account,projectAccount);
 const useProjectGroup=kind==='feishu'&&hasProjectGroup&&group==='project';
 const missingConnection=kind==='feishu'&&!connection;
 const sourceAccount=kind==='feishu'?(useProjectGroup?undefined:connection?.id):account;
 const ref=useRef(api);ref.current=api;
 useEffect(()=>{if(kind!=='feishu')return;let active=true;void ref.current<{feishu:Account[]}>('connectionCatalog',{hostId}).then(({feishu})=>{if(active)setFeishuAccounts(feishu)}).catch(e=>{if(active)setReadError(String(e))});return()=>{active=false}},[kind,hostId,revision]);
 useEffect(()=>{if(!mail)return;let active=true;setLoadingAccounts(true);void ref.current<{accounts:string[]}>(gmail?'gmailAccounts':'emailAccounts',{hostId}).then(r=>{if(active){setAccounts(r.accounts);setAccount(a=>a||r.accounts[0]||'');if(!r.accounts.length)setConnecting(true)}}).catch(e=>{if(active)setReadError(String(e))}).finally(()=>{if(active)setLoadingAccounts(false)});return()=>{active=false}},[kind,hostId,revision]);
 useEffect(()=>{if(!mail)return;setFolders([]);setTarget('');setSample(undefined);if(!account){setLoadingFolders(false);return}let active=true;setLoadingFolders(true);void ref.current<any>(kind==='x-mail'?'gmailPreview':gmail?'gmailLabels':'emailFolders',{hostId,address:account}).then(r=>{if(!active)return;if(kind==='x-mail'){setSample(r.sample_url);setTarget('@x-notifications')}else{const items=gmail?r.labels.map((v:{id:string;name:string})=>({value:v.id,label:v.name})):r.folders.map((v:string)=>({value:v,label:v}));setFolders(items);setTarget(old=>items.some((i:{value:string})=>i.value===old)?old:items[0]?.value||'')}}).catch(e=>{if(active)setReadError(String(e))}).finally(()=>{if(active)setLoadingFolders(false)});return()=>{active=false}},[account,kind,hostId,revision]);
 async function perform(fn:()=>Promise<void>,action:'connect'|'save'='connect'){
  setOperation(action);setBusy(true);onBusy(true);setSaveFailed(false);setError('');
  try{await fn()}catch(e){setError(String(e));setSaveFailed(action==='save')}finally{setBusy(false);onBusy(false)}
 }
 async function submit(e:React.FormEvent){e.preventDefault();if(missingConnection)return;if(mail&&(!account||!target)){setError(uiText('chooseAnAccountAndADestination'));return}await perform(async()=>{await api('radarSource',{hostId,project,kind:kind==='x-mail'?'gmail':kind,...(useProjectGroup?{}:target?{target:target.trim()}:{}),...(sourceAccount?{account:sourceAccount}:{})});saved()},'save')}
 const loading=loadingAccounts||loadingFolders,saving=busy&&operation==='save';
 return <form className="settings-form radar-source-form" aria-label={uiText('addRadarSource')} onSubmit={submit}>
 {mail?<>
  {accounts.length>0&&!connecting&&<ChoicePicker label={uiText('account')} value={account} onChange={setAccount} items={accounts.map(a=>({value:a,label:a}))} action={{label:uiText('connectAccount'),onClick:()=>setConnecting(true)}}/>}
  {loading&&<span className="radar-source-loading" role="status"><LoaderCircle size={16} className="spin"/>{uiText('loading')}</span>}
  {connecting&&(gmail?<div className="radar-mail-connect"><Mail size={28}/><p>{uiText('googleMailboxAccess')}</p><Button type="button" className="settings-button" disabled={busy} onClick={()=>void perform(async()=>{const result=await api<{address?:string}>('connectGmail',{hostId});if(result.address)setAccount(result.address);setConnecting(false);setRevision(n=>n+1)})}>{busy?<><LoaderCircle size={16} className="spin"/>{uiText('waitingForGoogle')}</>:<>{uiText('connectGoogleAccount')}<ExternalLink size={15}/></>}</Button></div>:<div className="radar-mail-connect-fields">
   <label className="settings-field">{uiText('email')}<input type="email" name="email" autoComplete="email" value={address} onChange={e=>{setAddress(e.target.value);setDiscovery(undefined)}}/></label>
   {!discovery?<Button type="button" className="settings-button" disabled={busy||!address.trim()} onClick={()=>void perform(async()=>{const d=await api<{host?:string;port?:number;supported?:boolean;auth?:string}>('emailDiscover',{hostId,address});setDiscovery(d);setHostname(d.host||'');setPort(d.port||993)})}>{uiText('continue')}</Button>:discovery.supported===false?<p role="status">{uiText('oauthRequired')}</p>:<>
   <label className="settings-field">{uiText('appPassword')}<input type="password" name="password" autoComplete="current-password" value={password} onChange={e=>setPassword(e.target.value)}/></label>
   {!discovery.host&&<div className="radar-imap-server"><label className="settings-field">{uiText('iMAPHost')}<input name="host" value={hostname} onChange={e=>setHostname(e.target.value)} autoCapitalize="none" spellCheck={false}/></label><label className="settings-field">{uiText('port')}<input name="port" type="number" min={1} max={65535} value={port} onChange={e=>setPort(Number(e.target.value))}/></label></div>}
   <Button type="button" className="settings-button" disabled={busy||!password||!hostname} onClick={()=>void perform(async()=>{await api('emailConnect',{hostId,address,password,host:hostname,port});setPassword('');setAccount(address);setConnecting(false);setRevision(n=>n+1)})}>{uiText('connect')}</Button></>}
  </div>)}
  {connecting&&accounts.length>0&&<Button type="button" className="radar-text-button" disabled={busy} onClick={()=>setConnecting(false)}>{uiText('useConnectedAccount')}</Button>}
  {!connecting&&account&&(kind==='x-mail'?<div className="radar-x-setup"><a href="https://x.com/settings/email_notifications" target="_blank" rel="noreferrer">{uiText('xEmailNotifications')}<ExternalLink size={15}/></a><label><input type="checkbox" name="notifications" required/>{uiText('xMailboxNotifications')}</label>{sample!==undefined&&(sample?<a className="radar-sample-link" href={sample} target="_blank" rel="noreferrer">{uiText('viewOriginalSample')}<ExternalLink size={15}/></a>:<span role="status">{uiText('waitingForTheFirstNotification')}</span>)}</div>:folders.length>0&&<ChoicePicker label={gmail?uiText('label'):uiText('folder')} value={target} onChange={setTarget} items={folders}/>)}
 </>:kind==='feishu'?<>
  {!connection?!readError&&<span className="radar-source-loading" role="status">{uiText(feishuAccounts?'noConnectionEnabledInThisSpace':'loading')}</span>:<>
  <ToggleGroup className="radar-group-choice" value={[useProjectGroup?'project':'other']} onValueChange={values=>{if(values.length)setGroup(values[0] as string)}} aria-label={uiText('group')}><Toggle value="project" disabled={!hasProjectGroup}>{uiText('projectGroup')}</Toggle><Toggle value="other">{uiText('otherGroup')}</Toggle></ToggleGroup>
  {!useProjectGroup&&<>
   <ChoicePicker label={uiText('connection')} value={connection.id} onChange={setAccount} items={choices.map(accountChoice)} disabled={choices.length===1}/>
   <label className="settings-field">{uiText('chatID')}<input name="target" value={target} required placeholder="oc_…" onChange={e=>setTarget(e.target.value)} autoCapitalize="none" spellCheck={false}/></label></>}
  </>}
 </>:<label className="settings-field">{kind==='github'?uiText('repository'):kind==='reddit'?uiText('subredditLabel'):kind==='x'?uiText('searchExpression'):uiText('sourceName')}<div className="radar-target-input">{kind==='reddit'&&<span>r/</span>}<input name="target" value={target} required onChange={e=>setTarget(e.target.value)} placeholder={kind==='github'?'owner/repository':kind==='reddit'?'your_community':kind==='x'?'"Cala" -is:retweet':uiText('productFeedback')} autoCapitalize="none" spellCheck={false}/></div></label>}
 {error&&<div className="radar-error" role="alert">{error}</div>}
 {readError&&<div className="radar-error" role="alert">{readError}{!busy&&<Button type="button" className="radar-text-button" onClick={()=>{setReadError('');setRevision(n=>n+1)}}><RefreshCw size={14}/>{uiText('retry')}</Button>}</div>}
 <footer className="radar-source-form-footer"><Button type="submit" className="settings-button settings-primary" disabled={busy||loading||missingConnection||(mail&&(connecting||!target))}>{saving&&<LoaderCircle size={15} className="spin"/>}{saving?uiText('adding'):saveFailed?uiText('retryAddingSource'):uiText('addSource')}</Button></footer>
 </form>;
}
