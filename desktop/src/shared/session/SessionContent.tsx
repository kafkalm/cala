import {NativeAgents,type SubagentViewOptions} from './NativeAgents';
import {speedLabel} from '../topics/ModelSpeed';
import {windowLabel} from '../settings/modelChoices';
import {WorkingTime} from '../WorkingTime';
import { clickMatches, shortcutLabel, useShortcuts } from '../shortcuts';
import {flushSync} from 'react-dom';
import {workspaceError} from '../../api/workspace';
import {missingFile} from './filePanels';
import {preserveReadingPosition} from '../../ui/readingPosition';
import {currentLocale,uiText} from '../../i18n';
import {duration} from '../../i18n/format';
import {AgentIcon,agentNames,effortLabel,permissionLabel} from '../topics/AgentPicker';
import {highlightCode} from './codeHighlight';
import {copyCode,RichCodeBlock} from './RichCodeBlock';
import {copyText} from './SessionFiles';
import React,{useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {fileLink,isPicture,linkChatPaths,renderFileLinks} from './fileLinks';
import {copyAnswer,messageBlocks,type AutomationTitles} from './messageBlocks';
import {revealReply,type ReplyReveal} from './replyReveal';
import {Visualization} from './Visualization';
import {frontmatter} from './frontmatter';
import {Collapsible} from '@base-ui/react/collapsible';
import {ContextMenu} from '@base-ui/react/context-menu';
import {Popover} from '@base-ui/react/popover';
import {Tooltip} from '@base-ui/react/tooltip';
import {marked,Renderer} from 'marked';
import DOMPurify from 'dompurify';
import {ArrowUpRight,CalendarClock,Check,ChevronDown,Copy,Forward,Globe,ExternalLink,FileText,GitFork,LoaderCircle,Maximize2,Terminal,X} from 'lucide-react';
import {activitySummary,type ChatEntry,type FilePatch,type SessionArtifact} from './transcript';
import {SentReferences} from './QuotedReferences';
import type {ForwardReceipt,MessageReference} from './references';
export type FileContent={mime:string;text?:string;src?:string};
export type ContentProps={forkTurn?:(event:number,text:string)=>void;fileExists?:(path:string)=>Promise<boolean>;renderChildren?:(ids:string[])=>React.ReactNode;subagents?:SubagentViewOptions;retryImage?:()=>Promise<void>;readOnlyFiles?:boolean;externalLinks?:boolean;holdToCopy?:boolean;documentPath?:string;open:(artifact:SessionArtifact,onError?:(message:string)=>void)=>void;imageEvent?:number|null;loadFile:(path:string,event?:number)=>Promise<FileContent>;onForward?:(entry:ChatEntry,selectionText?:string,trigger?:HTMLElement)=>void;onOpenReference?:(reference:MessageReference,trigger:HTMLElement)=>void;forwardReceipt?:ForwardReceipt;onOpenForwardTarget?:(receipt:ForwardReceipt,trigger:HTMLElement)=>void};
const escape=(s:string)=>s.replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));
function LinkActions({link,open,close,keep,leave}:{
  link:HTMLAnchorElement;open:ContentProps['open'];close:()=>void;keep:()=>void;leave:()=>void;
}){
  const {external} = useShortcuts();
  const [copy,setCopy]=useState<'copyLink'|'copied'|'copyFailed'>('copyLink');
  useEffect(()=>{
    if(copy==='copyLink')return;
    const timer=setTimeout(()=>setCopy('copyLink'),1800);
    return()=>clearTimeout(timer);
  },[copy]);
  async function copyUrl(){
    try{await copyText(link.href);setCopy('copied')}catch{setCopy('copyFailed')}
  }
  return <Popover.Root open onOpenChange={visible=>{if(!visible)close()}}>
    <Popover.Portal container={document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner link-actions-positioner" anchor={link} align="start" collisionPadding={10}
        onPointerEnter={keep} onPointerLeave={leave}>
        <Popover.Popup className="agent-picker-menu base-popup link-actions" initialFocus={false} finalFocus={false} aria-label={link.href}>
          <div className="link-url">
            <span>{link.href}</span>
            <button type="button" title={uiText(copy)} aria-label={uiText(copy)} onClick={copyUrl}>
              {copy==='copied'?<Check size={15}/>:copy==='copyFailed'?<X size={15}/>:<Copy size={15}/>}
            </button>
          </div>
          <button type="button" onClick={()=>{close();open({kind:'browser',name:link.host,src:link.href})}}>
            <Globe size={15}/>{uiText('calaBrowser')}<kbd>{uiText('click')}</kbd>
          </button>
          <button type="button" onClick={()=>{window.open(link.href,'_blank','noopener,noreferrer');close()}}>
            <ExternalLink size={15}/>{uiText('systemBrowser')}{external&&<><kbd>{shortcutLabel(external)}</kbd><kbd>{uiText('click')}</kbd></>}
          </button>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

function MarkdownProse({text,reveal,...props}:ContentProps&{text:string;reveal?:boolean}){
  const container=useRef<HTMLDivElement>(null);
  const html=useMemo(()=>{
    const renderer=new Renderer();
    const table=renderer.table.bind(renderer);
    renderer.table=token=>`<div class="message-table" tabindex="0">${table(token)}</div>`;
    renderer.code=({text,lang})=>`<div class="message-code"><div class="message-code-bar"><span title="${escape(lang||'')}">${escape(lang||'')}</span><button type="button" data-copy-code="" data-success="${escape(uiText('copied'))}" data-failure="${escape(uiText('copyFailed'))}" aria-live="polite"><span>${uiText('copy')}</span></button></div><pre tabindex="0"><code>${highlightCode(text,(lang||'').split(/\s/)[0].toLowerCase())}</code></pre></div>`;
    renderer.image=({href,text})=>`<button type="button" class="markdown-image" disabled aria-busy="true" data-image="${escape(href)}" aria-label="${escape(text||uiText('image'))}"><img alt="${escape(text)}" ${/^(https?:|data:image\/|blob:)/.test(href)?`src="${escape(href)}"`:`data-file="${escape(fileLink(href,props.documentPath)?.path||href)}"`}/></button>`;
    renderFileLinks(renderer,props.imageEvent!=null);
    return {__html:DOMPurify.sanitize(marked.parse(text,{async:false,renderer}) as string,{ADD_ATTR:['target']})};
  },[text,props.documentPath,props.imageEvent,currentLocale()]);
  const motion=useRef<ReplyReveal>(undefined);
  useLayoutEffect(()=>{
    if(reveal)motion.current=revealReply(container.current!,motion.current);
  },[html.__html,reveal]);
  useEffect(()=>{
    const root=container.current,exists=props.fileExists;
    if(!root||!exists||props.imageEvent===null)return;
    const settled=motion.current?.settled;
    if(!settled)return linkChatPaths(root,exists);
    let active=true,cleanup:(()=>void)|undefined;
    settled.then(()=>{
      if(!active)return;
      // A single file path may have arrived in several animated batches.
      root.normalize();
      cleanup=linkChatPaths(root,exists);
    });
    return()=>{active=false;cleanup?.()};
  },[html,props.fileExists,props.imageEvent]);
  const hasSessionBrowser='calaBrowser' in window&&!props.externalLinks;
  const [anchor,setAnchor]=useState<HTMLAnchorElement|null>(null);
  const timer=useRef<number>(undefined);
  const keep=()=>window.clearTimeout(timer.current);
  const close=()=>{keep();setAnchor(null)};
  const leave=()=>{keep();timer.current=window.setTimeout(close,180)};
  const interactive=(link:HTMLAnchorElement)=>hasSessionBrowser&&/^https?:\/\//i.test(link.getAttribute('href')!);
  useEffect(()=>{setAnchor(null);return keep},[html]);
  useEffect(()=>{
    let active=true;
    for(const img of container.current?.querySelectorAll<HTMLImageElement>('.markdown-image img')||[]){
      const button=img.closest('button')!;
      const path=img.dataset.file;
      // Wait for the complete reply so split local links only fetch once.
      if(path && props.imageEvent===null)continue;
      const source=path ? props.loadFile(path,props.imageEvent??undefined) : Promise.resolve(null);
      void source.then(file=>{
        if(!active)return;
        if(file?.src)img.src=file.src;
        return img.decode();
      }).then(()=>{
        if(!active)return;
        button.removeAttribute('aria-busy');
        button.disabled=false;
      }).catch(()=>{
        if(!active)return;
        button.removeAttribute('aria-busy');
        if (path) {
          button.disabled=false;
          button.dataset.path=path;
        }
        button.textContent=uiText('imageUnavailable');
      });
    }
    return()=>{active=false};
  },[html,props.loadFile,props.imageEvent]);
  return <><div ref={container} className="chat-markdown tool-markdown"
    onPointerOver={e=>{
      const link=(e.target as Element).closest<HTMLAnchorElement>('a[href]');
      if(!link||e.pointerType!=='mouse'||e.buttons)return;
      keep();
      if(link===anchor)return;
      if(interactive(link))timer.current=window.setTimeout(()=>setAnchor(link),240);
      else setAnchor(link);
    }}
    onPointerOut={e=>{if((e.target as Element).closest('a[href]'))leave()}}
    onFocus={e=>{keep();setAnchor(e.target.closest('a[href]:focus-visible'))}}
    onBlur={close}
    onClick={e=>{
    close();
    const target=e.target as HTMLElement,copy=target.closest<HTMLButtonElement>('.message-code-bar button[data-copy-code]');
    if(copy){void copyCode(copy,copy.closest('.message-code')?.querySelector('code')?.textContent||'');return}
    const image=target.closest<HTMLElement>('[data-image]');if(image){const img=image.querySelector('img');props.open({kind:'image',imageEvent:props.imageEvent??undefined,name:img?.dataset.file?.split('/').at(-1)||img?.alt||uiText('image'),src:img?.getAttribute('src')||undefined,path:img?.dataset.file||image.dataset.path});return}
    const link=target.closest<HTMLAnchorElement>('a[href]');
    if(!link)return;
    const href=link.getAttribute('href')!;
    if(/^https?:\/\//i.test(href)){
      if(hasSessionBrowser){
        e.preventDefault();
        if(clickMatches('external',e))window.open(link.href,'_blank','noopener,noreferrer');
        else props.open({kind:'browser',name:link.host,src:link.href});
      }
      return;
    }
    const file=fileLink(href,props.documentPath);
    if(file){e.preventDefault();props.open({kind:'file',...file,imageEvent:props.imageEvent??undefined})}
  }} dangerouslySetInnerHTML={html}/>
  {anchor&&interactive(anchor)?<LinkActions key={anchor.href} link={anchor} open={props.open} close={close} keep={keep} leave={leave}/>:anchor&&<Tooltip.Root open disableHoverablePopup onOpenChange={open=>{if(!open)setAnchor(null)}}>
    <Tooltip.Portal container={document.querySelector('.workspace-app')}>
      <Tooltip.Positioner className="base-positioner link-positioner" anchor={anchor} align="start" sideOffset={7} collisionPadding={10}>
        <Tooltip.Popup className="base-popup link-address">{anchor.getAttribute('href')}</Tooltip.Popup>
      </Tooltip.Positioner>
    </Tooltip.Portal>
  </Tooltip.Root>}</>;
}
export function Markdown({text,assistant,reveal,automationTitles,...props}:ContentProps&{text:string;assistant?:boolean;reveal?:boolean;automationTitles?:AutomationTitles}){
 const blocks=useMemo(()=>messageBlocks(text,assistant,automationTitles),[text,assistant,automationTitles,currentLocale()]);
 return <div className="markdown-content">{blocks.map((block,i)=>{
   if(block.type==='automation')return <div key={i} className="session-receipt automation-receipt"><CalendarClock size={16}/><span>{block.title}</span></div>;
   if(block.type==='visual')return <Visualization key={i+('path' in block?block.path:'')} block={block} loadFile={props.loadFile}/>;
   if(block.type==='code')return <RichCodeBlock key={i} source={block.text} language={block.language} {...props}/>;
   return <MarkdownProse key={i} text={block.text} reveal={reveal} {...props}/>;
 })}</div>
}
function FileRow({path,patches,full}:{path:string;patches:string[];full:boolean}){
  const [expanded,setExpanded]=useState(full);
  const counts=useMemo(()=>{
    let added=0,removed=0;
    for(const patch of patches){
      const start=patch.search(/^@@ /m);
      for(const line of patch.slice(Math.max(0,start)).split('\n')){
        if(line.startsWith('+'))added++;
        if(line.startsWith('-'))removed++;
      }
    }
    return {added,removed};
  },[patches]);
  return <details className="diff-file" open={expanded} onToggle={e=>setExpanded(e.currentTarget.open)}>
    <summary>
      <ChevronDown size={13}/><FileText size={14}/><span title={path}><bdi>{path}</bdi></span>
      {patches.some(Boolean)&&<><span className="diff-add-count">+{counts.added}</span><span className="diff-remove-count">−{counts.removed}</span></>}
    </summary>
    {expanded&&patches.map((text,i)=>text?<Patch key={i} text={text}/>:<div key={i} className="diff-unavailable">{uiText('noPatchSuppliedByThisEvent')}</div>)}
  </details>;
}

export function DiffView({files,full=false,open}: {files:FilePatch[];full?:boolean;open?:(a:SessionArtifact)=>void;}){
  const paths=useMemo(()=>{
    const result=new Map<string,string[]>();
    for(const {path,diff} of files){
      const patches=result.get(path);
      if(patches)patches.push(diff);
      else result.set(path,[diff]);
    }
    return result;
  },[files]);
  if(!paths.size)return null;
  return <div className={'session-diffs'+(full?' full-diff':'')}>
    <div className="diff-summary">
      <span>{uiText('changes')} · {paths.size} {uiText(paths.size===1?'fileUnit':'filesUnit')}</span>
      {open&&<button title={uiText('expandDiff')} aria-label={uiText('expandDiff')} onClick={()=>open({kind:'diff',name:uiText('changes'),files})}><Maximize2 size={14}/></button>}
    </div>
    <div className="diff-rows">{Array.from(paths,([path,patches])=><FileRow key={path} path={path} patches={patches} full={full}/>)}</div>
  </div>;
}
function Patch({text}:{text:string}){let old=0,next=0,inHunk=false;return <pre className="session-patch"><code>{text.replace(/\n$/,'').split('\n').map((line,i)=>{
  const hunk=line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)/);if(hunk){inHunk=true;old=+hunk[1];next=+hunk[2]}
  const meta=!inHunk||Boolean(hunk)||line.startsWith('\\'),kind=meta?'meta':line.startsWith('+')?'add':line.startsWith('-')?'remove':'context';
  const left=!meta&&kind!=='add'?old++:'',right=!meta&&kind!=='remove'?next++:'';
  return <span className="patch-line" data-kind={kind} key={i}><i>{left||''}</i><i>{right||''}</i><span>{line||' '}</span></span>
})}</code></pre>}
function GeneratedImage({entry,loadFile,open,retryImage}:ContentProps&{entry:ChatEntry}){
  const [file,setFile]=useState<string>();
  const [ready,setReady]=useState(false);
  const [failed,setFailed]=useState(false);
  const [attempt,reload]=useState(0);
  const [retrying,setRetrying]=useState(false);
  const [error,setError]=useState('');
  const src=entry.src||file;
  const running=entry.status==='running';
  const missing=!running&&!entry.src&&!entry.path;
  const stopped=entry.status==='interrupted';
  const unavailable=failed||missing||entry.status==='failed'||stopped;
  useEffect(()=>{
    if(running||entry.src||!entry.path)return;
    let active=true;
    loadFile(entry.path).then(f=>{if(active){setFile(f.src);setFailed(!f.src)}})
      .catch(()=>{if(active)setFailed(true)});
    return()=>{active=false};
  },[running,entry.src,entry.path,loadFile,attempt]);
  async function retry(){
    if(failed){setFailed(false);setFile(undefined);reload(n=>n+1);return}
    setRetrying(true);setError('');
    try{await retryImage?.()}catch(e){setError(String(e));setRetrying(false)}
  }
  const since=Date.parse(entry.sentAt||'');
  return <figure className="session-image generated-image" data-state={unavailable?'error':ready?'ready':'loading'}>
    {!unavailable&&src&&!running&&<button type="button" disabled={!ready}
      onClick={()=>open({kind:'image',name:entry.title||uiText('image'),src,path:entry.path})}>
      <img key={attempt} src={src} alt={entry.title} onLoad={()=>setReady(true)} onError={()=>setFailed(true)}/>
    </button>}
    {(!ready||unavailable)&&<div className="generation-footer">
      <div role="status">{uiText(stopped?'interrupted':failed?'imageUnavailable':unavailable?'imageGenerationFailed':'generatingImage')}</div>
      {!unavailable&&Number.isFinite(since)&&<WorkingTime clock since={since}/>}
      {!unavailable&&<div className="generation-track" role="progressbar" aria-label={uiText('generatingImage')}/>}
      {unavailable&&(failed||retryImage)&&<button type="button" disabled={retrying} onClick={retry}>
        {retrying?<LoaderCircle size={16} className="status-spin"/>:uiText(failed?'retry':'regenerateImage')}
      </button>}
      {error&&<span role="alert">{error}</span>}
    </div>}
  </figure>
}
function FileEntry({entry,open}:{entry:ChatEntry;open:ContentProps['open']}){
  const name=entry.title||entry.path||uiText('fileLabel');
  return <button className="session-file" onClick={()=>open({kind:'file',name,path:entry.path,text:entry.text||undefined})}>
    <FileText size={16}/><span>{name}</span><Maximize2 size={14}/>
  </button>;
}
function ImageContent({entry,...props}:ContentProps&{entry:ChatEntry}){
  const [src,setSrc]=useState(entry.src),[ready,setReady]=useState(false),[error,setError]=useState('');
  useEffect(()=>{
    setSrc(entry.src);setReady(false);setError('');
    if(entry.src)return;
    if(!entry.path){setError(uiText('imageUnavailable'));return}
    let active=true;
    props.loadFile(entry.path).then(file=>{
      if(!active)return;
      if(file.src)setSrc(file.src);
      else setError(uiText('imageUnavailable'));
    }).catch(e=>{if(active)setError(workspaceError(e))});
    return()=>{active=false};
  },[entry.src,entry.path,props.loadFile]);
  if(missingFile(error))return <FileEntry entry={entry} open={props.open}/>;
  const name=entry.title||entry.path||uiText('image');
  return <figure className="session-image">{error?<p role="alert">{error}</p>:
    <button type="button" aria-label={name} disabled={!ready} aria-busy={!ready}
      onClick={()=>props.open({kind:'image',name,src,path:entry.path})}>
      {src&&<img src={src} alt={entry.text||name} onLoad={()=>setReady(true)} onError={()=>setError(uiText('imageUnavailable'))}/>}
    </button>}
  </figure>
}
function AttachmentImage({path,name,loadFile,open}:Pick<ContentProps,'loadFile'|'open'>&{path:string;name:string}){
  const button=useRef<HTMLButtonElement>(null);
  const [src,setSrc]=useState<string>();
  const [ready,setReady]=useState(false);
  const [failed,setFailed]=useState(false);
  useEffect(()=>{
    const node=button.current;
    if(!node)return;
    let active=true;
    const observer=new IntersectionObserver(([entry])=>{
      if(!entry.isIntersecting)return;
      observer.disconnect();
      loadFile(path).then(file=>{
        if(active&&file.src&&file.mime.startsWith('image/'))setSrc(file.src);
        else if(active)setFailed(true);
      }).catch(()=>{if(active)setFailed(true)});
    },{rootMargin:'200px'});
    observer.observe(node);
    return()=>{active=false;observer.disconnect()};
  },[path,loadFile]);
  if(failed)return <span title={path}>{name} · {uiText('imageUnavailable')}</span>;
  return <button ref={button} type="button" title={name} aria-label={name} disabled={!ready} aria-busy={!ready}
    onClick={()=>open({kind:'image',name,path,src})}>
    {src&&<img src={src} alt={name} onLoad={()=>setReady(true)} onError={()=>setFailed(true)}/>}
  </button>;
}
function ConfigurationChange({change}:{change:NonNullable<ChatEntry['change']>}){
  const {from,to}=change;
  const permission=from.permission_mode!==to.permission_mode;
  const label=(value:typeof from)=>[
    agentNames[value.agent]||value.agent,
    value.model&&value.model!=='default'?value.model:uiText('defaultModel'),
    value.reasoning_effort?effortLabel(value.reasoning_effort):uiText('automaticEffort'),
    from.service_tier!==to.service_tier&&speedLabel(value.service_tier),
    (from.context_window??null)!==(to.context_window??null)&&(value.context_window?windowLabel(value.context_window):'Auto'),
    permission&&(value.permission_mode?permissionLabel(value.permission_mode):uiText('default')),
  ].filter(Boolean).join(' · ');
  const before=label(from),after=label(to);
  if(before===after)return null;
  return <div className="session-change"><bdi>{before}</bdi> <span>→ <bdi>{after}</bdi></span></div>;
}

