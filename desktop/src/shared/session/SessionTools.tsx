import {shortcutLabel,useShortcuts,type ToolAction} from '../shortcuts';
import {usePreviewRefresh} from './usePreviewRefresh';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {remap,baseName,type FileEdit,type FileResult} from './fileActions';
import {ChangeDiff,SessionChanges,type Change,type ChangeScope} from './SessionChanges';
import type {SaveStatus} from '../../ui/autoSave';
import {TextDocument,forgetDraft,hasDraft,flushDraft} from './TextDocument';
import {workspaceError} from '../../api/workspace';
import {missingFile, type FilePanel} from './filePanels';
import {absolute,fullPath,type RootInfo} from './fileLinks';
import {SessionFiles,copyText} from './SessionFiles';
import {terminalLayoutKey} from './terminalLayout';
import {newId} from '../../ui/newId';

import React,{useEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {Menu} from '@base-ui/react/menu';
import {Check,GitBranch,Server,LoaderCircle,Copy,RefreshCw,Terminal,Globe,FileText,FolderOpen,Plus,X,Image as ImageIcon,Minus,PanelRightClose,PanelRightOpen} from 'lucide-react';
import {ArtifactView,type ContentProps} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionBrowser} from './SessionBrowser';
import {Dialog} from '@base-ui/react/dialog';
import type {Appearance} from '../../useAppearance';

type ToolTab = {
  id: string;
  status?: SaveStatus;
  version?: number;
  terminal?: number;
  directory?: string;
  name: string;
  artifact?: SessionArtifact;
};
function tabIcon(tab: ToolTab) {
  if (tab.id === 'side') return <GitBranch size={15} />;
  if (tab.terminal) return <Terminal size={15} />;
  if (!tab.artifact || tab.artifact.kind === 'browser') return <Globe size={15} />;
  if (tab.artifact.kind === 'image') return <ImageIcon size={15} />;
  if (tab.status === 'saving')
    return <LoaderCircle className="status-spin" aria-label={uiText('saving')} size={15} />;
  if (tab.status === 'saved') return <Check className="file-saved" aria-label={uiText('saved')} size={15} />;
  return <FileText size={15} />;
}

export function ToolTabList({
  label,
  tabs,
  active,
  close,
  visible,
}: {
  label: string;
  tabs: ToolTab[];
  active: string | null;
  close: (id: string) => void;
  visible: boolean;
}) {
  const selected = useRef<HTMLDivElement>(null);
  const title = tabs.find((tab) => tab.id === active)?.name;
  React.useLayoutEffect(() => {
    if (visible) selected.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active, visible, title]);
  return (
    <Tabs.List className="session-tool-tabs" aria-label={label}>
      {tabs.map((tab) => {
        const dirty = tab.status === 'pending' || tab.status === 'error';
        const current = active === tab.id;
        return (
          <div
            className="tool-tab"
            key={tab.id}
            ref={current ? selected : null}
            data-dirty={dirty}
            data-active={current}
          >
            <Tabs.Tab
              value={tab.id}
              title={tab.name}
              aria-label={dirty ? tab.name + ' *' : undefined}
              onKeyDown={(e) => {
                if (e.key === 'Delete') {
                  e.preventDefault();
                  close(tab.id);
                }
              }}
            >
              {tabIcon(tab)}
              <span>{tab.name}</span>
            </Tabs.Tab>
            <button
              className="tool-tab-close"
              type="button"
              tabIndex={current ? 0 : -1}
              aria-label={uiText('closeNamed', {name: tab.name})}
              onClick={() => close(tab.id)}
            >
              <X size={13} />
            </button>
          </div>
        );
      })}
    </Tabs.List>
  );
}

