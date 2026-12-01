import React,{useEffect,useId,useRef,useState} from 'react';
import {Globe,FileText,FolderOpen,Code,Eye} from 'lucide-react';
import {ArtifactView,Markdown,type ContentProps} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionBrowser} from './SessionBrowser';
import type {Appearance} from '../../useAppearance';

export function SessionTools({appearance,title,summary,logs,demo,artifact,contentProps}:{artifact?:SessionArtifact;contentProps:ContentProps;appearance:Appearance;title:string;summary:string;logs:string[];demo:boolean}){
  const {t}=appearance,id=useId(),file=useRef<HTMLInputElement>(null);
  const [tab,setTab]=useState<'browser'|'markdown'|'artifact'>('browser');
  const [source,setSource]=useState(false),[name,setName]=useState('notes.md');
  const [markdown,setMarkdown]=useState(demo?`# ${title}\n\n${summary}\n\n## ${t('toolsNotes')}\n\n\`\`\`text\n${logs.join('\n')}\n\`\`\`\n`:'');
  useEffect(()=>{if(artifact)setTab('artifact')},[artifact]);
  return <aside className="session-tools" aria-label={t('toolsWorkspace')}>
    <div className="session-tool-tabs" role="tablist" aria-label={t('toolsWorkspace')} onKeyDown={e=>{if(['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();const tabs:('browser'|'markdown'|'artifact')[]=['browser','markdown',...(artifact?['artifact' as const]:[])];const at=tabs.indexOf(tab);const next=e.key==='Home'?tabs[0]:e.key==='End'?tabs.at(-1)!:tabs[(at+(e.key==='ArrowRight'?1:tabs.length-1))%tabs.length];setTab(next);document.getElementById(id+'-'+next)?.focus()}}}>
      <button id={id+'-browser'} role="tab" aria-selected={tab==='browser'} tabIndex={tab==='browser'?0:-1} onClick={()=>setTab('browser')}><Globe size={15}/>{t('toolsBrowser')}</button>
      <button id={id+'-markdown'} role="tab" aria-selected={tab==='markdown'} tabIndex={tab==='markdown'?0:-1} onClick={()=>setTab('markdown')}><FileText size={15}/>Markdown</button>
      {artifact&&<button id={id+'-artifact'} role="tab" aria-selected={tab==='artifact'} tabIndex={tab==='artifact'?0:-1} onClick={()=>setTab('artifact')} title={artifact.name}><FileText size={15}/><span>{artifact.name}</span></button>}
    </div>
    {artifact&&<section role="tabpanel" aria-labelledby={id+'-artifact'} hidden={tab!=='artifact'} className="tool-panel"><div className="tool-document-scroll"><ArtifactView artifact={artifact} {...contentProps}/></div></section>}
    <section role="tabpanel" aria-labelledby={id+'-browser'} hidden={tab!=='browser'} className="tool-panel">
      <SessionBrowser appearance={appearance}/>
    </section>
    <section role="tabpanel" aria-labelledby={id+'-markdown'} hidden={tab!=='markdown'} className="tool-panel">
      <div className="tool-document-bar"><span title={name}>{markdown?name:'Markdown'}</span><button title={t('toolsOpenFile')} aria-label={t('toolsOpenFile')} onClick={()=>file.current?.click()}><FolderOpen size={15}/></button><button aria-pressed={source} title={t(source?'toolsRead':'toolsSource')} aria-label={t(source?'toolsRead':'toolsSource')} onClick={()=>setSource(v=>!v)}>{source?<Eye size={15}/>:<Code size={15}/>}</button></div>
      <input ref={file} type="file" accept=".md,.markdown,text/markdown,text/plain" hidden onChange={async e=>{const f=e.currentTarget.files?.[0];if(f){setMarkdown(await f.text());setName(f.name)}e.target.value=''}}/>
      {markdown?<div className="tool-document-scroll">{demo&&name==='notes.md'&&<span className="tool-sample-label">{t('toolsSample')}</span>}{source?<pre className="tool-source">{markdown}</pre>:<Markdown text={markdown} {...contentProps}/>}</div>:<div className="tool-empty"><button onClick={()=>file.current?.click()}><FolderOpen size={18}/>{t('toolsOpenFile')}</button></div>}
    </section>
  </aside>;
}
