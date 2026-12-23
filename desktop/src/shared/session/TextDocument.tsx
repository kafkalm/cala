import {absolute} from './fileLinks';
import { matches } from '../shortcuts';
import type {WorkspaceApi} from '../../api/workspace';
import React,{useEffect,useLayoutEffect,useMemo,useRef,useState,useSyncExternalStore} from 'react';
import {ArrowDown,ArrowUp,Code,Eye,GitCompare,LoaderCircle,Pencil} from 'lucide-react';
import {AutoSave,type SaveStatus} from '../../ui/autoSave';
import {useFileFind} from './FileFind';
import {structuredPatch} from 'diff';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';

import {ArtifactView,type ContentProps} from './SessionContent';
import {FileAnnotations} from './FileAnnotations';
import {SourcePreview} from './SourcePreview';
import type {SessionArtifact} from './transcript';

type Mode='preview'|'source'|'edit'|'diff';
// Keep in-flight edits and conflicts across session switches.
const drafts=new Map<string,AutoSave<string>>();
export function forgetDraft(key:string){drafts.delete(key)}
export function hasDraft(key:string){return drafts.has(key)}
export function flushDraft(key:string){return drafts.get(key)?.flush()}

function fileBuffer(key:string,text:string,write:(text:string,expected:string)=>Promise<void>){
  const existing=drafts.get(key);
  if(existing)return existing;
  const buffer=new AutoSave(text,write);
  buffer.subscribe(()=>{
    const {status}=buffer.snapshot();
    if(status==='idle'||status==='saved')forgetDraft(key);
    else drafts.set(key,buffer);
  });
  return buffer;
}

type Props={
  address?:string;version?:number;git?:boolean;artifact:SessionArtifact;active:boolean;onAnnotate?:(feedback:string)=>void;
  api:WorkspaceApi;taskId:string;draftKey:string;contentProps:ContentProps;
  actions:React.ReactNode;statusChanged:(status:SaveStatus)=>void;saved:(value:SessionArtifact)=>void;
};