export function NewToolMenu({
  terminal,
  browser,
  openFile,
  sideChat,
  explorer,
  triggerClassName = 'tool-add',
  label,
  icon,
}: {
  terminal: () => void;
  browser: () => void;
  openFile?: () => void;
  sideChat?: () => void;
  explorer?: {
    open: boolean;
    hasTabs: boolean;
    toggle: () => void;
  };
  triggerClassName?: string;
  label?: string;
  icon?: React.ReactNode;
}) {
  const keys = useShortcuts();
  const triggerLabel = label ?? uiText('newToolTab');
  const explorerLabel = explorer
    ? uiText(explorer.hasTabs ? (explorer.open ? 'hideTools' : 'showTools') : (explorer.open ? 'hideExplorer' : 'showExplorer'))
    : undefined;
  return (
    <Menu.Root>
      <Menu.Trigger className={triggerClassName} aria-label={triggerLabel} title={triggerLabel}>
        {icon ?? <Plus size={16} />}
      </Menu.Trigger>
      <Menu.Portal container={document.querySelector('.workspace-app')}>
        <Menu.Positioner className="base-positioner" align="end" sideOffset={6}>
          <Menu.Popup className="agent-picker-menu base-popup tool-add-menu">
            {explorer && (
              <>
                <Menu.Item nativeButton render={<button type="button" />} onClick={explorer.toggle}>
                  {explorer.open ? <PanelRightClose size={16} /> : <PanelRightOpen size={16} />}
                  {explorerLabel}
                  {keys.tools && <kbd>{shortcutLabel(keys.tools)}</kbd>}
                </Menu.Item>
                <Menu.Separator />
              </>
            )}
            <Menu.Item nativeButton render={<button type="button" />} onClick={terminal}>
              <Terminal size={16} />
              {uiText('terminal')}
              {keys.newTerminal && <kbd>{shortcutLabel(keys.newTerminal)}</kbd>}
            </Menu.Item>
            <Menu.Item nativeButton render={<button type="button" />} onClick={browser}>
              <Globe size={16} />
              {uiText(openFile ? 'newBrowserTab' : 'toolsBrowser')}
              {keys.newBrowserTab && <kbd>{shortcutLabel(keys.newBrowserTab)}</kbd>}
            </Menu.Item>
            {sideChat && (
              <Menu.Item nativeButton render={<button type="button" />} onClick={sideChat}>
                <GitBranch size={16} />
                {uiText('sideChat')}
              </Menu.Item>
            )}
            {openFile && (
              <Menu.Item nativeButton render={<button type="button" />} onClick={openFile}>
                <FolderOpen size={16} />
                {uiText('toolsOpenFile')}
              </Menu.Item>
            )}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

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
      try{await copyText(address);setCopied(true)}catch{setError(uiText('copyFailed'))}
    }}>{copied?<Check size={15}/>:<Copy size={14}/>}</button>
    {reload&&<button type="button" title={uiText('refresh')} aria-label={uiText('refresh')} aria-busy={busy} disabled={busy} onClick={async()=>{
      setBusy(true);setError('');
      try{await reload()}catch(e){setError(workspaceError(e))}finally{setBusy(false)}
    }}><RefreshCw size={15} className={busy?'status-spin':''}/></button>}
    {error&&<span className="file-action-error" role="alert">{error}</span>}
  </>;
}

