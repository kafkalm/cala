import {mobileClient} from '../../api/mobileHost';
import {currentLocale,uiText} from '../../i18n';
import {highlightCode} from './codeHighlight';
import {copyCode,RichCodeBlock} from './RichCodeBlock';
import {copyText} from './SessionFiles';
import React,{useEffect,useMemo,useRef,useState} from 'react';
import {fileLink,localHref} from './fileLinks';
import {frontmatter} from './frontmatter';
import {Tooltip} from '@base-ui/react/tooltip';
import {marked,Renderer} from 'marked';
import DOMPurify from 'dompurify';
import {Check,ChevronDown,Copy,Globe,ExternalLink,FileText,Image as ImageIcon,LoaderCircle,Maximize2,Terminal,X} from 'lucide-react';
import {OpenAIIcon,ClaudeIcon} from '../../ui/AgentBrandIcons';
import type {ChatEntry,FilePatch,SessionArtifact} from './transcript';
export type FileContent={mime:string;text?:string;src?:string};
export type ContentProps={documentPath?:string;open:(artifact:SessionArtifact,onError?:(message:string)=>void)=>void;loadFile:(path:string)=>Promise<FileContent>};
const escape=(s:string)=>s.replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));
function MarkdownProse({text,...props}:ContentProps&{text:string}){
  const container=useRef<HTMLDivElement>(null);
  const html=useMemo(()=>{
    const renderer=new Renderer();
    const link=renderer.link.bind(renderer);
    renderer.link=token=>link({...token,href:localHref(token.href).replace(/^[a-z]:\//i,'/$&')});
    const table=renderer.table.bind(renderer);
    renderer.table=token=>`<div class="message-table" tabindex="0">${table(token)}</div>`;
    renderer.code=({text,lang})=>`<div class="message-code"><div class="message-code-bar"><span title="${escape(lang||'')}">${escape(lang||'')}</span><button type="button" data-copy-code="" data-success="${escape(uiText('copied'))}" data-failure="${escape(uiText('copyFailed'))}" aria-live="polite"><span>${uiText('copy')}</span></button></div><pre tabindex="0"><code>${highlightCode(text,(lang||'').split(/\s/)[0].toLowerCase())}</code></pre></div>`;
    renderer.image=({href,text})=>`<button type="button" class="markdown-image" data-image="${escape(href)}" aria-label="${escape(text||uiText('image'))}"><img alt="${escape(text)}" ${/^(https?:|data:image\/|blob:)/.test(href)?`src="${escape(href)}"`:`data-file="${escape(fileLink(href,props.documentPath)?.path||href)}"`}/></button>`;
    return DOMPurify.sanitize(marked.parse(text,{async:false,renderer}) as string);
  },[text,props.documentPath,currentLocale()]);
  const [anchor,setAnchor]=useState<HTMLAnchorElement|null>(null);
  useEffect(()=>setAnchor(null),[html]);
  useEffect(()=>{let active=true;for(const img of container.current?.querySelectorAll<HTMLImageElement>('img[data-file]')||[]){void props.loadFile(img.dataset.file!).then(file=>{if(active&&file.src)img.src=file.src}).catch(()=>{if(active)img.alt=uiText('imageUnavailable')})}return()=>{active=false}},[html,props.loadFile]);
  return <><div ref={container} className="chat-markdown tool-markdown"
    onPointerOver={e=>{if(e.pointerType==='mouse')setAnchor((e.target as Element).closest('a[href]'))}}
    onPointerOut={()=>setAnchor(null)}
    onFocus={e=>{setAnchor(e.target.closest('a[href]:focus-visible'))}}
    onBlur={()=>setAnchor(null)}
    onClick={e=>{
    setAnchor(null);
    const target=e.target as HTMLElement,copy=target.closest<HTMLButtonElement>('.message-code-bar button[data-copy-code]');
    if(copy){void copyCode(copy,copy.closest('.message-code')?.querySelector('code')?.textContent||'');return}
    const image=target.closest<HTMLElement>('[data-image]');if(image){const img=image.querySelector('img');props.open({kind:'image',name:img?.dataset.file?.split('/').at(-1)||img?.alt||uiText('image'),src:img?.getAttribute('src')||undefined,path:img?.dataset.file});return}
    const link=target.closest<HTMLAnchorElement>('a[href]');
    const file=link&&fileLink(link.getAttribute('href')!,props.documentPath);
    if(file){e.preventDefault();props.open({kind:'file',...file})}
  }} dangerouslySetInnerHTML={{__html:html}}/>
  {anchor&&<Tooltip.Root open disableHoverablePopup onOpenChange={open=>{if(!open)setAnchor(null)}}>
    <Tooltip.Portal container={document.querySelector('.workspace-app')}>
      <Tooltip.Positioner className="base-positioner link-positioner" anchor={anchor} align="start" sideOffset={7} collisionPadding={10}>
        <Tooltip.Popup className="base-popup link-address">{anchor.getAttribute('href')}</Tooltip.Popup>
      </Tooltip.Positioner>
    </Tooltip.Portal>
  </Tooltip.Root>}</>;
}
export function Markdown({text,...props}:ContentProps&{text:string}){
 const blocks=useMemo(()=>{const result:({type:'prose';text:string}|{type:'code';text:string;language:string})[]=[];for(const token of marked.lexer(text)){if(token.type==='code')result.push({type:'code',text:token.text,language:(token.lang||'').split(/\s/)[0].toLowerCase()});else{const last=result.at(-1);if(last?.type==='prose')last.text+=token.raw;else result.push({type:'prose',text:token.raw})}}return result},[text]);
 return <div className="markdown-content">{blocks.map((block,i)=>block.type==='code'?<RichCodeBlock key={i} source={block.text} language={block.language} {...props}/>:<MarkdownProse key={i} text={block.text} {...props}/>)}</div>
}
export function DiffView({files,full=false,open}: {files:FilePatch[];full?:boolean;open?:(a:SessionArtifact)=>void;}){
  const count=(sign:string)=>files.reduce((sum,f)=>sum+f.diff.split(/^@@ [^\n]*\n/m).slice(1).reduce((total,hunk)=>total+hunk.split('\n').filter(line=>line.startsWith(sign)).length,0),0);
  return <div className={'session-diffs'+(full?' full-diff':'')}><div className="diff-summary"><span>{files.length} {uiText(files.length===1?'fileUnit':'filesUnit')}</span><span className="diff-add-count">+{count('+')}</span><span className="diff-remove-count">−{count('-')}</span>{open&&<button title={uiText('expandDiff')} aria-label={uiText('expandDiff')} onClick={()=>open({kind:'diff',name:uiText('changes'),files})}><Maximize2 size={14}/></button>}</div>{files.map((file,index)=><details className="diff-file" key={file.path+'-'+index} open={full||undefined}>
    <summary><ChevronDown size={13}/><FileText size={14}/><span title={file.path}>{file.path}</span></summary>
    {file.diff?<Patch text={file.diff}/>:<div className="diff-unavailable">{uiText('noPatchSuppliedByThisEvent')}</div>}
  </details>)}</div>;
}
function Patch({text}:{text:string}){let old=0,next=0,inHunk=false;return <pre className="session-patch"><code>{text.replace(/\n$/,'').split('\n').map((line,i)=>{
  const hunk=line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)/);if(hunk){inHunk=true;old=+hunk[1];next=+hunk[2]}
  const meta=!inHunk||Boolean(hunk)||line.startsWith('\\'),kind=meta?'meta':line.startsWith('+')?'add':line.startsWith('-')?'remove':'context';
  const left=!meta&&kind!=='add'?old++:'',right=!meta&&kind!=='remove'?next++:'';
  return <span className="patch-line" data-kind={kind} key={i}><i>{left||''}</i><i>{right||''}</i><span>{line||' '}</span></span>
})}</code></pre>}
function ImageContent({entry,...props}:ContentProps&{entry:ChatEntry}){
  const [src,setSrc]=useState(entry.src),[error,setError]=useState('');
  useEffect(()=>{setSrc(entry.src);setError('');if(entry.src||!entry.path)return;let active=true;props.loadFile(entry.path).then(f=>{if(active)setSrc(f.src)}).catch(e=>{if(active)setError(String(e))});return()=>{active=false}},[entry.src,entry.path,props.loadFile]);
  return <figure className="session-image"><button disabled={!src} onClick={()=>props.open({kind:'image',name:entry.title||entry.path||uiText('image'),src,path:entry.path})}>{src?<img src={src} alt={entry.text||entry.title||''} onError={()=>setError(uiText('imageUnavailable'))}/>:<ImageIcon size={24}/>}</button><figcaption><span>{entry.title||entry.path||uiText('image')}</span><Maximize2 size={13}/></figcaption>{error&&<p role="alert">{error}</p>}</figure>
}
function ActivityGroup({entries}:{entries:ChatEntry[];}){
  const active=entries.find(e=>e.status==='running'),failed=entries.some(e=>['failed','interrupted'].includes(e.status||''));
  const [manual,setManual]=useState<boolean>();
  return <details className="chat-activity activity-group" data-failed={failed||undefined} open={manual??Boolean(active||failed)}><summary onClick={e=>{e.preventDefault();setManual(!(manual??Boolean(active||failed)))}}><ChevronDown size={14}/>{active?<LoaderCircle className="status-spin" size={14}/>:<Terminal size={14}/>}<span>{active?.title||uiText('sessionActivity')}</span><small>{entries.length}</small></summary><div className="activity-timeline">{entries.map(e=><details className="activity-step" data-event-entry={e.id} key={e.id} open={e.status==='running'||e.status==='failed'||undefined}><summary>{e.status==='running'?<LoaderCircle className="status-spin" size={14}/>:e.status==='failed'||e.status==='interrupted'?<X size={14}/>:<Check size={14}/>}<span>{e.title|| uiText('toolCall')}</span></summary>{e.text&&<pre>{e.text}</pre>}</details>)}</div></details>;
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

function BrowserEntry({entry,open}:{entry:ChatEntry;open:ContentProps['open']}){
  const name=entry.title||entry.text;
  const label=<><Globe size={16}/><span>{name}</span></>;
  if(mobileClient)return /^https?:\/\//i.test(entry.text)
    ?<a className="session-file" href={entry.text} target="_blank" rel="noreferrer">{label}<ExternalLink size={14}/></a>
    :<span className="session-file">{label}</span>;
  return <button className="session-file" onClick={()=>open({kind:'browser',name,src:entry.text})}>{label}<Maximize2 size={14}/></button>;
}

function MessageActions({text,sentAt}:{text:string;sentAt?:string}){
  const [state,setState]=useState<'copy'|'pending'|'copied'|'copyFailed'>('copy');
  const locale=currentLocale();
  const time=useMemo(()=>{
    if(!sentAt)return;
    const date=new Date(sentAt);
    return <time dateTime={sentAt} title={date.toLocaleString(locale)}>{date.toLocaleTimeString(locale,{hour:'numeric',minute:'2-digit'})}</time>;
  },[sentAt,locale]);
  useEffect(()=>{
    if(state!=='copied'&&state!=='copyFailed')return;
    const timer=setTimeout(()=>setState('copy'),2000);
    return ()=>clearTimeout(timer);
  },[state]);
  const label=uiText(state==='pending'?'copy':state==='copyFailed'?'copyFailedRetry':state);
  const Icon=state==='pending'?LoaderCircle:state==='copied'?Check:Copy;
  return <div className="message-actions" data-state={state}>
    {state==='copyFailed'?<span role="alert">{uiText('copyFailed')}</span>:time}
    {text&&<button type="button" title={label} aria-label={label}
      aria-busy={state==='pending'} onClick={async()=>{
        if(state==='pending')return;
        setState('pending');
        try{await copyText(text);setState('copied')}catch{setState('copyFailed')}
      }}><Icon size={14} className={state==='pending'?'status-spin':undefined}/></button>}
  </div>;
}

export function SessionTranscript({entries,agent,anchor,firstRenderedGroup,...props}:ContentProps&{entries:ChatEntry[];agent:string;anchor?:string;firstRenderedGroup?:string}){
  const [visible,setVisible]=useState(40),sentinel=useRef<HTMLDivElement>(null);
  useEffect(()=>{const node=sentinel.current;if(!node)return;const scroller=node.closest<HTMLElement>('.session-scroll');const observer=new IntersectionObserver(entries=>{if(!entries.some(e=>e.isIntersecting))return;const parent=scroller||node.parentElement;const before=parent?.scrollHeight||0,top=parent?.scrollTop||0;setVisible(n=>n+40);requestAnimationFrame(()=>{if(parent)parent.scrollTop=top+parent.scrollHeight-before})},{root:scroller,rootMargin:'120px'});observer.observe(node);return()=>observer.disconnect()},[visible,entries.length]);
  const Icon=agent==='claude'?ClaudeIcon:OpenAIIcon;
  const groups:(ChatEntry|ChatEntry[])[]=[];for(const entry of entries){const last=groups.at(-1);if(entry.kind==='activity'){if(Array.isArray(last))last.push(entry);else groups.push([entry])}else groups.push(entry)}
  const anchorIndex=anchor?groups.findIndex(g=>(Array.isArray(g)?g[0]:g).id===anchor):-1;
  const firstIndex=firstRenderedGroup?groups.findIndex(g=>(Array.isArray(g)?g[0]:g).id===firstRenderedGroup):-1;
  const count=Math.max(visible,anchorIndex<0?0:groups.length-anchorIndex+1,firstIndex<0?0:groups.length-firstIndex);
  return <>{groups.length>count&&<div ref={sentinel} className="session-history-sentinel" role="status">{uiText('loadingEarlierMessages')}</div>}{groups.slice(-count).map(entry=><div className="session-entry-anchor" style={{display:'contents'}} data-reading-event={(Array.isArray(entry)?entry[0]:entry).sourceEvent} data-reading-id={(Array.isArray(entry)?entry[0]:entry).id} key={(Array.isArray(entry)?entry[0]:entry).id}>{Array.isArray(entry)?<ActivityGroup key={entry[0].id} entries={entry}/>:entry.kind==='plan'?<div className="session-plan" key={entry.id}><div>{entry.steps?.filter(s=>s.status==='completed').length} / {entry.steps?.length}</div><ol>{entry.steps?.map((s,i)=><li data-status={s.status} key={i}>{s.status==='completed'?<Check size={14}/>:s.status==='in_progress'?<LoaderCircle className="status-spin" size={14}/>:<span className="plan-dot"/>}{s.step}</li>)}</ol></div>:entry.kind==='diff'?<DiffView key={entry.id} files={entry.files||[]} {...props}/>:entry.kind==='image'?<ImageContent key={entry.id} entry={entry} {...props}/>:entry.kind==='browser'?<BrowserEntry entry={entry} open={props.open}/>:entry.kind==='file'?<button key={entry.id} className="session-file" onClick={()=>props.open({kind:'file',name:entry.title||entry.path||uiText('fileLabel'),path:entry.path,text:entry.text||undefined})}><FileText size={16}/><span>{entry.title||entry.path}</span><Maximize2 size={14}/></button>:entry.kind==='receipt'?<SessionReceipt key={entry.id} entry={entry}/>:<article tabIndex={entry.kind==='user'?-1:undefined} className={'chat-message chat-'+entry.kind} key={entry.id}>
    {entry.kind==='assistant'&&<div className="chat-author"><Icon size={16}/>{agent==='claude'?'Claude Code':agent==='codex'?'Codex':agent}</div>}
    <Markdown text={entry.text} {...props}/>
    {entry.attachments&&<div className="chat-attachments">{entry.attachments.map(({path,name},index)=>
      <span key={index} title={path}><FileText size={14}/>{name}</span>
    )}</div>}
    {entry.kind==='user'&&<MessageActions text={entry.text} sentAt={entry.sentAt}/>}
  </article>}</div>)}</>;
}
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
