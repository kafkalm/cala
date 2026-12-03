import {scopedKey} from '../../api/mobileCache';
import {mobileHostPage,nativeMobile} from '../../api/mobileHost';
import {newId} from '../../ui/newId';
import {CreationAttachments,useCreationAttachments} from './CreationAttachments';
import {Modal} from '../../ui/Modal';
import React,{useEffect,useRef,useState} from 'react';
import {FolderOpen,Laptop,Monitor,X,LoaderCircle} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {Appearance} from '../../useAppearance';
import {AgentPicker,AgentIcon,agentNames,type AgentSelection,type WorkspaceApi} from './AgentPicker';
import type {SessionTask} from '../session/transcript';
export type TopicProject={id:string;name:string;default_agent?:string;default_provider_id?:string|null;default_model?:string|null;default_worktree?:boolean};
type Peer={host_id:string;name:string;status:string};
type Commander={agent:string;model?:string}|null;
export type CreatedTopic={topic:{id:string;project_id:string;title:string};task:SessionTask};
export function titleFromPrompt(prompt:string){
  return Array.from(prompt.trim().split(/\n|(?<=[.!?。！？])\s+/)[0]).slice(0,64).join('');
}
export function TopicCreateDialog({appearance,api,projects,initialProject,initialHost='',initialPrompt='',compact=false,close,created}:{appearance:Appearance;api:WorkspaceApi;projects:TopicProject[];initialProject:string;initialHost?:string;initialPrompt?:string;compact?:boolean;close:()=>void;created:(result:CreatedTopic,hostId:string)=>void}){
  const zh=appearance.locale==='zh-CN';
  const draftKey=scopedKey('topicDraft.'+initialProject);
  const [hostId,setHostId]=useState(initialHost),[peers,setPeers]=useState<Peer[]>([]),[available,setAvailable]=useState(projects),[project,setProject]=useState(initialProject),[prompt,updatePrompt]=useState(()=>initialPrompt||(nativeMobile?.scope?localStorage.getItem(draftKey):'')||'');
  function setPrompt(text:string){updatePrompt(text);if(nativeMobile?.scope)localStorage.setItem(draftKey,text)}
  const [agent,setAgent]=useState<AgentSelection>({agent:'codex'}),[worktree,setWorktree]=useState(false),[multi,setMulti]=useState(false),[commander,setCommander]=useState<Commander>(null);
  const [busy,setBusy]=useState(false),[loading,setLoading]=useState(false),[error,setError]=useState(''),[commanderLoading,setCommanderLoading]=useState(false);
  const attachments=useCreationAttachments(api,hostId);
  type Uploaded={id:string;name:string};
  const [restored,setRestored]=useState<Uploaded[]>(()=>nativeMobile?.scope?JSON.parse(localStorage.getItem(draftKey+'.uploaded')||'[]'):[]);
  const [missingFiles,setMissingFiles]=useState<string[]>(()=>nativeMobile?.scope
    ? (JSON.parse(localStorage.getItem(draftKey+'.files')||'[]') as string[]).filter(name=>!restored.some(file=>file.name===name)) : []);
  function selectFiles(files:File[],missing=missingFiles.filter(name=>!files.some(file=>file.name===name))){
    attachments.setFiles(files);setMissingFiles(missing);
    if(nativeMobile?.scope){
      localStorage.setItem(draftKey+'.files',JSON.stringify([...missing,...files.map(f=>f.name)]));
      localStorage.setItem(draftKey+'.uploaded',JSON.stringify(restored));
    }
  }
  function removeRestored(file:Uploaded){
    const next=restored.filter(item=>item.id!==file.id);
    setRestored(next);
    if(nativeMobile?.scope){
      localStorage.setItem(draftKey+'.files',JSON.stringify([...missingFiles,...attachments.files.map(f=>f.name)]));
      localStorage.setItem(draftKey+'.uploaded',JSON.stringify(next));
    }
  }
  const submission=useRef<{body:string;key:string}|undefined>(nativeMobile?.scope?JSON.parse(localStorage.getItem(draftKey+'.submission')||'null'):undefined);
  useEffect(()=>{api<{peers:Peer[]}>('peers').then(data=>setPeers(data.peers)).catch(e=>setError(String(e)))},[]);
  useEffect(()=>{if(hostId===initialHost){setAvailable(projects);setProject(!initialProject?'':projects.some(p=>p.id===initialProject)?initialProject:projects[0]?.id||'');setLoading(false);setError('');return}let current=true;setLoading(true);setError('');api<{projects:TopicProject[]}>('deviceSnapshot',{hostId}).then(data=>{if(current){setAvailable(data.projects);setProject(data.projects[0]?.id||'')}}).catch(e=>{if(current){setAvailable([]);setProject('');setError(String(e))}}).finally(()=>{if(current)setLoading(false)});return()=>{current=false}},[hostId]);
  useEffect(()=>{const selected=available.find(p=>p.id===project);if(!selected)return;setAgent({agent:selected.default_agent||'codex',provider_id:selected.default_provider_id||undefined,model:selected.default_model||undefined});setWorktree(selected.default_worktree||false);setMulti(false);setCommander(null);setCommanderLoading(true);let current=true;api<Commander>('orchestrator',{id:project,hostId}).then(data=>{if(current)setCommander(data)}).catch(e=>{if(current)setError(String(e))}).finally(()=>{if(current)setCommanderLoading(false)});return()=>{current=false}},[project,available,hostId]);
  async function submit(e:React.FormEvent){e.preventDefault();if(busy||missingFiles.length||!prompt.trim())return;setBusy(true);setError('');
    const text=prompt.trim(),title=titleFromPrompt(text);
    try{const uploaded=[...restored,...await attachments.upload()];
    if(nativeMobile?.scope)localStorage.setItem(draftKey+'.uploaded',JSON.stringify(uploaded));
    const payload={attachments:uploaded,project_id:project,title,prompt:text,worktree,orchestrate:multi,...agent};const encoded=JSON.stringify({hostId,...payload});if(submission.current?.body!==encoded)submission.current={body:encoded,key:newId()};
    if(nativeMobile?.scope)localStorage.setItem(draftKey+'.submission',JSON.stringify(submission.current));
    const result=await api<CreatedTopic>('startTopic',{...payload,hostId,idempotencyKey:submission.current.key});if(nativeMobile?.scope){localStorage.removeItem(draftKey);localStorage.removeItem(draftKey+'.files');localStorage.removeItem(draftKey+'.uploaded');localStorage.removeItem(draftKey+'.submission')}close();created(result,hostId)}catch(e){setError(String(e))}finally{setBusy(false)}
  }
  const toggle=(label:string,checked:boolean,onChange:()=>void,disabled=false)=><div className="topic-option-row"><span>{label}</span><button type="button" role="switch" aria-label={label} aria-checked={checked} className="topic-switch" disabled={disabled||busy} onClick={onChange}><span/></button></div>;
  return <Modal className="project-editor project-sheet topic-create-dialog" aria-labelledby="topic-create-title" onClose={close}>
    <form onSubmit={submit}><header className="project-sheet-heading"><h1 id="topic-create-title">{zh?'新建 Topic':'New Topic'}</h1><button type="button" className="sheet-dismiss" aria-label={zh?'关闭':'Close'} onClick={()=>close()}><X size={18}/></button></header>
      <div className="topic-create-fields"><div className="topic-destination">{!mobileHostPage&&<ChoicePicker label={zh?'设备':'Device'} value={hostId} onChange={setHostId} disabled={busy} items={[{value:'',label:zh?'本机':'This Mac',icon:<Laptop size={19}/>},...peers.map(peer=>({value:peer.host_id,label:peer.name,icon:<Monitor size={19}/>}))]}/>}<ChoicePicker label="Project" value={project} onChange={setProject} disabled={busy||loading} items={available.map(p=>({value:p.id,label:p.name,icon:<FolderOpen size={19}/>}))}/></div>
      <textarea required autoFocus aria-label={zh?'任务描述':'What would you like to do?'} placeholder={zh?'你想做什么？':'What would you like to do?'} value={prompt} onChange={e=>setPrompt(e.target.value)} className="topic-intent" disabled={busy}/>
      {compact&&<CreationAttachments files={attachments.files} onChange={selectFiles} extraCount={restored.length} zh={zh} disabled={busy}/>}
      {restored.map(file=><div className="creation-attachment" key={file.id}><span>{file.name}</span><button type="button" disabled={busy} aria-label={(zh?'移除 ':'Remove ')+file.name} onClick={()=>removeRestored(file)}><X size={14}/></button></div>)}
      {missingFiles.map((name,i)=><div className="creation-attachment" key={i}><span>{name} · {zh?'重新选择':'Select again'}</span><button type="button" aria-label={(zh?'移除 ':'Remove ')+name} onClick={()=>selectFiles(attachments.files,missingFiles.filter((_,n)=>n!==i))}><X size={14}/></button></div>)}
      <div className="topic-execution">{multi?<>{toggle('Multi-agent',multi,()=>setMulti(false))}<div className="topic-agent-team"><div className="topic-commander"><span>Commander</span><AgentIcon agent={commander!.agent}/><span>{agentNames[commander!.agent]}<i> · </i>{commander!.model||(zh?'默认':'Default')}</span></div><AgentPicker label="Worker" value={agent} onChange={setAgent} api={api} hostId={hostId} locale={appearance.locale} disabled={busy}/></div></>:<AgentPicker value={agent} onChange={setAgent} api={api} hostId={hostId} locale={appearance.locale} disabled={busy}/>}
      {toggle('Worktree',worktree,()=>setWorktree(!worktree))}{!multi&&toggle('Multi-agent',false,()=>{if(commander)setMulti(true);else setError(zh?'请先在 Project 中配置 Commander':'Configure a Commander in Project settings first')},commanderLoading)}
      </div>{error&&<p className="topic-create-error" role="alert">{error}</p>}
      </div><footer><button disabled={busy||loading||!!missingFiles.length||!project||!prompt.trim()} type="submit">{busy&&<LoaderCircle size={15} className="spin"/>}Create</button></footer>
    </form>
  </Modal>;
}