function DocumentPanel({revision,artifact,contentProps,active,onAnnotate,fileRoot,update,editor,scope}:{
  scope:ChangeScope;
  revision:string;artifact:SessionArtifact;contentProps:ContentProps;active:boolean;onAnnotate?:(feedback:string)=>void;
  editor:Pick<React.ComponentProps<typeof TextDocument>,'api'|'taskId'|'draftKey'|'statusChanged'|'saved'|'version'>&{refreshed:(next:SessionArtifact)=>void};
  fileRoot?:RootInfo;update:(next:SessionArtifact)=>void;
}){
  const [zoom,setZoom]=useState(100);
  const {path,kind}=artifact;
  usePreviewRefresh(active&&Boolean(path)&&kind!=='diff',revision,async current=>{
    if(!path||hasDraft(editor.draftKey))return;
    const file=await contentProps.loadFile(path,artifact.imageEvent);
    if(!current()||hasDraft(editor.draftKey)||(file.text===artifact.text&&file.src===artifact.src))return;
    editor.refreshed({...artifact,...file});
  });
  if(kind==='diff'&&path&&!artifact.files)return <ChangeDiff key={scope} api={editor.api} taskId={editor.taskId}
    path={path} scope={scope} visible={active} revision={revision}/>;
  const address=path&&fileRoot?fullPath(path,fileRoot):undefined;
  const toolbar=address&&kind!=='diff'&&path
    ?<FileActions address={address} reload={async()=>{
        await flushDraft(editor.draftKey);
        const file=await contentProps.loadFile(path,artifact.imageEvent);
        update({...artifact,...file});
      }}/>
    :<span className="file-address" title={artifact.name}>{artifact.name}</span>;
  if(kind==='markdown'||kind==='file')return <TextDocument {...editor} git={fileRoot?.git} actions={toolbar} address={address} artifact={artifact}
    active={active} onAnnotate={onAnnotate} contentProps={contentProps}/>;
  return <>
    {kind!=='diff'&&<div className="tool-document-bar">
      {toolbar}
      {kind==='image'&&<>
        <button aria-label={uiText('zoomOut')} disabled={zoom<=25} onClick={()=>setZoom(v=>v-25)}><Minus size={14}/></button>
        <button onClick={()=>setZoom(100)} aria-label={uiText('resetZoom')}>{zoom}%</button>
        <button aria-label={uiText('zoomIn')} disabled={zoom>=300} onClick={()=>setZoom(v=>v+25)}><Plus size={14}/></button>
      </>}
    </div>}
    <div className="tool-document-scroll">{kind==='image'?<img className="tool-image" style={{width:zoom+'%',maxWidth:'none'}} src={artifact.src} alt={artifact.name}/>:<ArtifactView artifact={artifact} {...contentProps}/>}</div>
  </>;
}
type ResolveFile = (value: SessionArtifact) => Promise<SessionArtifact>;

function FileTabLoader({artifact, active, resolveFile, loaded}: {
  artifact: SessionArtifact;
  active: boolean;
  resolveFile: ResolveFile;
  loaded: (file?: SessionArtifact) => void;
}) {
  const [error, setError] = useState('');
  const [attempt, retry] = useState(0);
  const complete = React.useEffectEvent(loaded);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    setError('');
    void resolveFile(artifact).then(file => {
      if (cancelled) return;
      complete(file.src?.startsWith('data:application/octet-stream;') ? undefined : file);
    }, reason => {
      if (cancelled) return;
      const message = workspaceError(reason);
      if (missingFile(message)) complete();
      else setError(message);
    });
    return () => { cancelled = true; };
  }, [active, artifact, attempt, resolveFile]);

  return <>
    <div className="tool-document-bar">
      <span title={artifact.path}>{artifact.path}</span>
      {error
        ? <button type="button" onClick={() => retry(n => n + 1)} aria-label={uiText('retry')}><RefreshCw size={15}/></button>
        : <LoaderCircle size={15} className="status-spin" role="status" aria-label={uiText('loading')}/>}
    </div>
    {error && <p role="alert" className="tool-error">{error}</p>}
  </>;
}

