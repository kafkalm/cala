import React,{useEffect,useId,useRef,useState} from 'react';
import {Globe,FileText,FolderOpen} from 'lucide-react';
import {ArtifactView,Markdown,type ContentProps} from './SessionContent';
import type {SessionArtifact} from './transcript';
import {SessionBrowser} from './SessionBrowser';
import {MarkdownAnnotations} from './MarkdownAnnotations';
import type {Appearance} from '../../useAppearance';

export function SessionTools({appearance,title,summary,logs,demo,artifact,contentProps,expanded,compact,onAnnotate}:{expanded:boolean;compact:boolean;onAnnotate:(feedback:string)=>void;artifact?:SessionArtifact;contentProps:ContentProps;appearance:Appearance;title:string;summary:string;logs:string[];demo:boolean}){
  const {t}=appearance,id=useId(),file=useRef<HTMLInputElement>(null);
  const [tab,setTab]=useState<'browser'|'markdown'|'artifact'>('browser');
  const [name,setName]=useState('notes.md');
  const [markdown,setMarkdown]=useState(demo?`# ${title}\n\n${summary}\n\n## ${t('toolsNotes')}\n\n\`\`\`text\n${logs.join('\n')}\n\`\`\`\n`:'');
  useEffect(()=>{if(artifact)setTab('artifact')},[artifact]);
  return <aside className="session-tools" aria-label={t('toolsWorkspace')}>
    <div className="session-tool-tabs" role="tablist" aria-label={t('toolsWorkspace')} onKeyDown={e=>{if(['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();const tabs:('browser'|'markdown'|'artifact')[]=['browser','markdown',...(artifact?['artifact' as const]:[])];const at=tabs.indexOf(tab);const next=e.key==='Home'?tabs[0]:e.key==='End'?tabs.at(-1)!:tabs[(at+(e.key==='ArrowRight'?1:tabs.length-1))%tabs.length];setTab(next);document.getElementById(id+'-'+next)?.focus()}}}>
      <button id={id+'-browser'} role="tab" aria-selected={tab==='browser'} tabIndex={tab==='browser'?0:-1} onClick={()=>setTab('browser')}><Globe size={15}/>{t('toolsBrowser')}</button>
      <button id={id+'-markdown'} role="tab" aria-selected={tab==='markdown'} tabIndex={tab==='markdown'?0:-1} onClick={()=>setTab('markdown')}><FileText size={15}/>Markdown</button>
      {artifact&&<button id={id+'-artifact'} role="tab" aria-selected={tab==='artifact'} tabIndex={tab==='artifact'?0:-1} onClick={()=>setTab('artifact')} title={artifact.name}><FileText size={15}/><span>{artifact.name}</span></button>}
    </div>
    {artifact&&<section role="tabpanel" aria-labelledby={id+'-artifact'} hidden={tab!=='artifact'} className="tool-panel">{artifact.kind==='markdown'?<MarkdownAnnotations key={artifact.path||artifact.name} active={expanded&&tab==='artifact'} compact={compact} zh={contentProps.zh}
      path={artifact.path||artifact.name} markdown={artifact.text} onAddToMessage={onAnnotate}><ArtifactView artifact={artifact} {...contentProps}/></MarkdownAnnotations>
      :<div className="tool-document-scroll"><ArtifactView artifact={artifact} {...contentProps}/></div>}</section>}
    <section role="tabpanel" aria-labelledby={id+'-browser'} hidden={tab!=='browser'} className="tool-panel">
      <SessionBrowser appearance={appearance}/>
    </section>
    <section role="tabpanel" aria-labelledby={id+'-markdown'} hidden={tab!=='markdown'} className="tool-panel">
      <input ref={file} type="file" accept=".md,.markdown,text/markdown,text/plain" hidden onChange={async e=>{const f=e.currentTarget.files?.[0];e.currentTarget.value='';if(f){setMarkdown(await f.text());setName(f.name)}}}/>
      <MarkdownAnnotations key={name} active={expanded&&tab==='markdown'} compact={compact} zh={contentProps.zh} path={name} markdown={markdown} onAddToMessage={onAnnotate}
        toolbar={<><span title={name}>{markdown?name:'Markdown'}</span><button title={t('toolsOpenFile')} aria-label={t('toolsOpenFile')} onClick={()=>file.current?.click()}><FolderOpen size={15}/></button></>}>
        {demo&&name==='notes.md'&&<span className="tool-sample-label">{t('toolsSample')}</span>}
        <Markdown text={markdown} {...contentProps}/>
      </MarkdownAnnotations>
    </section>
  </aside>;
}