function activityLabel(entry:ChatEntry){
  if(entry.kind!=='diff')return entry.title||uiText('toolCall');
  const files=entry.files||[];
  return uiText('changes')+' · '+(files.length===1?files[0].path.split('/').at(-1):files.length+' '+uiText('filesUnit'));
}
function ActivityStep({entry,working=false}:{entry:ChatEntry;working?:boolean}){
  if(entry.kind==='diff')return <details className="activity-step" data-event-entry={entry.id} data-source-event={entry.sourceEvent}>
    <summary><FileText size={14}/><span>{activityLabel(entry)}</span><ChevronDown size={14}/></summary>
    <DiffView files={entry.files||[]}/>
  </details>;
  const running=entry.status==='running',failed=entry.status==='failed'||entry.status==='interrupted';
  const Status=running?(working?LoaderCircle:Terminal):failed?X:Check;
  const label=<><Status size={14} className={running&&working?'status-spin':undefined}/><span>{activityLabel(entry)}</span></>;
  if(!entry.text&&!entry.command)return <div className="activity-step" data-failed={failed||undefined}><div>{label}</div></div>;
  return <details className="activity-step" data-event-entry={entry.id} data-source-event={entry.sourceEvent}
    data-failed={failed||undefined} data-live={running&&working||undefined}>
    <summary>{label}<ChevronDown size={14}/></summary>
    <pre>{entry.command}{entry.command&&entry.text?'\n':''}{entry.text}</pre>
  </details>;
}
function ActivityGroup({entries,working}:{entries:ChatEntry[];working:boolean}){
  const active=working&&entries.findLast(e=>e.status==='running');
  const since=working?entries.at(-1)?.workingSince:undefined;
  const latest=active||entries.at(-1)!;
  const summary=!active&&latest.status==='completed'&&activitySummary(entries);
  return <details className="chat-activity activity-group">
    <summary>
      {active&&<LoaderCircle size={14} className="status-spin"/>}
      <span>{summary||activityLabel(latest)}</span>
      {latest.interruptedMs!==undefined&&<small>{latest.interruptedMs<1000?'<'+duration(1000):duration(latest.interruptedMs)}</small>}
      {!summary&&entries.length>1&&<small>{uiText('sessionSteps',{count:entries.length})}</small>}
      {since!==undefined&&<small><WorkingTime since={since}/></small>}
      <ChevronDown size={14}/>
    </summary>
    <div className="activity-timeline">{entries.map(e=><ActivityStep key={e.id} entry={e} working={working}/>)}</div>
  </details>;
}
export function SessionReceipt({entry,live=false}:{entry:ChatEntry;live?:boolean}){
  const label=entry.status==='unavailable'?uiText('requestClosed'):
    entry.status==='declined'?uiText('declined'):
    entry.status==='cancelled'?uiText('cancelled'):
    entry.status==='allowed'?uiText('allowed'):uiText('answered');
  const Icon=entry.status==='declined'||entry.status==='cancelled'||entry.status==='unavailable'?X:Check;
  return <div className="session-receipt" data-status={entry.status} role={live?'status':undefined} tabIndex={-1}>
    <Icon size={14}/><span>{label}{entry.text&&<small>{entry.text}</small>}</span>
  </div>;
}

