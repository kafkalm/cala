import {chord,mac,primary} from '../shortcuts';
import {titleFromPrompt} from './topicTitle';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {readCommander,type Commander} from '../../api/projectExecution';
import {workspaceError} from '../../api/workspace';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {scopedKey,offlineDrafts} from '../../api/offline';
import {meshTarget,entryName} from '../../api/mesh';
import {canManageDevices} from '../../api/host';
import {newId} from '../../ui/newId';
import {ComposerInput} from '../session/ComposerInput';
import {CreationAttachments} from './CreationAttachments';
import {needsFile,uploadAttachments,type DraftAttachment} from '../../api/attachments';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import React,{useEffect,useLayoutEffect,useRef,useState} from 'react';
import {ChevronRight,Command,CornerDownLeft,FolderOpen,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {ExecutionOptions,RaceFields,RaceInfo,raceLabel,type RaceSource} from './RaceFields';
import {entriesFor,type RaceEntry,type RaceKind} from './raceDraft';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,permissionLabel,useAgentAccess,type AgentSelection} from './AgentPicker';
import type {SessionTask} from '../session/transcript';
export type TopicProject={card_extensions?:string[];card_extension_zones?:import('./cardExtensionModel').ZoneMap;id:string;deviceName?:string;icon?:string|null;name:string;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
export type CreatedTopic={race?:string;topic:{id:string;project_id:string;title:string};task:SessionTask};
const createShortcut=primary+'+Enter';
function restoreFiles(key:string):DraftAttachment[]{
  const uploaded:DraftAttachment[]=JSON.parse(offlineDrafts()?.getItem(key+'.uploaded')||'[]');
  const names:string[]=JSON.parse(offlineDrafts()?.getItem(key+'.files')||'[]');
  // Existing drafts store receipts first and repeat their names in the file list.
  for(const file of uploaded){
    const i=names.indexOf(file.name);
    if(i!==-1)names.splice(i,1);
  }
  return [...uploaded,...names.map(name=>({name}))];
}
export function TopicCreateDialog({foldExecution,multiline,appearance,api,projects,initialProject,initialHost='',initialPrompt='',source,destination,paused=false,configure,close,created}:{foldExecution?:boolean;multiline?:boolean;paused?:boolean;configure?:(host:string,project:string)=>void;source?:RaceSource;destination?:{id:string;title:string;start:(task:SessionTask)=>void};appearance:Appearance;api:WorkspaceApi;projects:TopicProject[];initialProject:string;initialHost?:string;initialPrompt?:string;close:()=>void;created:(result:CreatedTopic,hostId:string)=>void}){

  const draftKey=scopedKey(destination?'sessionDraft.'+initialHost+'.'+destination.id:'topicDraft.'+initialHost+'.'+(source?.id||initialProject));
  const [hostId,setHostId]=useState(initialHost),[project,setProject]=useState(initialProject);
  const [text,updatePrompt]=useState(()=>
    initialPrompt||offlineDrafts()?.getItem(draftKey)||(source?.promptTask?undefined:'')
  );
  const prompt=text??'',restoring=text===undefined;
  function setPrompt(value:string){
    updatePrompt(value);
    offlineDrafts()?.setItem(draftKey,value);
  }
  const [agent,setAgent]=useState<AgentSelection>({agent:'codex'}),[commander,setCommander]=useState<Commander|null>();
  const [kind,setKind]=useState<RaceKind>(source?.commander?'worker':source?.orchestrate?'team':'individual');
  const [racing,setRacing]=useState(!!source),[automatic,judge]=useState(false);
  const [individuals,setIndividuals]=useState<RaceEntry[]>(),[teams,setTeams]=useState<RaceEntry[]>();
  const options=useAgentAccess(api,hostId);
  const installed=options.installed.ids;
  const team=kind==='team',multi=team&&!racing;
  const lead=source?.lead??(commander&&{agent:commander.agent,model:commander.model??undefined});
  const draft=team?teams:individuals;
  const entries=draft??entriesFor(agent,team?lead??null:null,installed??[]);
  const [busy,setBusy]=useState(false),[error,setError]=useState('');
  useEffect(()=>{
    if(!restoring||!source?.promptTask)return;
    let current=true;
    // A slow read must never replace edits, even if the user cleared the input.
    api<SessionTask>('getTask',{id:source.promptTask,hostId:initialHost})
      .then(task=>{if(current)updatePrompt(typed=>typed??task.prompt??'')})
      .catch(e=>{
        if(!current)return;
        setError(workspaceError(e));
        updatePrompt(typed=>typed??'');
      });
    return()=>{current=false};
  },[api,source?.promptTask,initialHost,restoring]);
  const [files,setFiles]=useState(()=>restoreFiles(draftKey));
  function selectFiles(next:DraftAttachment[]){
    setError('');
    setFiles(next);
    offlineDrafts()?.setItem(draftKey+'.files',JSON.stringify(next.map(f=>f.name)));
    offlineDrafts()?.setItem(draftKey+'.uploaded',JSON.stringify(next.filter(f=>f.id)));
  }
  const submission=useRef<{body:string;key:string}|undefined>(JSON.parse(offlineDrafts()?.getItem(draftKey+'.submission')||'null'));
  // The board already scopes projects to the active Space and qualifies IDs by host.
  const hosts=new Map<string,string>();
  const available:TopicProject[]=[];
  for(const item of projects){
    const ref=workspaceRef(item.id);
    if(ref.hostId&&(canManageDevices()||meshTarget(ref.hostId)))hosts.set(ref.hostId,item.deviceName||ref.hostId);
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
  useLayoutEffect(()=>{
    setCommander(undefined);setCommanderMode(undefined);
    if(!selected||paused||source?.lead)return;
    let current=true;
    readCommander(api,hostId,project)
      .then(data=>{if(current)setCommander(data)})
      .catch(e=>{if(current){setCommander(null);setError(workspaceError(e))}});
    return()=>{current=false};
  },[api,project,hostId,Boolean(selected),paused,source?.lead]);
  const [commanderMode,setCommanderMode]=useState<string>();
  const access=options.agents?.find(a=>a.id===commander?.agent);
  const commanderLoading=!!selected&&!source?.lead&&commander===undefined;
  const preparing=restoring||racing&&!draft&&((!installed&&!options.installed.error)||(team&&commanderLoading));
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
  const missingAgent=installed&&(racing?entries.some(entry=>!installed.includes(entry.agent.agent)||(team&&!installed.includes(entry.worker.agent))):!installed.includes(agent.agent));
  const blocked=busy||preparing||missingAgent||(multi&&!commander)||!selected||files.some(needsFile)||!prompt.trim();
  async function submit(e:React.FormEvent){e.preventDefault();if(blocked)return;setBusy(true);setError('');
    const title=titleFromPrompt(prompt);
    try{setUploading(files.some(item=>item.file));const uploaded=await uploadAttachments(api,hostId,files);
    setUploading(false);offlineDrafts()?.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const race={kind,contestants:entries.map(({agent,worker})=>team?{agent,worker}:{agent}),commander:source?.commander,automatic};
    const topicId=source?.id??destination?.id;
    const payload={attachments:uploaded,prompt,
      commander_permission_mode:multi?commanderMode:undefined,
      ...(topicId?(racing?{id:topicId}:{topic_id:topicId,title}):{project_id:project,title,auto_title:true}),
      ...(racing?{race}:destination?{...agent,collaborate:multi}:{...agent,orchestrate:multi})};
    const encoded=JSON.stringify({hostId,...payload});
    if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    offlineDrafts()?.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const args={...payload,hostId,idempotencyKey:submission.current.key};
    if(destination&&!racing)destination.start(await api<SessionTask>('task',args));
    else created(await api<CreatedTopic>(topicId?'startRace':'startTopic',args),hostId);
    for(const suffix of ['','.files','.uploaded','.submission'])offlineDrafts()?.removeItem(draftKey+suffix);
    close();
    }catch(e){setUploading(false);setError(workspaceError(e))}finally{setBusy(false)}
  }
  const composer=useRef<HTMLTextAreaElement>(null);
  const recipient:AgentSelection=(racing?entries[0]?.agent:multi?lead:agent)??agent;
  const startLabel=uiText('startRace');
  const commanderName=commander&&`${agentNames[commander.agent]||commander.agent} · ${commander.model||uiText('default')}`;
  if(paused)return null;
  const execution=<ExecutionOptions {...{kind,racing,busy}} existing={!!source} change={(next,enabled)=>{
    if(kind!==next||racing!==enabled)previousHeight.current=fields.current!.offsetHeight;
    setKind(next);setRacing(enabled);setError('');
  }}/>;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={()=>{if(!busy)close()}}>
    <form data-racing={racing||undefined} onSubmit={submit} onKeyDown={event=>{
      if(event.defaultPrevented||event.nativeEvent.isComposing||chord(event)!==createShortcut)return;
      event.preventDefault();
      if(!blocked&&!event.repeat)event.currentTarget.requestSubmit();
    }}>
      <header className="project-sheet-heading"><h1 id="topic-create-title">{source?(source.commander?appearance.t('workerRace'):startLabel):uiText(destination?'addTask':'newTopic')}</h1>{source&&<RaceInfo kind={kind}/>}<button type="button" className="sheet-dismiss" aria-label={uiText('dismissProject')} disabled={busy} onClick={close}><X size={18}/></button></header>
      <div className="topic-create-fields" ref={fields}>
        {destination?<div className="task-destination" title={selected?.name+' / '+destination.title}>
          <FolderOpen size={15} aria-hidden="true"/>
          <span>{selected?.name}</span><span aria-hidden="true">/</span><span>{destination.title}</span>
        </div>:source?<div className="race-source">{source.title}{source.commander&&source.lead&&<span>{appearance.t('commanderRole')} <AgentIcon agent={source.lead.agent} size={16}/>{agentNames[source.lead.agent]}</span>}</div>:<div className="topic-destination">{(canManageDevices()||hosts.size>0)&&<ChoicePicker label={uiText('device')} value={hostId} onChange={switchHost} disabled={busy} items={[{value:'',label:canManageDevices()?uiText('thisMac'):entryName()||uiText('device'),icon:<Laptop size={19}/>},...Array.from(hosts,([value,label])=>({value,label,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label={uiText('project')} value={project} onChange={setProject} disabled={busy||!available.length} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>}
      <CreationAttachments files={files} onChange={selectFiles} onError={setError} disabled={busy}>
        {pasteImages=><ComposerInput multiline={multiline} composer={composer} api={api} agent={recipient.agent}
          project={{id:selected?.id??'',hostId,providerId:recipient.provider_id}}
          label={uiText('whatWouldYouLikeToDo')} placeholder={uiText('topicPromptPlaceholder')}
          draft={prompt} setDraft={setPrompt} paste={pasteImages} disabled={busy}/>}
      </CreationAttachments>
      <div className="topic-execution">
        {foldExecution&&!source?<details className="mobile-disclosure">
          <summary>{uiText('executionMode')}<span>{racing?raceLabel(kind):uiText(multi?'collaborate':'solo')}</span><ChevronRight size={16}/></summary>
          {execution}
        </details>:execution}
        {preparing?<div className="race-loading" role="status"><LoaderCircle className="spin" size={16}/>{uiText('loading')}</div>:
          racing?<RaceFields {...{kind,entries,busy,api,hostId,automatic,judge,options}} update={team?setTeams:setIndividuals}/>:
          <div className={multi?'race-entry is-team':'solo-agent'}>
            {multi&&<div className="project-commander" aria-busy={commanderLoading}>
              <span>{appearance.t('commanderRole')}</span>
              {commanderLoading?<span className="topic-commander"><LoaderCircle aria-label={uiText('loading')} className="spin" size={16}/></span>:
                commander?<span className="topic-commander"><AgentIcon agent={commander.agent}/><span title={commanderName||undefined}>{commanderName}</span>
                  {access&&<ChoicePicker hideLabel label={appearance.t('commanderRole')+' · '+uiText('permissions')}
                    value={commanderMode??access.defaults.permission_mode} disabled={busy}
                    items={access.capabilities.permission_modes.map(value=>({value,label:permissionLabel(value)}))}
                    onChange={setCommanderMode}/>}
                </span>:
                configure?<button type="button" disabled={busy} onClick={()=>{setError('');configure(hostId,project)}}>{appearance.t('commanderMissing')}</button>:
                <span>{uiText('unavailable')}</span>}
            </div>}
            <AgentPicker openAbove options={options} label={multi?appearance.t('workerRole'):uiText('agentLabel')} value={agent} onChange={setAgent} api={api} hostId={hostId} disabled={busy}/>
          </div>}
      </div>
      </div>
      <footer>
        {error&&<p role="alert">{error}</p>}
        <SubmitButton disabled={blocked} busy={busy} uploading={uploading}
          progress={racing?uiText('startingRace'):uiText('creating')}>
          {racing?startLabel:uiText('create')}
          <kbd aria-hidden="true">
            {mac?<Command size={11}/>:'Ctrl'}
            <CornerDownLeft size={14}/>
          </kbd>
        </SubmitButton>
      </footer>
    </form>
  </Modal>;
}
