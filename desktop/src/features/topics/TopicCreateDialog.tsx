import {uiText} from '../../i18n';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {scopedKey} from '../../api/mobileCache';
import {mobileDeviceToken,nativeMobile} from '../../api/mobileHost';
import {newId} from '../../ui/newId';
import {CreationAttachments,TopicAttachment,useCreationAttachments} from './CreationAttachments';
import {Modal} from '../../ui/Modal';
import React,{useEffect,useRef,useState} from 'react';
import {FolderOpen,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {ExecutionOptions,RaceFields,RaceInfo,type RaceSource} from './RaceFields';
import {entriesFor,type RaceEntry,type RaceKind} from './raceDraft';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,type AgentSelection,type WorkspaceApi} from './AgentPicker';
import type {SessionTask} from '../session/transcript';
export type TopicProject={id:string;deviceName?:string;icon?:string|null;name:string;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Commander={agent:string;model?:string}|null;
export type CreatedTopic={race?:string;topic:{id:string;project_id:string;title:string};task:SessionTask};
export function titleFromPrompt(prompt:string){
  return Array.from(prompt.trim().split(/\n|(?<=[.!?。！？])\s+/)[0]).slice(0,64).join('');
}
// Separate clipboard images can share the same browser-provided filename.
function remainingNames(names:string[],matched:{name:string}[]){
  const remaining=[...names];
  for(const file of matched){
    const i=remaining.indexOf(file.name);
    if(i!==-1)remaining.splice(i,1);
  }
  return remaining;
}
export function TopicCreateDialog({appearance,api,projects,initialProject,initialHost='',initialPrompt='',source,paused=false,configure,close,created}:{paused?:boolean;configure?:(host:string,project:string)=>void;source?:RaceSource;appearance:Appearance;api:WorkspaceApi;projects:TopicProject[];initialProject:string;initialHost?:string;initialPrompt?:string;close:()=>void;created:(result:CreatedTopic,hostId:string)=>void}){

  const draftKey=scopedKey('topicDraft.'+(source?.id||initialProject));
  const [hostId,setHostId]=useState(initialHost),[project,setProject]=useState(initialProject),[prompt,updatePrompt]=useState(()=>initialPrompt||(nativeMobile?.scope?localStorage.getItem(draftKey):'')||'');
  function setPrompt(text:string){updatePrompt(text);if(nativeMobile?.scope)localStorage.setItem(draftKey,text)}
  const [agent,setAgent]=useState<AgentSelection>({agent:'codex'}),[commander,setCommander]=useState<Commander>(null);
  const [kind,setKind]=useState<RaceKind>(source?.commander?'worker':source?.orchestrate?'team':'individual');
  const [racing,setRacing]=useState(!!source),[automatic,judge]=useState(false);
  const [individuals,setIndividuals]=useState<RaceEntry[]>(),[teams,setTeams]=useState<RaceEntry[]>();
  const [installed,setInstalled]=useState<string[]>();
  const team=kind==='team',multi=team&&!racing;
  const lead=team?source?.lead??commander:null;
  const draft=team?teams:individuals;
  const entries=draft??entriesFor(agent,lead,installed??[]);
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[commanderLoading,setCommanderLoading]=useState(false);
  const attachments=useCreationAttachments(api,hostId);
  type Uploaded={id:string;name:string};
  const [restored,setRestored]=useState<Uploaded[]>(()=>nativeMobile?.scope?JSON.parse(localStorage.getItem(draftKey+'.uploaded')||'[]'):[]);
  const [missingFiles,setMissingFiles]=useState<string[]>(()=>nativeMobile?.scope
    ? remainingNames(JSON.parse(localStorage.getItem(draftKey+'.files')||'[]'),restored) : []);
  function selectFiles(files:File[],missing=remainingNames(missingFiles,files.filter(file=>!attachments.files.includes(file)))){
    attachments.setFiles(files);setMissingFiles(missing);
    if(nativeMobile?.scope){
      localStorage.setItem(draftKey+'.files',JSON.stringify([...restored.map(f=>f.name),...missing,...files.map(f=>f.name)]));
      localStorage.setItem(draftKey+'.uploaded',JSON.stringify(restored));
    }
  }
  function removeRestored(index:number){
    const next=restored.filter((_,i)=>i!==index);
    setRestored(next);
    if(nativeMobile?.scope){
      localStorage.setItem(draftKey+'.files',JSON.stringify([...next.map(f=>f.name),...missingFiles,...attachments.files.map(f=>f.name)]));
      localStorage.setItem(draftKey+'.uploaded',JSON.stringify(next));
    }
  }
  const submission=useRef<{body:string;key:string}|undefined>(nativeMobile?.scope?JSON.parse(localStorage.getItem(draftKey+'.submission')||'null'):undefined);
  // The board already scopes projects to the active Space and qualifies IDs by host.
  const hosts=new Map<string,string>();
  const available:TopicProject[]=[];
  for(const item of projects){
    const ref=workspaceRef(item.id);
    if(ref.hostId)hosts.set(ref.hostId,item.deviceName||ref.hostId);
    if(ref.hostId===hostId)available.push({...item,id:ref.id});
  }
  const selected=available.find(item=>item.id===project);
  function switchHost(next:string){
    if(next===hostId)return;
    const first=projects.find(item=>workspaceRef(item.id).hostId===next);
    setHostId(next);
    setProject(next===initialHost?initialProject:first?workspaceRef(first.id).id:'');
  }
  useEffect(()=>{
    setError('');setTeams(undefined);setIndividuals(undefined);
    if(!selected)return;
    setAgent(source?.agent??{agent:selected.default_agent||'codex',provider_id:selected.default_provider_id||undefined,model:selected.default_model||undefined});
  },[project,hostId,Boolean(selected)]);
  useEffect(()=>{
    setCommander(null);
    if(!selected||paused||source?.lead){setCommanderLoading(false);return}
    setCommanderLoading(true);
    let current=true;
    api<Commander>('orchestrator',{id:project,hostId})
      .then(data=>{if(current)setCommander(data)})
      .catch(e=>{if(current)setError(String(e))})
      .finally(()=>{if(current)setCommanderLoading(false)});
    return()=>{current=false};
  },[project,hostId,Boolean(selected),paused]);
  useEffect(()=>setInstalled(undefined),[hostId]);
  useEffect(()=>{
    if(!racing||installed)return;
    let current=true;
    api<{agents:{id:string;installed:boolean}[]}>('agentInstallations',{hostId,executablesOnly:true})
      .then(({agents})=>{if(current)setInstalled(agents.filter(a=>a.installed).map(a=>a.id))})
      .catch(()=>{if(current)setInstalled([])});
    return()=>{current=false};
  },[hostId,racing,installed]);
  const preparing=racing&&!draft&&(!installed||(team&&commanderLoading));
  const [uploading,setUploading]=useState(false);
  const blocked=busy||preparing||(multi&&!commander)||!selected||!!missingFiles.length||!prompt.trim();
  async function submit(e:React.FormEvent){e.preventDefault();if(blocked)return;setBusy(true);setError('');
    const text=prompt.trim(),title=titleFromPrompt(text);
    try{setUploading(attachments.files.length>0);const uploaded=[...restored,...await attachments.upload()];
    setUploading(false);if(nativeMobile?.scope)localStorage.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const race={kind,contestants:entries.map(({agent,worker})=>team?{agent,worker}:{agent}),commander:source?.commander,automatic};
    const payload={attachments:uploaded,prompt:text,...(source?{id:source.id}:{project_id:project,title}),...(racing?{race}:{orchestrate:multi,...agent})};const encoded=JSON.stringify({hostId,...payload});if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    if(nativeMobile?.scope)localStorage.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const result=await api<CreatedTopic>(source?'startRace':'startTopic',{...payload,hostId,idempotencyKey:submission.current.key});if(nativeMobile?.scope){localStorage.removeItem(draftKey);localStorage.removeItem(draftKey+'.files');localStorage.removeItem(draftKey+'.uploaded');localStorage.removeItem(draftKey+'.submission')}close();created(result,hostId)}catch(e){setUploading(false);setError(String(e))}finally{setBusy(false)}
  }
  const startLabel=uiText('startRace');
  const commanderName=commander&&`${agentNames[commander.agent]||commander.agent} · ${commander.model||uiText('default')}`;
  if(paused)return null;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={()=>{if(!busy)close()}}>
    <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="topic-create-title">{source?(source.commander?appearance.t('workerRace'):startLabel):uiText('newTopic')}</h1>{source&&<RaceInfo kind={kind}/>}<button type="button" className="sheet-dismiss" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={18}/></button></header>
      <div className="topic-create-fields">{source?<div className="race-source">{source.title}{source.commander&&source.lead&&<span>{appearance.t('commanderRole')} <AgentIcon agent={source.lead.agent} size={16}/>{agentNames[source.lead.agent]}</span>}</div>:<div className="topic-destination">{!mobileDeviceToken()&&<ChoicePicker label={uiText('device')} value={hostId} onChange={switchHost} disabled={busy} items={[{value:'',label:uiText('thisMac'),icon:<Laptop size={19}/>},...Array.from(hosts,([value,label])=>({value,label,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label={uiText('project')} value={project} onChange={setProject} disabled={busy||!available.length} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>}
      <CreationAttachments files={attachments.files} onChange={selectFiles} extraCount={restored.length} disabled={busy} draftFiles={<>
        {restored.map((file,i)=><TopicAttachment key={file.id+':'+i} name={file.name} disabled={busy} onRemove={()=>removeRestored(i)}/>)}
        {missingFiles.map((name,i)=><TopicAttachment key={i} name={name} notice={uiText('selectAgainLabel')} disabled={busy} onRemove={()=>selectFiles(attachments.files,missingFiles.filter((_,n)=>n!==i))}/>)}
      </>}>
        {pasteImages=><textarea required aria-label={uiText('whatWouldYouLikeToDo')} placeholder={uiText('topicPromptPlaceholder')} value={prompt} onPaste={pasteImages} onChange={e=>setPrompt(e.target.value)} className="topic-intent" disabled={busy}/>}
      </CreationAttachments>
      <div className="topic-execution">
        <ExecutionOptions {...{kind,racing,busy}} existing={!!source} change={(next,enabled)=>{
          setKind(next);setRacing(enabled);setError('');
        }}/>
        {preparing?<div className="race-loading" role="status"><LoaderCircle className="spin" size={16}/>{uiText('loading')}</div>:
          racing?<RaceFields {...{kind,entries,busy,api,hostId,automatic,judge}} update={team?setTeams:setIndividuals}/>:
          <div className={multi?'race-entry is-team':'solo-agent'}>
            {multi&&<div className="project-commander">
              <span>{appearance.t('commanderRole')}</span>
              {commanderLoading?<LoaderCircle aria-label={uiText('loading')} className="spin" size={16}/>:
                commander?<span className="topic-commander"><AgentIcon agent={commander.agent}/><span>{commanderName}</span></span>:
                <button type="button" disabled={busy} onClick={()=>configure?.(hostId,project)}>{appearance.t('commanderMissing')}</button>}
            </div>}
            <AgentPicker label={multi?appearance.t('workerRole'):uiText('agentLabel')} value={agent} onChange={setAgent} api={api} hostId={hostId} disabled={busy}/>
          </div>}
      </div>{error&&<p className="topic-create-error" role="alert">{error}</p>}
      </div><footer><button className="settings-primary" onPointerDown={event=>{
        // Keep the keyboard and submit button in place until the tap activates it.
        if(event.pointerType==='touch'&&document.activeElement?.matches('textarea'))event.preventDefault()
      }} disabled={blocked} type="submit">{busy&&<LoaderCircle size={15} className="spin"/>}{busy?(uploading?uiText('uploading'):racing?uiText('startingRace'):uiText('creating')):racing?startLabel:uiText('create')}</button></footer>
    </form>
  </Modal>;
}