function BrowserEntry({entry,open,externalLinks}:{externalLinks?:boolean;entry:ChatEntry;open:ContentProps['open']}){
  const name=entry.title||entry.text;
  const label=<><Globe size={16}/><span>{name}</span></>;
  if(externalLinks||!('calaBrowser' in window))return /^https?:\/\//i.test(entry.text)
    ?<a className="session-file" href={entry.text} target="_blank" rel="noreferrer">{label}<ExternalLink size={14}/></a>
    :<span className="session-file">{label}</span>;
  return <button className="session-file" onClick={()=>open({kind:'browser',name,src:entry.text})}>{label}<Maximize2 size={14}/></button>;
}

function TurnExecution({execution,children,earlierBefore,loadEarlier,...props}:ContentProps&{earlierBefore?:number;loadEarlier?:()=>void;execution:NonNullable<ChatEntry['execution']>;children:React.ReactNode}){
  const {workedMs,startedAt,finishedAt,steps}=execution;
  const [open,setOpen]=useState(false);
  useEffect(()=>{
    if(open&&workedMs===undefined&&earlierBefore!=null)loadEarlier?.();
  },[open,workedMs,earlierBefore,loadEarlier]);
  const label=workedMs===undefined?uiText('sessionActivity'):uiText('workedFor',{duration:workedMs<1000?'<'+duration(1000):duration(workedMs)});
  const clock=(at:string)=><time dateTime={at}>{new Date(at).toLocaleTimeString(currentLocale())}</time>;
  return <Collapsible.Root className="turn-execution" onOpenChange={setOpen}>
    <div className="chat-author">
      {children}
      <Collapsible.Trigger className="chat-duration" aria-label={workedMs===undefined?label:label+' · '+uiText('sessionActivity')}>
        {label}<ChevronDown size={14}/>
      </Collapsible.Trigger>
    </div>
    <Collapsible.Panel className="turn-process">
      {startedAt&&finishedAt&&<div className="turn-times">{uiText('start')} {clock(startedAt)}<span>→</span>{uiText('boardDone')} {clock(finishedAt)}</div>}
      {steps.map(step=>{
        if(step.kind==='activity'||step.kind==='diff')return <ActivityStep key={step.id} entry={step}/>;
        if(step.kind==='assistant')return <div key={step.id} className="turn-progress"><Markdown assistant automationTitles={step.automationTitles} imageEvent={step.imageEvent} text={step.text} {...props}/></div>;
        if(step.kind==='receipt')return <SessionReceipt key={step.id} entry={step}/>;
        const title=step.kind==='plan'?step.steps?.map(item=>item.step).join(' · '):
          step.title||step.text;
        return title?<div key={step.id} className="turn-artifact"><FileText size={14}/>{title}</div>:null;
      })}
    </Collapsible.Panel>
  </Collapsible.Root>;
}

