import {uiText} from '../../i18n';
import {SessionTerminal} from './SessionTerminal';
import {nativeMobile} from '../../api/mobileHost';
import {SessionChanges} from './SessionChanges';
import {SourcePreview} from './SourcePreview';
import {workspaceError} from '../../api/workspace';
import {fullPath,type RootInfo} from './fileLinks';
import {SessionFiles,copyPath} from './SessionFiles';
import {newId} from '../../ui/newId';
import type {WorkspaceApi} from '../topics/AgentPicker';
import React,{useEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {Menu} from '@base-ui/react/menu';
import {Check,Copy,RefreshCw,Terminal,Globe,FileText,FolderOpen,Plus,X,Image as ImageIcon,Minus,PanelRightOpen} from 'lucide-react';
import {ArtifactView,type ContentProps} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionBrowser} from './SessionBrowser';
import {MarkdownAnnotations} from './MarkdownAnnotations';
import type {Appearance} from '../../useAppearance';

type ToolTab={id:string;terminal?:number;name:string;artifact?:SessionArtifact};
function FileActions({address,reload}:{address:string;reload?:()=>Promise<void>}){
  const [copied,setCopied]=useState(false);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  useEffect(()=>{
    if(!copied)return;
    const timeout=window.setTimeout(()=>setCopied(false),1600);
    return ()=>window.clearTimeout(timeout);
  },[copied]);
  const copyLabel=uiText(copied?'copied':'copyFullPath');
  return <>
    <span className="file-address" title={address} dir="rtl"><bdi dir="ltr">{address}</bdi></span>
    <button type="button" title={copyLabel} aria-label={copyLabel} data-copied={copied} onClick={async()=>{
      setError('');
      try{await copyPath(address);setCopied(true)}catch{setError(uiText('copyFailed'))}
    }}>{copied?<Check size={15}/>:<Copy size={14}/>}</button>
    {reload&&<button type="button" title={uiText('refresh')} aria-label={uiText('refresh')} aria-busy={busy} disabled={busy} onClick={async()=>{
      setBusy(true);setError('');
      try{await reload()}catch(e){setError(workspaceError(e))}finally{setBusy(false)}
    }}><RefreshCw size={15} className={busy?'status-spin':''}/></button>}
    {error&&<span className="file-action-error" role="alert">{error}</span>}
  </>;
}

