import {newId} from '../../ui/newId';
import type {WorkspaceApi} from '../topics/AgentPicker';
import React,{useEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {Menu} from '@base-ui/react/menu';
import {Globe,FileText,FolderOpen,Plus,X,Image as ImageIcon,Minus} from 'lucide-react';
import {ArtifactView,type ContentProps} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionBrowser} from './SessionBrowser';
import {MarkdownAnnotations} from './MarkdownAnnotations';
import type {Appearance} from '../../useAppearance';

type ToolTab={id:string;name:string;artifact?:SessionArtifact};
function DocumentPanel({artifact,contentProps,active,compact,onAnnotate}:{
  artifact:SessionArtifact;contentProps:ContentProps;active:boolean;compact?:boolean;onAnnotate:(feedback:string)=>void;
}){
  const [zoom,setZoom]=useState(100);
  const zh=contentProps.zh;
  if(artifact.kind==='markdown')return <MarkdownAnnotations active={active} compact={compact} zh={zh} path={artifact.path||artifact.name}
    markdown={artifact.text} onAddToMessage={onAnnotate}><ArtifactView artifact={artifact} {...contentProps}/></MarkdownAnnotations>;
  return <>
  {artifact.kind==='image'&&<div className="tool-document-bar"><span/>
    <button aria-label={zh?'缩小图片':'Zoom out'} disabled={zoom<=25} onClick={()=>setZoom(v=>v-25)}><Minus size={14}/></button>
    <button onClick={()=>setZoom(100)} aria-label={zh?'重置缩放':'Reset zoom'}>{zoom}%</button>
    <button aria-label={zh?'放大图片':'Zoom in'} disabled={zoom>=300} onClick={()=>setZoom(v=>v+25)}><Plus size={14}/></button>
  </div>}
  <div className="tool-document-scroll">{artifact.kind==='image'?<img className="tool-image" style={{width:zoom+'%',maxWidth:'none'}} src={artifact.src} alt={artifact.name}/>:<ArtifactView artifact={artifact} {...contentProps}/>}</div></>;
}
export function SessionTools({appearance,artifact,contentProps,onEmpty,api,taskId,visible,compact,onAnnotate}:{
  api:WorkspaceApi;taskId:string;artifact?:SessionArtifact;contentProps:ContentProps;appearance:Appearance;
  onEmpty:()=>void;visible:boolean;compact?:boolean;onAnnotate:(feedback:string)=>void;
}){
  const {t}=appearance,zh=contentProps.zh,file=useRef<HTMLInputElement>(null),root=useRef<HTMLDivElement>(null);
  const [tabs,setTabs]=useState<ToolTab[]>([]),[active,setActive]=useState<string|null>(null),[error,setError]=useState('');
  function openArtifact(value:SessionArtifact){
    const id='file:'+(value.path||value.src||value.name);
    const tab={id,name:value.name,artifact:value};
    setTabs(list=>list.some(item=>item.id===id)?list.map(item=>item.id===id?tab:item):[...list,tab]);setActive(id);
  }
  useEffect(()=>{if(artifact)openArtifact(artifact)},[artifact]);
  useEffect(()=>{root.current?.querySelector('[role=tab][aria-selected=true]')?.scrollIntoView({block:'nearest',inline:'nearest'})},[active]);
  function close(id:string){
    const index=tabs.findIndex(tab=>tab.id===id),next=tabs.filter(tab=>tab.id!==id);
    setTabs(next);if(active===id)setActive(next[Math.min(index,next.length-1)]?.id??null);
    if(!next.length)onEmpty();
    else requestAnimationFrame(()=>root.current?.querySelector<HTMLButtonElement>('[role=tab][aria-selected=true]')?.focus());
  }
  function browser(){const id=newId();setTabs(list=>[...list,{id,name:zh?'新标签页':'New tab'}]);setActive(id)}
  const openFile=()=>file.current?.click();
  return <aside className="session-tools" aria-label={t('toolsWorkspace')}>
    <Tabs.Root ref={root} value={active} onValueChange={value=>setActive(value as string|null)} className="tool-tabs-root">
      <div className="session-tool-strip">
        <Tabs.List className="session-tool-tabs" aria-label={t('toolsWorkspace')}>
          {tabs.map(tab=><div className="tool-tab" key={tab.id} data-active={active===tab.id}>
            <Tabs.Tab value={tab.id} title={tab.name} onKeyDown={e=>{if(e.key==='Delete'){e.preventDefault();close(tab.id)}}}>{(!tab.artifact||tab.artifact.kind==='browser')?<Globe size={15}/>:tab.artifact.kind==='image'?<ImageIcon size={15}/>:<FileText size={15}/>}<span>{tab.name}</span></Tabs.Tab>
            <button className="tool-tab-close" type="button" tabIndex={active===tab.id?0:-1} aria-label={(zh?'关闭 ':'Close ')+tab.name} onClick={()=>close(tab.id)}><X size={13}/></button>
          </div>)}
        </Tabs.List>
        <Menu.Root><Menu.Trigger className="tool-add" aria-label={zh?'新建工具标签':'New tool tab'}><Plus size={16}/></Menu.Trigger>
          <Menu.Portal container={document.querySelector('.workspace-app')}><Menu.Positioner className="base-positioner" align="end" sideOffset={6}><Menu.Popup className="agent-picker-menu base-popup tool-add-menu">
            <Menu.Item nativeButton render={<button type="button"/>} onClick={browser}><Globe size={16}/>{zh?'新建浏览器标签':'New browser tab'}</Menu.Item>
            <Menu.Item nativeButton render={<button type="button"/>} onClick={openFile}><FolderOpen size={16}/>{t('toolsOpenFile')}</Menu.Item>
          </Menu.Popup></Menu.Positioner></Menu.Portal>
        </Menu.Root>
      </div>
      {tabs.map(tab=><Tabs.Panel key={tab.id} value={tab.id} keepMounted className="tool-panel">{tab.artifact&&tab.artifact.kind!=='browser'?<DocumentPanel artifact={tab.artifact} contentProps={contentProps} active={visible&&active===tab.id} compact={compact} onAnnotate={onAnnotate}/>:<SessionBrowser api={api} taskId={taskId} initialUrl={tab.artifact?.src} appearance={appearance} onTitle={name=>setTabs(list=>list.map(item=>item.id===tab.id&&item.name!==name?{...item,name}:item))}/>}</Tabs.Panel>)}
      {!tabs.length&&<div className="tool-empty tool-start"><button onClick={browser}><Globe size={18}/>{zh?'新建浏览器标签':'New browser tab'}</button><button onClick={openFile}><FolderOpen size={18}/>{t('toolsOpenFile')}</button></div>}
    </Tabs.Root>
    <input ref={file} type="file" accept=".pdf,.md,.markdown,.txt,.json,.js,.ts,.tsx,.css,.html,image/*" hidden onChange={async e=>{
      const f=e.currentTarget.files?.[0];e.currentTarget.value='';if(!f)return;
      try{setError('');if(f.type.startsWith('image/')||f.type==='application/pdf'){const src=await new Promise<string>((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=()=>reject(reader.error);reader.readAsDataURL(f)});openArtifact({kind:f.type==='application/pdf'?'pdf':'image',name:f.name,src})}else openArtifact({kind:/\.(md|markdown)$/i.test(f.name)?'markdown':'file',name:f.name,text:await f.text()})}catch(e){setError(String(e))}
    }}/>{error&&<p role="alert" className="tool-error">{error}</p>}
  </aside>;
}