// Limit incremental rendering to the live reply. History and non-append corrections appear immediately.
const graphemes=new Intl.Segmenter(undefined,{granularity:'grapheme'});
function useReplyText(text:string,live:boolean){
  const [shown,setShown]=useState(()=>live?'':text);
  const animate=live&&shown!==text&&text.startsWith(shown)&&!matchMedia('(prefers-reduced-motion: reduce)').matches;
  useLayoutEffect(()=>{
    if(!animate){
      if(shown!==text)setShown(text);
      return;
    }
    const suffix=text.slice(shown.length);
    const parts=graphemes.segment(suffix);
    const start=performance.now();
    const duration=Math.min(180,suffix.length*16);
    let frame=0,last=0;
    function reveal(now:number){
      const progress=Math.min(1,Math.max(0,now-start)/duration);
      if(progress===1){setShown(text);return}
      if(now-last>=30){
        const part=parts.containing(Math.floor(suffix.length*progress))!;
        setShown(shown+suffix.slice(0,part.index+part.segment.length));
        last=now;
      }
      frame=requestAnimationFrame(reveal);
    }
    frame=requestAnimationFrame(reveal);
    return()=>cancelAnimationFrame(frame);
  },[text,live]);
  return animate?shown:text;
}

function ChatMessage({entry,children,live, ...props}:ContentProps&{entry:ChatEntry;children:React.ReactNode;live:boolean}){
  const {text,sentAt,completionEvent}=entry;
  const user=entry.kind==='user';
  const [animate]=useState(!user&&live);
  const body=useReplyText(text,animate);
  const {holdToCopy}=props;
  const longPress=user&&holdToCopy;
  const [state,setState]=useState<'copy'|'pending'|'copied'|'copyFailed'>('copy');
  const locale=currentLocale();
  const time=useMemo(()=>{
    if(!sentAt)return;
    const date=new Date(sentAt),now=new Date();
    const earlier=date.toDateString()!==now.toDateString();
    const stamp=date.toLocaleString(locale,{
      year:date.getFullYear()!==now.getFullYear()?'numeric':undefined,
      month:earlier?'short':undefined,day:earlier?'numeric':undefined,hour:'numeric',minute:'2-digit',
    });
    return <time dateTime={sentAt} title={date.toLocaleString(locale)}>{stamp}</time>;
  },[sentAt,locale]);
  useEffect(()=>{
    if(state!=='copied'&&state!=='copyFailed')return;
    const timer=setTimeout(()=>setState('copy'),2000);
    return ()=>clearTimeout(timer);
  },[state]);
  const label=uiText(state==='pending'?'copy':state==='copyFailed'?'copyFailedRetry':state);
  const Icon=state==='pending'?LoaderCircle:state==='copied'?Check:Copy;
  async function copy(){
    if(state==='pending')return;
    setState('pending');
    try{await copyText(user?text:copyAnswer(text,entry.automationTitles));setState('copied')}catch{setState('copyFailed')}
  }
  const canForward=Boolean(props.onForward&&(text.trim()||entry.references?.length));
  const receipt=props.forwardReceipt?.entryId===entry.id?props.forwardReceipt:undefined;
  const receiptText=receipt&&uiText(
    receipt.mode==='queued'?'queuedTo':receipt.mode==='draft'?'draftedTo':receipt.mode==='created'?'forwardCreated':'forwardedTo',
    {target:receipt.targetTitle},
  );
  const message=<article tabIndex={user&&!holdToCopy?-1:undefined}
    data-chat-entry-id={entry.id}
    data-pictures-only={!text&&!entry.references?.length&&entry.attachments?.every(file=>isPicture(file.name))||undefined}
    className={'chat-message chat-'+entry.kind} data-long-press={longPress||undefined}>
    {children}
    {entry.scheduleName&&<div className="schedule-source"><CalendarClock size={14}/>{entry.scheduleName}</div>}
    {entry.references?.length?<SentReferences references={entry.references} onOpenReference={props.onOpenReference}/>:null}
    {body&&<Markdown assistant={!user} automationTitles={entry.automationTitles} reveal={animate} imageEvent={body===text?entry.imageEvent:null} text={body} {...props}/>}
    {entry.attachments?.some(file=>!isPicture(file.name))&&<div className="chat-attachments">{entry.attachments.filter(file=>!isPicture(file.name)).map(({path,name},index)=>
      <span key={index} title={path}><FileText size={14}/>{name}</span>
    )}</div>}
    {!entry.pendingReply&&body===text&&(time||text||entry.references?.length)&&<div className="message-actions" data-state={state} data-receipt={receipt?receipt.mode:undefined}>
      {text&&!longPress&&<button type="button" title={label} aria-label={label} aria-busy={state==='pending'} onClick={copy}>
        <Icon size={user?14:17} className={state==='pending'?'status-spin':undefined}/>
      </button>}
      {completionEvent!=null&&props.forkTurn&&<button type="button" title={uiText('forkSession')} aria-label={uiText('forkSession')}
        onClick={()=>props.forkTurn?.(completionEvent,text)}>
        <GitFork size={17}/>
      </button>}
      {canForward&&!longPress&&<button type="button" className="message-forward-btn" title={uiText('forward')} aria-label={uiText('forward')}
        onClick={e=>props.onForward?.(entry,undefined,e.currentTarget)}>
        <Forward size={user?14:17}/>
      </button>}
      {receipt&&<span className="forward-receipt-pill" role="status">
        <Check size={13} aria-hidden="true"/>
        <span>{receiptText}</span>
        {props.onOpenForwardTarget&&<button type="button" className="forward-receipt-go" onClick={e=>props.onOpenForwardTarget?.(receipt,e.currentTarget)}>
          {uiText('goToTarget')}<ArrowUpRight size={12} aria-hidden="true"/>
        </button>}
      </span>}
      {state==='copyFailed'?<span role="alert">{uiText('copyFailed')}</span>:
        longPress&&state!=='copy'?<span role="status">{state==='pending'?<LoaderCircle size={13} className="status-spin"/>:label}</span>:time}
    </div>}
  </article>;
  if(!longPress||(!text&&!canForward))return message;
  return <ContextMenu.Root>
    <ContextMenu.Trigger render={message}/>
    <ContextMenu.Portal container={document.querySelector('.workspace-app')}>
      <ContextMenu.Positioner className="base-positioner">
        <ContextMenu.Popup className="base-popup agent-picker-menu message-menu">
          {text&&<ContextMenu.Item nativeButton render={<button type="button"/>} onClick={copy}>
            <Copy size={16}/>{uiText('copy')}
          </ContextMenu.Item>}
          {canForward&&<ContextMenu.Item nativeButton render={<button type="button"/>} onClick={e=>props.onForward?.(entry,undefined,e.currentTarget)}>
            <Forward size={16}/>{uiText('forward')}
          </ContextMenu.Item>}
        </ContextMenu.Popup>
      </ContextMenu.Positioner>
    </ContextMenu.Portal>
  </ContextMenu.Root>;
}