export function SessionTools({restoredPanel,localFiles,filePanel,resolveFile,sideRequest,renderSide,rootCache,renderTerminal,toolRequest,onTerminalActive,appearance,artifact,contentProps,api,taskId,visible,onAnnotate,changeVersion,commandVersion,editVersion,onEmpty,onHasTabsChange,onCollapseEmpty,openFileRef,onFilePicked}:{
  restoredPanel?:boolean;filePanel?:FilePanel;resolveFile:ResolveFile;
  sideRequest:number;renderSide?:(active:boolean)=>React.ReactNode;
  rootCache:React.RefObject<RootInfo|null>;
  localFiles:boolean;
  renderTerminal?:(active:boolean,number:number,open:ContentProps['open'],directory?:string)=>React.ReactNode;
  toolRequest?:{action:ToolAction};onTerminalActive:(active:boolean)=>void;
  api:WorkspaceApi;taskId:string;artifact?:SessionArtifact;contentProps:ContentProps;appearance:Appearance;
  onEmpty:()=>void;onHasTabsChange?:(hasTabs:boolean)=>void;onCollapseEmpty?:()=>void;openFileRef?:React.RefObject<(() => void) | null>;onFilePicked?:()=>void;changeVersion:string;commandVersion:number;editVersion:number;visible:boolean;onAnnotate?:(feedback:string)=>void;
}){
  const {t}=appearance,file=useRef<HTMLInputElement>(null),root=useRef<HTMLDivElement>(null);
  const [tabs,setTabs]=useState<ToolTab[]>([]),[active,setActive]=useState<string|null>(null),[error,setError]=useState('');
  const [fileRoot,setFileRoot]=useState<RootInfo>();
  const [filesVisited,setFilesVisited]=useState(false);
  const [scope,setScope]=useState<ChangeScope>('all');
  const [refreshCount,setRefreshCount]=useState(0);
  const selected=tabs.find(tab=>tab.id===active)?.artifact;
  const fileVersion=changeVersion+':'+commandVersion+':'+refreshCount;
  const [filesOpen,setFilesOpen]=useState(true);
  const hasTabs=tabs.length>0;
  const layout=useRef<HTMLDivElement>(null);
  const [explorerWidth,setExplorerWidth]=useState<number>();
  const [filePercent,setFilePercent]=useState(200/3);
  const dragOffset=useRef(0);
  function resizeFiles(percent:number){
    setFilePercent(Math.max(20,Math.min(88,percent)));
  }
  const start=useRef({x:0,width:0});
  function resizeExplorer(width:number){
    const area=hasTabs?layout.current:(layout.current?.closest<HTMLElement>('.session-work-area')??layout.current);
    const minSibling=hasTabs?260:360;
    const maxWidth=Math.max(208,(area?.clientWidth??520)-minSibling);
    setExplorerWidth(Math.max(208,Math.min(maxWidth,Math.round(width))));
  }
  React.useLayoutEffect(()=>{onHasTabsChange?.(hasTabs)},[hasTabs,onHasTabsChange]);
  React.useLayoutEffect(()=>{if(visible&&!renderTerminal)setFilesOpen(true)},[visible,renderTerminal]);
  useEffect(()=>{if(visible && (filesOpen||artifact?.path)) setFilesVisited(true)},[visible,filesOpen,artifact?.path]);
  const [discard,setDiscard]=useState<(()=>void)|null>(null);
  const keyFor=(id:string)=>JSON.stringify([taskId,id]);
  function guard(id:string,done:()=>void){
    const key=keyFor(id);
    if(!hasDraft(key)){done();return}
    setDiscard(()=>()=>{forgetDraft(key);done()});
  }
  function openArtifact(value:SessionArtifact){
    const id=(value.kind==='browser'?'browser:':value.kind==='diff'?'diff:':'file:')+(value.path||value.src||value.name);
    if(!renderTerminal && layout.current && layout.current.clientWidth<550) setFilesOpen(false);
    const tab={id,name:value.name,artifact:value,status:hasDraft(keyFor(id))?'pending' as const:undefined};
    setTabs(list=>list.some(item=>item.id===id)?list.map(item=>item.id===id?{...item,...tab}:item):[...list,tab]);setActive(id);
  }
  React.useLayoutEffect(()=>{if(artifact)openArtifact(artifact)},[artifact]);
  const currentTabs=useRef({tabs,active});
  currentTabs.current={tabs,active};
  async function close(id:string){
    const write=flushDraft(keyFor(id));
    if(write)await write;
    if(!currentTabs.current.tabs.some(item=>item.id===id))return;
    guard(id,()=>{
      const {tabs,active}=currentTabs.current;
      const index=tabs.findIndex(tab=>tab.id===id),next=tabs.filter(tab=>tab.id!==id);
      const number=tabs[index].terminal;
      if(number)localStorage.removeItem(terminalLayoutKey(taskId,number));
      setTabs(next);if(active===id)setActive(next[Math.min(index,next.length-1)]?.id??null);
      if(!next.length){setFilesOpen(true);onEmpty();return}
      requestAnimationFrame(()=>root.current?.querySelector<HTMLButtonElement>('[role=tab][aria-selected=true]')?.focus());
    });
  }
  function openSide(){
    setFilesOpen(false);
    setTabs(list=>list.some(tab=>tab.id==='side')?list:[...list,{id:'side',name:uiText('sideChat')}]);
    setActive('side');
  }
  React.useLayoutEffect(()=>{if(sideRequest)openSide()},[sideRequest]);
  // Apply a new panel before committing tabs, so the empty mount state
  // can never overwrite a background selection. Only the active tab loads.
  const [applied, setApplied] = useState<FilePanel>();
  if (filePanel && applied !== filePanel) {
    setApplied(filePanel);
    const next = new Map(tabs.map(tab => [tab.id, tab]));
    for (const path of filePanel.paths) {
      const id = 'file:' + path;
      if (next.has(id)) continue;
      const name = path.split('/').at(-1) || path;
      const file = artifact?.path === path && artifact.kind !== 'diff' ? artifact : {kind:'file' as const, path, name};
      next.set(id, {id, name, artifact: file});
    }
    setTabs([...next.values()]);
    const path = filePanel.active ?? filePanel.paths.at(-1);
    if (path && !tabs.length) setActive('file:' + path);
  }
  React.useLayoutEffect(() => {
    if (!filePanel) return;
    const paths: string[] = [];
    let current: string | undefined;
    for (const tab of tabs) {
      const path = tab.artifact?.path;
      if (!path || !tab.id.startsWith('file:') || absolute(path)) continue;
      paths.push(path);
      if (tab.id === active) current = path;
    }
    filePanel.paths = paths;
    filePanel.active = current;
    delete filePanel.fallback;
  }, [tabs, active, filePanel]);
  const terminalCount=useRef(0);
  const [changes,setChanges]=useState<Change[]>([]);
  async function editFiles(edits:FileEdit[]){
    const affected=(tab:ToolTab)=>tab.artifact?.path&&remap(tab.artifact.path,edits)!==tab.artifact.path;
    for(const tab of currentTabs.current.tabs.filter(affected)){
      const key=keyFor(tab.id);
      await flushDraft(key);
      if(hasDraft(key))throw Error(uiText('fileUnsaved'));
    }
    const result=await api<FileResult>('editSessionFiles',{id:taskId,edits});
    const done=edits.slice(0,result.changes.length);
    const {tabs,active}=currentTabs.current;
    if(tabs.some(affected)){
      let nextActive=active;
      const next:ToolTab[]=[];
      for(const tab of tabs){
        const file=tab.artifact;
        if(!file?.path||!affected(tab)||hasDraft(keyFor(tab.id))){next.push(tab);continue}
        const path=remap(file.path,done);
        if(path===file.path){next.push(tab);continue}
        if(!path)continue;
        const diff=file.kind==='diff';
        const id=(diff?'diff:':'file:')+path;
        const name=baseName(path)+(diff?' · Diff':'');
        if(active===tab.id)nextActive=id;
        next.push({id,name,artifact:{kind:diff?'diff':'file',name,path}});
      }
      setTabs(next);
      setActive(next.some(t=>t.id===nextActive)?nextActive:next.at(-1)?.id??null);
    }
    setRefreshCount(n=>n+1);
    return result;
  }
  function addTerminal(directory?:string){
    const terminal=++terminalCount.current,id=newId();
    const name=uiText('terminal')+(terminal>1?' '+terminal:'');
    setTabs(list=>[...list,{id,terminal,name,directory}]);setActive(id);
  }
  useEffect(()=>{
    if(!toolRequest)return;
    if(toolRequest.action==='newBrowserTab')return browser();
    if(toolRequest.action==='newTerminal')return addTerminal();
    const last=tabs.find(tab=>tab.id===active&&tab.terminal)??tabs.findLast(tab=>tab.terminal);
    if(last)setActive(last.id);else addTerminal();
  },[toolRequest]);
  const inTerminal=tabs.some(tab=>tab.id===active&&tab.terminal);
  useEffect(()=>onTerminalActive(inTerminal),[inTerminal,onTerminalActive]);
  function browser(){const id=newId();setTabs(list=>[...list,{id,name:uiText('newTab')}]);setActive(id)}
  const openFile=()=>file.current?.click();
  if(openFileRef)openFileRef.current=openFile;
  return <aside className="session-tools" aria-label={t('toolsWorkspace')}>
    <div className="session-tool-layout" ref={layout} data-files-open={filesOpen} data-has-tabs={hasTabs || undefined}>
    <Tabs.Root ref={root} value={active} onValueChange={value=>setActive(value as string|null)} className="tool-tabs-root">
      <div className="session-tool-strip">
        <ToolTabList visible={visible} label={t('toolsWorkspace')} tabs={tabs} active={active} close={close}/>
        {!renderTerminal?<button className="tool-add" type="button" onClick={openFile} aria-label={uiText('toolsOpenFile')}><FolderOpen size={17}/></button>:
        <NewToolMenu sideChat={renderSide?openSide:undefined} terminal={()=>addTerminal()} browser={browser} openFile={openFile}/>}
        {!filesOpen&&<button className="tool-add" title={uiText('showExplorer')} aria-label={uiText('showExplorer')} onClick={()=>setFilesOpen(true)}><PanelRightOpen size={15}/></button>}
      </div>
      {tabs.map(tab=><Tabs.Panel key={tab.id} value={tab.id} keepMounted className="tool-panel">{tab.id==='side'?renderSide?.(visible&&active===tab.id):tab.terminal?renderTerminal?.(visible&&active===tab.id,tab.terminal,contentProps.open,tab.directory):tab.artifact?.kind==='file' && tab.artifact.path && tab.artifact.text===undefined && !tab.artifact.src
        ? <FileTabLoader artifact={tab.artifact} active={visible&&active===tab.id} resolveFile={resolveFile}
            loaded={file=>file?setTabs(list=>list.map(item=>item.artifact===tab.artifact?{...item,artifact:file}:item)):void close(tab.id)}/>
        : tab.artifact&&tab.artifact.kind!=='browser'?<DocumentPanel
          scope={scope} revision={fileVersion} fileRoot={fileRoot} artifact={tab.artifact} contentProps={contentProps}
          active={visible&&active===tab.id} onAnnotate={onAnnotate}
          update={next=>guard(tab.id,()=>setTabs(list=>list.map(item=>item.id===tab.id?
            {...item,status:undefined,artifact:next,version:(item.version??0)+1}:item)))}
          editor={{api,taskId,version:tab.version,draftKey:keyFor(tab.id),
            refreshed:next=>setTabs(list=>list.map(item=>item.artifact===tab.artifact?{...item,artifact:next}:item)),
            statusChanged:status=>setTabs(list=>list.map(item=>item.id===tab.id?{...item,status}:item)),
            saved:next=>{
              setTabs(list=>list.map(item=>item.id===tab.id?{...item,artifact:next}:item));
              setRefreshCount(n=>n+1);
            }
          }}/>:<SessionBrowser visible={visible&&active===tab.id} revision={fileVersion} editVersion={editVersion} api={api} taskId={taskId} initialUrl={tab.artifact?.src}
          file={tab.artifact?.path?tab.artifact:undefined} loadFile={contentProps.loadFile} appearance={appearance} onTitle={name=>setTabs(list=>list.map(item=>item.id===tab.id&&item.name!==name?{...item,name}:item))}/>}</Tabs.Panel>)}
    </Tabs.Root>
    <div className="session-explorer" hidden={!filesOpen} style={{'--changes-height':(100-filePercent)+'%','--explorer-width':explorerWidth==null?undefined:explorerWidth+'px'} as React.CSSProperties}>
      <div className="explorer-divider" role="separator" aria-orientation="vertical" aria-label={uiText('folder')}
        tabIndex={0}
        onPointerDown={e=>{
          if(e.button!==0)return;
          start.current={x:e.clientX,width:e.currentTarget.parentElement!.offsetWidth};
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={e=>{
          if(e.currentTarget.hasPointerCapture(e.pointerId))resizeExplorer(start.current.width+start.current.x-e.clientX);
        }}
        onDoubleClick={()=>setExplorerWidth(undefined)}
        onKeyDown={e=>{
          if(e.key!=='ArrowLeft'&&e.key!=='ArrowRight'&&e.key!=='Home'&&e.key!=='End')return;
          e.preventDefault();
          const width=e.currentTarget.parentElement!.offsetWidth;
          const area=hasTabs?layout.current:(layout.current?.closest<HTMLElement>('.session-work-area')??layout.current);
          resizeExplorer(e.key==='Home'?208:e.key==='End'?(area?.clientWidth??width):width+(e.key==='ArrowLeft'?16:-16));
        }}/>

      <div className="explorer-panes">
        {filesVisited && <SessionFiles restoredPanel={restoredPanel}
          desktop={!contentProps.readOnlyFiles} local={localFiles} changes={changes}
          edit={!contentProps.readOnlyFiles&&onAnnotate?editFiles:undefined} terminal={renderTerminal?addTerminal:undefined}
          visible={visible&&filesOpen} changeVersion={changeVersion+':'+commandVersion} root={fileRoot} setRoot={info=>{rootCache.current=info;setFileRoot(info)}} api={api} taskId={taskId} selected={selected?.path} onRefresh={()=>setRefreshCount(n=>n+1)}
          collapse={()=>{if(hasTabs)setFilesOpen(false);else if(onCollapseEmpty)onCollapseEmpty();else setFilesOpen(false)}} open={(path,line)=>{setError('');contentProps.open({kind:'file',name:path.split('/').pop()||path,path,location:line?{line}:undefined},setError)}}/>}
        {filesVisited && <div className="changes-divider" role="separator" aria-orientation="horizontal"
          aria-label={uiText('changedFiles')} aria-valuemin={20} aria-valuemax={88} aria-valuenow={Math.round(filePercent)}
          tabIndex={0}
          onPointerDown={e=>{
            if(e.button!==0)return;
            const rect=e.currentTarget.getBoundingClientRect();
            dragOffset.current=e.clientY-rect.top-rect.height/2;
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={e=>{
            if(!e.currentTarget.hasPointerCapture(e.pointerId))return;
            const {top,height}=e.currentTarget.parentElement!.getBoundingClientRect();
            resizeFiles((e.clientY-dragOffset.current-top)*100/height);
          }}
          onDoubleClick={()=>setFilePercent(200/3)}
          onKeyDown={e=>{
            if(!['ArrowUp','ArrowDown','Home','End'].includes(e.key))return;
            e.preventDefault();
            resizeFiles(e.key==='Home'?20:e.key==='End'?88:filePercent+(e.key==='ArrowUp'?-5:5));
          }}/>}
        {filesVisited && <SessionChanges restoredPanel={restoredPanel} onChanges={contentProps.readOnlyFiles?undefined:setChanges} api={api} taskId={taskId} visible={visible&&filesOpen}
          scope={scope} onScopeChange={setScope} revision={fileVersion} selected={selected?.kind==='diff'?selected.path:undefined}
          open={path=>{setError('');contentProps.open({kind:'diff',name:(path.split('/').pop()||path)+' · Diff',path},setError)}}/>}
      </div>
      <div className="files-checkout">
        {fileRoot?.device && <span className="files-checkout-device" title={fileRoot.device}><Server size={13}/><bdi>{fileRoot.device}</bdi></span>}
        {fileRoot?.branch && <span title={fileRoot.branch}><GitBranch size={13}/><bdi>{fileRoot.branch}</bdi></span>}
      </div>
    </div>
    </div>
    <Dialog.Root open={Boolean(discard)} onOpenChange={open=>{if(!open)setDiscard(null)}}>
      <Dialog.Portal container={document.querySelector('.workspace-app')}>
        <Dialog.Backdrop className="base-dialog-backdrop"/>
        <Dialog.Popup className="base-dialog markdown-review-dialog file-discard">
          <Dialog.Title>{uiText('discardUnsavedChanges')}</Dialog.Title>
          <footer>
            <Dialog.Close>{uiText('keepEditing')}</Dialog.Close>
            <Dialog.Close onClick={()=>discard?.()}>{uiText('discardEdits')}</Dialog.Close>
          </footer>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
    <input ref={file} type="file" hidden onChange={async e=>{
      const f=e.currentTarget.files?.[0];e.currentTarget.value='';if(!f)return;
      try{setError('');if(f.type.startsWith('image/')||f.type==='application/pdf'){const src=await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(reader.error);reader.readAsDataURL(f)});openArtifact({kind:f.type==='application/pdf'?'pdf':'image',name:f.name,src});onFilePicked?.()}else{
        const text=new TextDecoder('utf-8',{fatal:true}).decode(await f.arrayBuffer());
        if(text.includes('\0'))throw new Error(uiText('binary'));
        openArtifact({kind:/\.(md|markdown)$/i.test(f.name)?'markdown':'file',name:f.name,text});onFilePicked?.();
      }}catch(e){setError(String(e))}
    }}/>{error&&<p role="alert" className="tool-error">{error}</p>}
  </aside>;
}
