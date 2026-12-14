import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {scopedKey} from '../../api/mobileCache';
import {mobileDeviceToken,nativeMobile} from '../../api/mobileHost';
import {newId} from '../../ui/newId';
import {CreationAttachments} from './CreationAttachments';
import {needsFile,uploadAttachments,type DraftAttachment} from '../../api/attachments';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {FolderOpen,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {ExecutionOptions,RaceFields,RaceInfo,type RaceSource} from './RaceFields';
import {entriesFor,type RaceEntry,type RaceKind} from './raceDraft';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,useAgentAccess,type AgentSelection,type WorkspaceApi} from './AgentPicker';
import type {SessionTask} from '../session/transcript';
export type TopicProject={id:string;deviceName?:string;icon?:string|null;name:string;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Commander={agent:string;model?:string}|null;
export type CreatedTopic={race?:string;topic:{id:string;project_id:string;title:string};task:SessionTask};
export function titleFromPrompt(prompt:string){
  return Array.from(prompt.trim().split(/\n|(?<=[.!?。！？])\s+/)[0]).slice(0,64).join('');
}
function restoreFiles(key:string):DraftAttachment[]{
  if(!nativeMobile?.scope)return [];
  const uploaded:DraftAttachment[]=JSON.parse(localStorage.getItem(key+'.uploaded')||'[]');
  const names:string[]=JSON.parse(localStorage.getItem(key+'.files')||'[]');
  // Existing drafts store receipts first and repeat their names in the file list.
  for(const file of uploaded){
    const i=names.indexOf(file.name);
    if(i!==-1)names.splice(i,1);
  }
  return [...uploaded,...names.map(name=>({name}))];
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
  const options=useAgentAccess(api,hostId);
  const [files,setFiles]=useState(()=>restoreFiles(draftKey));
  function selectFiles(next:DraftAttachment[]){
    setError('');
    setFiles(next);
    if(nativeMobile?.scope){
      localStorage.setItem(draftKey+'.files',JSON.stringify(next.map(f=>f.name)));
      localStorage.setItem(draftKey+'.uploaded',JSON.stringify(next.filter(f=>f.id)));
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
      .catch(e=>{if(current)setError(workspaceError(e))})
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
  const fields=useRef<HTMLDivElement>(null),previousHeight=useRef(0),resize=useRef<Animation>(null);
  useLayoutEffect(()=>{
    const panel=fields.current;
    if(!panel||!previousHeight.current)return;
    // Reverse from the visible height, even if the roster arrived during the slide.
    const from=resize.current?.playState==='running'?panel.offsetHeight:previousHeight.current;
    resize.current?.cancel();
    const to=panel.offsetHeight;
    previousHeight.current=preparing?to:0;
    if(from===to||matchMedia('(prefers-reduced-motion:reduce)').matches)return;
    resize.current=panel.animate([{height:from+'px'},{height:to+'px'}],{
      duration:280,easing:'cubic-bezier(.22,1,.36,1)'
    });
  },[kind,racing,preparing]);
  const [uploading,setUploading]=useState(false);
  const blocked=busy||preparing||(multi&&!commander)||!selected||files.some(needsFile)||!prompt.trim();
  async function submit(e:React.FormEvent){e.preventDefault();if(blocked)return;setBusy(true);setError('');
    const text=prompt.trim(),title=titleFromPrompt(text);
    try{setUploading(files.some(item=>item.file));const uploaded=await uploadAttachments(api,hostId,files);
    setUploading(false);if(nativeMobile?.scope)localStorage.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const race={kind,contestants:entries.map(({agent,worker})=>team?{agent,worker}:{agent}),commander:source?.commander,automatic};
    const payload={attachments:uploaded,prompt:text,...(source?{id:source.id}:{project_id:project,title}),...(racing?{race}:{orchestrate:multi,...agent})};const encoded=JSON.stringify({hostId,...payload});if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    if(nativeMobile?.scope)localStorage.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const result=await api<CreatedTopic>(source?'startRace':'startTopic',{...payload,hostId,idempotencyKey:submission.current.key});if(nativeMobile?.scope){localStorage.removeItem(draftKey);localStorage.removeItem(draftKey+'.files');localStorage.removeItem(draftKey+'.uploaded');localStorage.removeItem(draftKey+'.submission')}close();created(result,hostId)}catch(e){setUploading(false);setError(workspaceError(e))}finally{setBusy(false)}
  }
  const startLabel=uiText('startRace');
  const commanderName=commander&&`${agentNames[commander.agent]||commander.agent} · ${commander.model||uiText('default')}`;
  if(paused)return null;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={()=>{if(!busy)close()}}>
    <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="topic-create-title">{source?(source.commander?appearance.t('workerRace'):startLabel):uiText('newTopic')}</h1>{source&&<RaceInfo kind={kind}/>}<button type="button" className="sheet-dismiss" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={18}/></button></header>
      <div className="topic-create-fields" ref={fields}>{source?<div className="race-source">{source.title}{source.commander&&source.lead&&<span>{appearance.t('commanderRole')} <AgentIcon agent={source.lead.agent} size={16}/>{agentNames[source.lead.agent]}</span>}</div>:<div className="topic-destination">{!mobileDeviceToken()&&<ChoicePicker label={uiText('device')} value={hostId} onChange={switchHost} disabled={busy} items={[{value:'',label:uiText('thisMac'),icon:<Laptop size={19}/>},...Array.from(hosts,([value,label])=>({value,label,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label={uiText('project')} value={project} onChange={setProject} disabled={busy||!available.length} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>}
      <CreationAttachments files={files} onChange={selectFiles} onError={setError} disabled={busy}>
        {pasteImages=><textarea required aria-label={uiText('whatWouldYouLikeToDo')} placeholder={uiText('topicPromptPlaceholder')} value={prompt} onPaste={pasteImages} onChange={e=>setPrompt(e.target.value)} className="topic-intent" disabled={busy}/>}
      </CreationAttachments>
      <div className="topic-execution">
        <ExecutionOptions {...{kind,racing,busy}} existing={!!source} change={(next,enabled)=>{
          if(kind!==next||racing!==enabled)previousHeight.current=fields.current!.offsetHeight;
          setKind(next);setRacing(enabled);setError('');
        }}/>
        {preparing?<div className="race-loading" role="status"><LoaderCircle className="spin" size={16}/>{uiText('loading')}</div>:
          racing?<RaceFields {...{kind,entries,busy,api,hostId,automatic,judge,options}} update={team?setTeams:setIndividuals}/>:
          <div className={multi?'race-entry is-team':'solo-agent'}>
            {multi&&<div className="project-commander">
              <span>{appearance.t('commanderRole')}</span>
              {commanderLoading?<LoaderCircle aria-label={uiText('loading')} className="spin" size={16}/>:
                commander?<span className="topic-commander"><AgentIcon agent={commander.agent}/><span>{commanderName}</span></span>:
                <button type="button" disabled={busy} onClick={()=>configure?.(hostId,project)}>{appearance.t('commanderMissing')}</button>}
            </div>}
            <AgentPicker options={options} label={multi?appearance.t('workerRole'):uiText('agentLabel')} value={agent} onChange={setAgent} api={api} hostId={hostId} disabled={busy}/>
          </div>}
      </div>
      </div>
      <footer>
        {error&&<p role="alert">{error}</p>}
        <SubmitButton disabled={blocked} busy={busy} uploading={uploading}
          progress={racing?uiText('startingRace'):uiText('creating')}>
          {racing?startLabel:uiText('create')}
        </SubmitButton>
      </footer>
    </form>
  </Modal>;
}
