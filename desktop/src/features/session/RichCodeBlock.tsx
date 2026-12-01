import React,{useEffect,useId,useRef,useState} from 'react';
import DOMPurify from 'dompurify';
import {highlightCode} from './codeHighlight';
import type {ContentProps} from './SessionContent';
import {Markdown} from './SessionContent';
type Runtime={render:(id:string,source:string,dark:boolean)=>Promise<string>};
let runtime:Runtime|undefined;
// The file preview must work without fetching sibling scripts. Initialize only for diagrams.
function loadMermaid(){return runtime??=(window as unknown as {CalaMermaidLoader:()=>Runtime}).CalaMermaidLoader()}
function CodeFrame({source,language,zh,error}:{source:string;language:string;zh:boolean;error?:string}){
 const [feedback,setFeedback]=useState('');
 useEffect(()=>{if(!feedback)return;const timer=setTimeout(()=>setFeedback(''),2000);return()=>clearTimeout(timer)},[feedback]);
 return <div className="message-code rich-code"><div className="message-code-bar"><span>{language||'text'}{error&&` · ${zh?'无法渲染':'Unable to render'}`}</span><div><button type="button" data-copy-code onClick={async()=>{try{await navigator.clipboard.writeText(source);setFeedback(zh?'已复制':'Copied')}catch{setFeedback(zh?'复制失败':'Copy failed')}}}>{zh?'复制':'Copy'}</button></div><span role="status" className="code-copy-status">{feedback}</span></div><pre tabIndex={0}><code dangerouslySetInnerHTML={{__html:highlightCode(source,language)}}/></pre></div>
}
function Diagram({source,zh}:{source:string;zh:boolean}){
 const ref=useRef<HTMLDivElement>(null),id=useId().replace(/[^a-zA-Z0-9]/g,''),[svg,setSvg]=useState(''),[error,setError]=useState(''),[dark,setDark]=useState(false);
 useEffect(()=>{const app=ref.current?.closest('.workspace-app');if(!app)return;const update=()=>setDark(app.getAttribute('data-theme')==='dark');update();const observer=new MutationObserver(update);observer.observe(app,{attributes:true,attributeFilter:['data-theme']});return()=>observer.disconnect()},[]);
 useEffect(()=>{let active=true;setError('');const timer=setTimeout(()=>{
  void Promise.resolve().then(()=>loadMermaid().render('mermaid-'+id,source,dark)).then(value=>{if(active)setSvg(DOMPurify.sanitize(value,{USE_PROFILES:{svg:true,svgFilters:true}}))}).catch(error=>{if(active){setSvg('');setError(String(error));console.warn('Mermaid rendering failed',error)}});
 },180);return()=>{active=false;clearTimeout(timer)}},[source,dark,id,zh]);
 return <div ref={ref} className="embedded-diagram">{error?<CodeFrame source={source} language="mermaid" zh={zh} error={error}/>:svg?<div dangerouslySetInnerHTML={{__html:svg}}/>:<span role="status">{zh?'绘制中…':'Rendering…'}</span>}</div>
}
export function RichCodeBlock({source,language,...props}:ContentProps&{source:string;language:string}){
 if(language==='mermaid')return <Diagram source={source} zh={props.zh}/>;
 if(['markdown','md'].includes(language))return <div className="embedded-markdown"><Markdown text={source} {...props}/></div>;
 return <CodeFrame source={source} language={language} zh={props.zh}/>;
}