function DocumentPanel({artifact,contentProps,active,compact,onAnnotate,fileRoot,update}:{
  artifact:SessionArtifact;contentProps:ContentProps;active:boolean;compact?:boolean;onAnnotate?:(feedback:string)=>void;
  fileRoot?:RootInfo;update:(next:SessionArtifact)=>void;
}){
  const [zoom,setZoom]=useState(100);
  const {path,kind}=artifact;
  const toolbar=path&&kind!=='diff'&&fileRoot
    ?<FileActions address={fullPath(path,fileRoot)} reload={async()=>{
        const file=await contentProps.loadFile(path);
        update({...artifact,...file});
      }}/>
    :<span className="file-address" title={artifact.name}>{artifact.name}</span>;
  if(kind==='markdown')return <MarkdownAnnotations active={active} compact={compact} artifact={artifact}
    toolbar={toolbar} onAddToMessage={onAnnotate}><ArtifactView artifact={artifact} {...contentProps}/></MarkdownAnnotations>;
  return <>
    {kind!=='diff'&&<div className="tool-document-bar">
      {toolbar}
      {kind==='image'&&<>
        <button aria-label={uiText('zoomOut')} disabled={zoom<=25} onClick={()=>setZoom(v=>v-25)}><Minus size={14}/></button>
        <button onClick={()=>setZoom(100)} aria-label={uiText('resetZoom')}>{zoom}%</button>
        <button aria-label={uiText('zoomIn')} disabled={zoom>=300} onClick={()=>setZoom(v=>v+25)}><Plus size={14}/></button>
      </>}
    </div>}
    {kind==='file'?<SourcePreview artifact={artifact} active={active}/>:
      <div className="tool-document-scroll">{kind==='image'?<img className="tool-image" style={{width:zoom+'%',maxWidth:'none'}} src={artifact.src} alt={artifact.name}/>:<ArtifactView artifact={artifact} {...contentProps}/>}</div>}
  </>;
}
export function SessionTools({fileRoot,setFileRoot,terminalRequest,onTerminalActive,appearance,artifact,contentProps,api,taskId,visible,compact,onAnnotate,changeVersion,onEmpty}:{
  fileRoot?:RootInfo;setFileRoot:(root:RootInfo)=>void;
  terminalRequest:number;onTerminalActive:(active:boolean)=>void;
  api:WorkspaceApi;taskId:string;artifact?:SessionArtifact;contentProps:ContentProps;appearance:Appearance;
  onEmpty:()=>void;changeVersion:string;visible:boolean;compact?:boolean;onAnnotate?:(feedback:string)=>void;
}){
  const {t}=appearance,file=useRef<HTMLInputElement>(null),root=useRef<HTMLDivElement>(null);
  const [tabs,setTabs]=useState<ToolTab[]>([]),[active,setActive]=useState<string|null>(null),[error,setError]=useState('');
  const [filesVisited,setFilesVisited]=useState(false);
  const [refreshCount,setRefreshCount]=useState(0);
  const selected=tabs.find(tab=>tab.id===active)?.artifact;
  const [filesOpen,setFilesOpen]=useState(true);
  const layout=useRef<HTMLDivElement>(null);
  useEffect(()=>{if(visible && (filesOpen||artifact?.path)) setFilesVisited(true)},[visible,filesOpen,artifact?.path]);
  function openArtifact(value:SessionArtifact){
    const id=(value.kind==='diff'?'diff:':'file:')+(value.path||value.src||value.name);
    if(layout.current && layout.current.clientWidth<550) setFilesOpen(false);
    const tab={id,name:value.name,artifact:value};
    setTabs(list=>list.some(item=>item.id===id)?list.map(item=>item.id===id?tab:item):[...list,tab]);setActive(id);
  }
  useEffect(()=>{if(artifact)openArtifact(artifact)},[artifact]);
  useEffect(()=>{root.current?.querySelector('[role=tab][aria-selected=true]')?.scrollIntoView({block:'nearest',inline:'nearest'})},[active]);
  function close(id:string){
    const index=tabs.findIndex(tab=>tab.id===id),next=tabs.filter(tab=>tab.id!==id);
    setTabs(next);if(active===id)setActive(next[Math.min(index,next.length-1)]?.id??null);
    if(!next.length){onEmpty();return}
    requestAnimationFrame(()=>root.current?.querySelector<HTMLButtonElement>('[role=tab][aria-selected=true]')?.focus());
  }
  const terminalCount=useRef(0);
  function addTerminal(){
    const terminal=++terminalCount.current,id=newId();
    const name=uiText('terminal')+(terminal>1?' '+terminal:'');
    setFilesOpen(false);setTabs(list=>[...list,{id,terminal,name}]);setActive(id);
  }
  useEffect(()=>{
    if(!terminalRequest)return;
    const last=tabs.find(tab=>tab.id===active&&tab.terminal)??tabs.findLast(tab=>tab.terminal);
    if(last){setFilesOpen(false);setActive(last.id)}else addTerminal();
  },[terminalRequest]);
  const inTerminal=tabs.some(tab=>tab.id===active&&tab.terminal);
  useEffect(()=>onTerminalActive(inTerminal),[inTerminal,onTerminalActive]);
  function browser(){const id=newId();setTabs(list=>[...list,{id,name:uiText('newTab')}]);setActive(id)}
  const openFile=()=>file.current?.click();
  return <aside className="session-tools" aria-label={t('toolsWorkspace')}>
    <div className="session-tool-layout" ref={layout} data-files-open={filesOpen}>
    <Tabs.Root ref={root} value={active} onValueChange={value=>setActive(value as string|null)} className="tool-tabs-root">
      <div className="session-tool-strip">
        <Tabs.List className="session-tool-tabs" aria-label={t('toolsWorkspace')}>

          {tabs.map(tab=><div className="tool-tab" key={tab.id} data-active={active===tab.id}>
            <Tabs.Tab value={tab.id} title={tab.name} onKeyDown={e=>{if(e.key==='Delete'){e.preventDefault();close(tab.id)}}}>{tab.terminal?<Terminal size={15}/>:(!tab.artifact||tab.artifact.kind==='browser')?<Globe size={15}/>:tab.artifact.kind==='image'?<ImageIcon size={15}/>:<FileText size={15}/>}<span>{tab.name}</span></Tabs.Tab>
            <button className="tool-tab-close" type="button" tabIndex={active===tab.id?0:-1} aria-label={uiText('close')+tab.name} onClick={()=>close(tab.id)}><X size={13}/></button>
          </div>)}
        </Tabs.List>
        <Menu.Root><Menu.Trigger className="tool-add" aria-label={uiText('newToolTab')}><Plus size={16}/></Menu.Trigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="agent-picker-menu base-popup tool-add-menu">
            {!nativeMobile&&<Menu.Item nativeButton render={<button type="button"/>} onClick={addTerminal}><Terminal size={16}/>{uiText('terminal')}</Menu.Item>}
            <Menu.Item nativeButton render={<button type="button"/>} onClick={browser}><Globe size={16}/>{uiText('newBrowserTab')}</Menu.Item>
            <Menu.Item nativeButton render={<button type="button"/>} onClick={openFile}><FolderOpen size={16}/>{t('toolsOpenFile')}</Menu.Item>
          </Menu.Popup></Menu.Positioner></Menu.Portal>
        </Menu.Root>
        {!filesOpen&&<button className="tool-add" title={uiText('showExplorer')} aria-label={uiText('showExplorer')} onClick={()=>setFilesOpen(true)}><PanelRightOpen size={15}/></button>}
      </div>
      {tabs.map(tab=><Tabs.Panel key={tab.id} value={tab.id} keepMounted className="tool-panel">{tab.terminal?<SessionTerminal scheme={appearance.terminalTheme} api={api} taskId={taskId} active={visible&&active===tab.id} dark={appearance.darkMode}/>:tab.artifact&&tab.artifact.kind!=='browser'?<DocumentPanel fileRoot={fileRoot} update={next=>setTabs(list=>list.map(item=>item.artifact===tab.artifact?{...item,artifact:next}:item))} artifact={tab.artifact} contentProps={contentProps} active={visible&&active===tab.id} compact={compact} onAnnotate={onAnnotate}/>:<SessionBrowser api={api} taskId={taskId} initialUrl={tab.artifact?.src} appearance={appearance} onTitle={name=>setTabs(list=>list.map(item=>item.id===tab.id&&item.name!==name?{...item,name}:item))}/>}</Tabs.Panel>)}
    </Tabs.Root>
    <div className="session-explorer" hidden={!filesOpen}>
      {filesVisited && <SessionFiles root={fileRoot} setRoot={setFileRoot} api={api} taskId={taskId} selected={selected?.path} onRefresh={()=>setRefreshCount(n=>n+1)}
        collapse={()=>setFilesOpen(false)} open={(path,line)=>{setError('');contentProps.open({kind:'file',name:path.split('/').pop()||path,path,location:line?{line}:undefined},setError)}}/>}
      {filesVisited && <SessionChanges api={api} taskId={taskId} visible={visible&&filesOpen}
        revision={changeVersion+':'+refreshCount} selected={selected?.kind==='diff'?selected.path:undefined}
        open={path=>{setError('');contentProps.open({kind:'diff',name:(path.split('/').pop()||path)+' · Diff',path},setError)}}/>}
    </div>
    </div>
    <input ref={file} type="file" accept=".pdf,.md,.markdown,.txt,.json,.js,.ts,.tsx,.css,.html,image/*" hidden onChange={async e=>{
      const f=e.currentTarget.files?.[0];e.currentTarget.value='';if(!f)return;
      try{setError('');if(f.type.startsWith('image/')||f.type==='application/pdf'){const src=await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(reader.error);reader.readAsDataURL(f)});openArtifact({kind:f.type==='application/pdf'?'pdf':'image',name:f.name,src})}else openArtifact({kind:/\.(md|markdown)$/i.test(f.name)?'markdown':'file',name:f.name,text:await f.text()})}catch(e){setError(String(e))}
    }}/>{error&&<p role="alert" className="tool-error">{error}</p>}
  </aside>;
}