export const SessionTranscript = React.memo(function SessionTranscript({entries,working=false,agent,anchor,firstRenderedGroup,earlierBefore,loadEarlier,...props}:ContentProps&{entries:ChatEntry[];working?:boolean;agent:string;anchor?:string;firstRenderedGroup?:string;earlierBefore?:number;loadEarlier?:()=>void}){
  const [visible,setVisible]=useState(40),sentinel=useRef<HTMLDivElement>(null);
  const seen=useRef<number>(0);
  useLayoutEffect(()=>{
    for(const row of entries)seen.current=Math.max(seen.current,row.sourceEvent??0);
  },[entries]);
  const author=(agent:string)=><><AgentIcon agent={agent} size={16}/>{agent==='claude'?'Claude Code':agentNames[agent]||agent}</>;
  const lastUser=entries.findLast(e=>e.kind==='user');
  const groups:(ChatEntry|ChatEntry[])[]=[];
  for(const entry of entries){
    const last=groups.at(-1);
    if(entry.kind==='activity'||entry.kind==='diff'){
      if(Array.isArray(last))last.push(entry);
      else groups.push([entry]);
    }else groups.push(entry);
  }
  const anchorIndex=anchor?groups.findIndex(g=>(Array.isArray(g)?g[0]:g).id===anchor):-1;
  const firstIndex=firstRenderedGroup?groups.findIndex(g=>(Array.isArray(g)?g[0]:g).id===firstRenderedGroup):-1;
  // Leave context above a jump so it doesn't immediately trigger another page.
  const count=Math.max(visible,anchorIndex<0?0:groups.length-anchorIndex+8,firstIndex<0?0:groups.length-firstIndex);
  const moreLocal=groups.length>count;
  useEffect(()=>{
    const node=sentinel.current;
    const scroller=node?.closest<HTMLElement>('.session-scroll');
    if(!node||!scroller)return;
    const observer=new IntersectionObserver(records=>{
      if(!records.some(e=>e.isIntersecting))return;
      if(!moreLocal){
        loadEarlier?.();
        return;
      }
      preserveReadingPosition(scroller,()=>flushSync(()=>setVisible(count+40)));
    },{root:scroller,rootMargin:'240px 0px 0px'});
    observer.observe(node);
    return ()=>observer.disconnect();
  },[count,moreLocal,earlierBefore,loadEarlier]);
  return <>{(moreLocal||earlierBefore!=null)&&<div ref={sentinel} aria-hidden="true" style={{position:'absolute',width:1,height:1}}/>}{groups.slice(-count).map(entry=><div className="session-entry-anchor" style={{display:'contents'}} data-reading-event={(Array.isArray(entry)?entry[0]:entry).sourceEvent} data-reading-id={(Array.isArray(entry)?entry[0]:entry).id} key={(Array.isArray(entry)?entry[0]:entry).id}>{Array.isArray(entry)?<ActivityGroup key={entry[0].id} entries={entry} working={working}/>:entry.kind==='context'?<div className="session-change">{entry.text}</div>:entry.kind==='change'?<ConfigurationChange change={entry.change!}/>:entry.kind==='plan'?<div className="session-plan" key={entry.id}><div>{entry.steps?.filter(s=>s.status==='completed').length} / {entry.steps?.length}</div><ol>{entry.steps?.map((s,i)=><li data-status={s.status} key={i}>{s.status==='completed'?<Check size={14}/>:working&&s.status==='in_progress'?<LoaderCircle className="status-spin" size={14}/>:<span className="plan-dot"/>}{s.step}</li>)}</ol></div>:entry.kind==='subagents'?<NativeAgents entryId={entry.id} rows={entry.subagents!} settled={entry.subagentsSettled} working={working} options={props.subagents} renderMarkdown={(text)=><Markdown assistant text={text} {...props}/>}/>:entry.kind==='children'?props.renderChildren?.(entry.children!):entry.kind==='image'?entry.generated?<GeneratedImage key={entry.id} entry={entry} {...props} retryImage={(entry.sourceEvent??0)>(lastUser?.sourceEvent??0)?props.retryImage:undefined}/>:<ImageContent key={entry.id} entry={entry} {...props}/>:entry.kind==='browser'?<BrowserEntry externalLinks={props.externalLinks} entry={entry} open={props.open}/>:entry.kind==='file'?<FileEntry key={entry.id} entry={entry} open={props.open}/>:entry.kind==='receipt'?<SessionReceipt key={entry.id} entry={entry}/>:<>
    {entry.attachments?.some(file=>isPicture(file.name))&&<div className="chat-pictures">
      {entry.attachments.filter(file=>isPicture(file.name)).map(({path,name},index)=>
        <AttachmentImage key={path+index} path={path} name={name} loadFile={props.loadFile} open={props.open}/>)}
    </div>}
    <ChatMessage {...props} live={seen.current>0&&(entry.sourceEvent??0)>seen.current} entry={entry} key={entry.id}>
    {entry.kind==='assistant'&&(entry.execution
      ?<TurnExecution execution={entry.execution} earlierBefore={earlierBefore} loadEarlier={loadEarlier} {...props}>{author(entry.agent??agent)}</TurnExecution>
      :<div className="chat-author">{author(entry.agent??agent)}</div>)}
  </ChatMessage>
    {entry.files?.length?<DiffView files={entry.files} open={props.open}/>:null}
  </>}</div>)}</>;
});
function MarkdownFile({text,...props}:ContentProps&{text:string}){
  const header=useMemo(()=>frontmatter(text),[text]);
  return <>
    {header&&<dl className="file-metadata">{header.fields.map(({key,value})=>
      <React.Fragment key={key}><dt>{key}</dt><dd>{value}</dd></React.Fragment>)}</dl>}
    <Markdown text={header?.body??text} {...props}/>
  </>;
}
export function ArtifactView({artifact,...props}:ContentProps&{artifact:SessionArtifact}){
  return artifact.kind==='pdf'?<object className="tool-pdf" data={artifact.src} type="application/pdf" aria-label={artifact.name}><a href={artifact.src} download={artifact.name}>{uiText('downloadPDF')}</a></object>:artifact.kind==='diff'?<DiffView files={artifact.files||[]} full/>:artifact.kind==='image'?<div className="artifact-image"><img src={artifact.src} alt={artifact.name}/><a href={artifact.src} download={artifact.name}>{uiText('downloadOriginal')}</a></div>:artifact.kind==='markdown'?<MarkdownFile text={artifact.text||''} {...props} documentPath={artifact.path}/>:<pre className="tool-source">{artifact.text}</pre>;
}