export function TextDocument({address,version,git,artifact,active,onAnnotate,api,taskId,draftKey,actions,statusChanged,saved,contentProps}:Props){
  const {path,text='',location}=artifact;
  const markdown=artifact.kind==='markdown';
  const workspaceFile=path&&!absolute(path);
  const writable=!contentProps.readOnlyFiles&&Boolean(workspaceFile&&onAnnotate);
  const buffer=useMemo(()=>fileBuffer(draftKey,text,async(value,expected)=>{
    await api('saveSessionFile',{id:taskId,path,text:value,expected});
  }),[draftKey,version,text]);
  const {value:body,status,error}=useSyncExternalStore(buffer.subscribe,buffer.snapshot);
  const [success,setSuccess]=useState(false);
  const [mode,setMode]=useState<Mode>(()=>hasDraft(draftKey)&&writable?'edit':markdown&&!location?'preview':'source');
  const [diffError,setDiffError]=useState('');
  const [head,setHead]=useState<string>();
  const [loading,setLoading]=useState(false);
  const [revision,setRevision]=useState(0);
  const diff=useRef<HTMLDivElement>(null);
  const current=useMemo(()=>({...artifact,text:body}),[artifact,body]);
  const source=mode==='edit'||mode==='source';
  const [visited,setVisited]=useState(source);
  useLayoutEffect(()=>{if(location)setMode(m=>m==='edit'?m:'source')},[location]);
  useLayoutEffect(()=>{if(source)setVisited(true)},[source]);
  useLayoutEffect(()=>{
    if(status==='saved'){setSuccess(true);saved(current)}
    else if(status!=='idle')setSuccess(false);
    statusChanged(status==='idle'&&success?'saved':status);
  },[status,success]);
  useEffect(()=>{
    if(!success)return;
    const timer=setTimeout(()=>setSuccess(false),1500);
    return ()=>clearTimeout(timer);
  },[success]);
  useEffect(()=>{
    if(!active||!writable||mode!=='edit')return;
    const flush=()=>{void buffer.flush()};
    window.addEventListener('blur',flush);
    return ()=>{window.removeEventListener('blur',flush);flush()};
  },[active,writable,mode,buffer]);
  useEffect(()=>{
    if(!active||!writable)return;
    const shortcut=(e:KeyboardEvent)=>{
      if(!document.querySelector('.file-discard')&&!e.isComposing&&matches('save',e)){
        e.preventDefault();void buffer.flush(true);
      }
    };
    window.addEventListener('keydown',shortcut);
    return ()=>window.removeEventListener('keydown',shortcut);
  },[active,writable,buffer]);
  useEffect(()=>{
    if(mode!=='diff'||!path||!active)return;
    let stale=false;
    setLoading(true);setHead(undefined);setDiffError('');
    void api<{text:string}>('sessionHead',{id:taskId,path}).then(result=>{
      if(!stale)setHead(result.text);
    }).catch(e=>{if(!stale)setDiffError(workspaceError(e))}).finally(()=>{if(!stale)setLoading(false)});
    return ()=>{stale=true};
  },[mode,path,taskId,active,revision,version]);
  const patch=useMemo(()=>{
    if(mode!=='diff'||head===undefined)return;
    if(head===body)return {hunks:[]};
    const result=structuredPatch('','',head,body,'','',{context:3,timeout:250,maxEditLength:10000});
    if(result&&result.hunks.reduce((total,h)=>total+h.lines.length,0)<=10000)return result;
  },[mode,head,body]);
  const hunks=patch?.hunks??[];
  let plus=0,minus=0;
  for(const hunk of hunks)for(const line of hunk.lines){
    if(line[0]==='+')plus++;
    if(line[0]==='-')minus++;
  }
  function move(direction:number){
    const el=diff.current;
    if(!el)return;
    const list=Array.from(el.querySelectorAll<HTMLElement>('section'));
    const index=list.findIndex(x=>x.dataset.current==='true');
    const next=index>=0?list[(index+direction+list.length)%list.length]:direction>0?list.find(x=>x.offsetTop>el.scrollTop+2)??list[0]
      :list.findLast(x=>x.offsetTop<el.scrollTop-2)??list.at(-1);
    if(next){
      el.scrollTop=next.offsetTop;
      for(const section of list)section.dataset.current=String(section===next);
    }
  }
  function toggle(id:Mode,label:string,Icon:typeof Eye){
    return <button type="button" aria-label={label} title={label} aria-pressed={mode===id}
      onClick={()=>{setMode(id);if(id==='diff'){setLoading(true);setRevision(v=>v+1)}}}><Icon size={15}/></button>;
  }
  const previewFile=mode==='preview'?current:artifact;
  const preview=useMemo(()=>markdown?<ArtifactView artifact={previewFile} {...contentProps}/>:null,
    [markdown,previewFile,contentProps]);
  const find=useFileFind(active,mode,body,patch);
  const conflict=String(error).includes('file_changed');
  const toolbar=<>
    {actions}
    {mode==='diff'&&hunks.length>0&&<div className="file-diff-controls">
      {hunks.length>1&&<>
        <button title={uiText('previousChange')} aria-label={uiText('previousChange')} onClick={()=>move(-1)}><ArrowUp size={15}/></button>
        <button title={uiText('nextChange')} aria-label={uiText('nextChange')} onClick={()=>move(1)}><ArrowDown size={15}/></button>
      </>}
      <span className="diff-add-count">+{plus}</span><span className="diff-remove-count">−{minus}</span>
    </div>}
    <div className="file-modes">
      {markdown&&toggle('preview',uiText('preview'),Eye)}
      {toggle('source',uiText('sourceCode'),Code)}
      {writable&&toggle('edit',uiText('edit'),Pencil)}
      {workspaceFile&&git!==false&&toggle('diff',uiText('uncommittedChanges'),GitCompare)}
    </div>
    {find.trigger}
    {status==='error'&&<span role="alert" className="file-action-error">
      {conflict?uiText('fileConflict'):workspaceError(error)}
      {!conflict&&writable&&<button onClick={()=>void buffer.flush(true)}>{uiText('retry')}</button>}
    </span>}
    {find.bar}
  </>;
  return <FileAnnotations active={active} path={path||artifact.name} address={address}
    mode={mode} toolbar={toolbar} find={find.show} onAddToMessage={onAnnotate}>
    {review=><>
    {markdown&&<div className="tool-document-scroll" tabIndex={0} hidden={mode!=='preview'}>{preview}</div>}
    {(source||visited)&&<div className="file-code" hidden={!source}>
      <SourcePreview review={review} key={version} artifact={current} active={active&&source} edit={mode==='edit'&&writable} onChange={value=>buffer.change(value)} find={find.source}/>
    </div>}
    {mode==='diff'&&<div ref={diff} className="file-diff" tabIndex={0}>
      {loading?<LoaderCircle className="status-spin" size={18}/>:diffError?<p role="alert">{diffError}</p>:!patch?<p>{uiText('diffTooLarge')}</p>:
        !hunks.length?<p>{uiText('noChanges')}</p>:hunks.map(hunk=>{
          let left=hunk.oldStart,right=hunk.newStart;
          return <section key={hunk.oldStart+'-'+hunk.newStart}>
            <div className="file-hunk">@@ −{left},{hunk.oldLines} +{right},{hunk.newLines} @@</div>
            {hunk.lines.map((line,i)=>{
              const sign=line[0],meta=sign==='\\';
              return <div className="patch-line" key={i} data-kind={sign==='+'?'add':sign==='-'?'remove':'context'}>
                <i>{meta||sign==='+'?'':left++}</i><i>{meta||sign==='-'?'':right++}</i><span><b>{sign}</b>{line.slice(1)}</span>
              </div>
            })}
          </section>
        })}
    </div>}
    </>}
  </FileAnnotations>;
}
