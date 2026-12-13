import {workspaceRef} from '../../api/workspaceSnapshot';
import {scopedKey} from '../../api/mobileCache';
import {mobileDeviceToken,nativeMobile} from '../../api/mobileHost';
import {newId} from '../../ui/newId';
import {CreationAttachments,TopicAttachment,useCreationAttachments} from './CreationAttachments';
import {Modal} from '../../ui/Modal';
import React,{useEffect,useRef,useState} from 'react';
import {FolderOpen,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {Switch} from '@base-ui/react/switch';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,type AgentSelection,type WorkspaceApi} from './AgentPicker';
import type {SessionTask} from '../session/transcript';
export type TopicProject={id:string;deviceName?:string;icon?:string|null;name:string;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Commander={agent:string;model?:string}|null;
export type CreatedTopic={topic:{id:string;project_id:string;title:string};task:SessionTask};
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
export function TopicCreateDialog({appearance,api,projects,initialProject,initialHost='',initialPrompt='',close,created}:{appearance:Appearance;api:WorkspaceApi;projects:TopicProject[];initialProject:string;initialHost?:string;initialPrompt?:string;close:()=>void;created:(result:CreatedTopic,hostId:string)=>void}){
  const zh=appearance.locale==='zh-CN';
  const draftKey=scopedKey('topicDraft.'+initialProject);
  const [hostId,setHostId]=useState(initialHost),[project,setProject]=useState(initialProject),[prompt,updatePrompt]=useState(()=>initialPrompt||(nativeMobile?.scope?localStorage.getItem(draftKey):'')||'');
  function setPrompt(text:string){updatePrompt(text);if(nativeMobile?.scope)localStorage.setItem(draftKey,text)}
  const [agent,setAgent]=useState<AgentSelection>({agent:'codex'}),[multi,setMulti]=useState(false),[commander,setCommander]=useState<Commander>(null);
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
    setError('');setMulti(false);setCommander(null);
    if(!selected){setCommanderLoading(false);return}
    setAgent({agent:selected.default_agent||'codex',provider_id:selected.default_provider_id||undefined,model:selected.default_model||undefined});
    setCommanderLoading(true);
    let current=true;
    api<Commander>('orchestrator',{id:project,hostId})
      .then(data=>{if(current)setCommander(data)})
      .catch(e=>{if(current)setError(String(e))})
      .finally(()=>{if(current)setCommanderLoading(false)});
    return()=>{current=false};
  },[project,hostId,Boolean(selected)]);
  const [uploading,setUploading]=useState(false);
  async function submit(e:React.FormEvent){e.preventDefault();if(busy||!selected||missingFiles.length||!prompt.trim())return;setBusy(true);setError('');
    const text=prompt.trim(),title=titleFromPrompt(text);
    try{setUploading(attachments.files.length>0);const uploaded=[...restored,...await attachments.upload()];
    setUploading(false);if(nativeMobile?.scope)localStorage.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const payload={attachments:uploaded,project_id:project,title,prompt:text,orchestrate:multi,...agent};const encoded=JSON.stringify({hostId,...payload});if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    if(nativeMobile?.scope)localStorage.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const result=await api<CreatedTopic>('startTopic',{...payload,hostId,idempotencyKey:submission.current.key});if(nativeMobile?.scope){localStorage.removeItem(draftKey);localStorage.removeItem(draftKey+'.files');localStorage.removeItem(draftKey+'.uploaded');localStorage.removeItem(draftKey+'.submission')}close();created(result,hostId)}catch(e){setError(String(e))}finally{setBusy(false)}
  }
  const orchestrationLabel=zh?'多 Agent 协作':'Orchestration';
  const commanderName=commander&&`${agentNames[commander.agent]||commander.agent} · ${commander.model||(zh?'默认':'Default')}`;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={()=>{if(!busy)close()}}>
    <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="topic-create-title">{zh?'新建 Topic':'New Topic'}</h1><button type="button" className="sheet-dismiss" aria-label={zh?'关闭':'Close'} disabled={busy} onClick={close}><X size={18}/></button></header>
      <div className="topic-create-fields"><div className="topic-destination">{!mobileDeviceToken()&&<ChoicePicker label={zh?'设备':'Device'} value={hostId} onChange={switchHost} disabled={busy} items={[{value:'',label:zh?'本机':'This Mac',icon:<Laptop size={19}/>},...Array.from(hosts,([value,label])=>({value,label,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label={zh?'项目':'Project'} value={project} onChange={setProject} disabled={busy||!available.length} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>
      <CreationAttachments files={attachments.files} onChange={selectFiles} extraCount={restored.length} zh={zh} disabled={busy} draftFiles={<>
        {restored.map((file,i)=><TopicAttachment key={file.id+':'+i} name={file.name} zh={zh} disabled={busy} onRemove={()=>removeRestored(i)}/>)}
        {missingFiles.map((name,i)=><TopicAttachment key={i} name={name} notice={zh?'重新选择':'Select again'} zh={zh} disabled={busy} onRemove={()=>selectFiles(attachments.files,missingFiles.filter((_,n)=>n!==i))}/>)}
      </>}>
        {pasteImages=><textarea required aria-label={zh?'任务描述':'What would you like to do?'} placeholder={zh?'你想做什么？':'What would you like to do?'} value={prompt} onPaste={pasteImages} onChange={e=>setPrompt(e.target.value)} className="topic-intent" disabled={busy}/>}
      </CreationAttachments>
      <div className="topic-execution">
        <AgentPicker label={multi?(zh?'执行 Agent':'Worker'):'Agent'} value={agent} onChange={setAgent} api={api} hostId={hostId} locale={appearance.locale} disabled={busy}/>
        <label className="topic-option-row">
          <span>{orchestrationLabel}</span>
          {multi&&commander&&<span className="topic-commander" title={'Commander · '+commanderName}>
            Commander <AgentIcon agent={commander.agent} size={16}/><span>{commanderName}</span>
          </span>}
          <Switch.Root className="topic-switch" aria-label={orchestrationLabel} checked={multi} disabled={busy||commanderLoading}
            onCheckedChange={checked=>{
              if(checked&&!commander){setError(zh?'请先在项目设置中配置 Commander':'Configure a Commander in Project settings first');return}
              setMulti(checked);
            }}><Switch.Thumb/></Switch.Root>
        </label>
      </div>{error&&<p className="topic-create-error" role="alert">{error}</p>}
      </div><footer><button className="settings-primary" onPointerDown={event=>{
        // Keep the keyboard and submit button in place until the tap activates it.
        if(event.pointerType==='touch'&&document.activeElement?.matches('textarea'))event.preventDefault()
      }} disabled={busy||!!missingFiles.length||!selected||!prompt.trim()} type="submit">{busy&&<LoaderCircle size={15} className="spin"/>}{busy?(uploading?(zh?'上传附件…':'Uploading…'):(zh?'创建中…':'Creating…')):(zh?'创建':'Create')}</button></footer>
    </form>
  </Modal>;
}
