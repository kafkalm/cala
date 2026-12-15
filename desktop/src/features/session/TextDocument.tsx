import React,{useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {ArrowDown,ArrowUp,Check,Code,Eye,GitCompare,LoaderCircle,Pencil,Save} from 'lucide-react';
import {structuredPatch} from 'diff';
import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ArtifactView,type ContentProps} from './SessionContent';
import {MarkdownAnnotations} from './MarkdownAnnotations';
import {SourcePreview} from './SourcePreview';
import type {SessionArtifact} from './transcript';

type Mode='preview'|'source'|'edit'|'diff';
type Draft={text:string;expected:string};
// Returning to a session in the same window must not lose an unsaved edit.
const drafts=new Map<string,Draft>();
export function forgetDraft(key:string){drafts.delete(key)}
export function hasDraft(key:string){return drafts.has(key)}

type Props={
  version?:number;git?:boolean;artifact:SessionArtifact;active:boolean;compact?:boolean;onAnnotate?:(feedback:string)=>void;
  api:WorkspaceApi;taskId:string;draftKey:string;contentProps:ContentProps;
  actions:React.ReactNode;dirtyChanged:(dirty:boolean)=>void;saved:(value:SessionArtifact)=>void;
};

export function TextDocument({version,git,artifact,active,compact,onAnnotate,api,taskId,draftKey,actions,dirtyChanged,saved,contentProps}:Props){
  const {path,text='',location}=artifact;
  const markdown=artifact.kind==='markdown';
  const writable=Boolean(path&&onAnnotate);
  const [draft,setDraft]=useState(()=>drafts.get(draftKey));
  const [mode,setMode]=useState<Mode>(()=>draft&&writable?'edit':markdown&&!location?'preview':'source');
  const [saving,setSaving]=useState(false);
  const [success,setSuccess]=useState(false);
  const [error,setError]=useState('');
  const [diffError,setDiffError]=useState('');
  const [head,setHead]=useState<string>();
  const [loading,setLoading]=useState(false);
  const [revision,setRevision]=useState(0);
  const diff=useRef<HTMLDivElement>(null);
  const body=draft?.text??text;
  const current=useMemo(()=>({...artifact,text:body}),[artifact,body]);
  const source=mode==='edit'||mode==='source';
  const [visited,setVisited]=useState(source);
  // A confirmed refresh resets the buffer and undo history, not the selected view.
  useLayoutEffect(()=>{
    if(version){setDraft(undefined);setError('');setSuccess(false)}
  },[version]);
  useLayoutEffect(()=>{if(location)setMode(m=>m==='edit'?m:'source')},[location]);
  useLayoutEffect(()=>{if(source)setVisited(true)},[source]);
  useEffect(()=>{
    if(!success)return;
    const timer=window.setTimeout(()=>setSuccess(false),1600);
    return ()=>window.clearTimeout(timer);
  },[success]);
  function change(value:string){
    if(!writable||saving)return;
    const expected=draft?.expected??text;
    const next=value===expected?undefined:{text:value,expected};
    if(next)drafts.set(draftKey,next);else forgetDraft(draftKey);
    if(!next)setError('');
    setDraft(next);
    if(Boolean(draft)!==Boolean(next))dirtyChanged(Boolean(next));
    setSuccess(false);
  }
  async function save(){
    if(!draft||!writable||saving)return;
    setSaving(true);setError('');
    try{
      await api('saveSessionFile',{id:taskId,path,...draft});
      if(drafts.get(draftKey)===draft){
        forgetDraft(draftKey);setDraft(undefined);saved(current);setSuccess(true);
      }
    }catch(e){
      setError(String(e).includes('file_changed')?uiText('fileConflict'):workspaceError(e));
    }finally{setSaving(false)}
  }
  useEffect(()=>{
    if(!active||!writable)return;
    const shortcut=(e:KeyboardEvent)=>{
      if(!document.querySelector('.file-discard')&&(e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='s'&&!e.altKey){
        e.preventDefault();void save();
      }
    };
    window.addEventListener('keydown',shortcut);
    return ()=>window.removeEventListener('keydown',shortcut);
  });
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
      {path&&git!==false&&toggle('diff',uiText('uncommittedChanges'),GitCompare)}
    </div>
    {writable&&<button type="button" className="file-save" aria-label={uiText('save')}
      data-saved={success} title={uiText(success?'saved':'save')} disabled={!draft||saving} aria-busy={saving} onClick={save}>
      {saving?<LoaderCircle className="status-spin" size={15}/>:success?<Check size={15}/>:<Save size={15}/>}
      <span>{uiText(success?'saved':'save')}</span>
    </button>}
    {error&&<span role="alert" className="file-action-error">{error}</span>}
  </>;
  return <>
    {markdown?<MarkdownAnnotations active={active} compact={compact} artifact={current} source={mode!=='preview'}
      toolbar={toolbar} onAddToMessage={onAnnotate}>
      {preview}
    </MarkdownAnnotations>:<div className="tool-document-bar">{toolbar}</div>}
    {(source||visited)&&<div className="file-code" hidden={!source}>
      <SourcePreview key={version} artifact={current} active={active&&source} edit={mode==='edit'&&writable&&!saving} onChange={change}/>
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
  </>;
}
