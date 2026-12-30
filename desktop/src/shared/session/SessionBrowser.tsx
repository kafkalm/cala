import {usePreviewRefresh} from './usePreviewRefresh';
import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import {ArrowLeft,ArrowRight,RotateCw} from 'lucide-react';

import type {SessionArtifact} from './transcript';
import type {ContentProps} from './SessionContent';
import {framePolicy} from './Visualization';
import type {Appearance} from '../../useAppearance';

export function browserAddress(input:string){
  const value=input.trim();
  try{
    const local=/^(localhost|127\.0\.0\.1|\[::1\])(:|\/|$)/i.test(value);
    const url=new URL(value.includes('://')?value:(local?'http://':'https://')+value);
    if(url.protocol==='http:'||url.protocol==='https:')return url;
  }catch{}
  throw Error(uiText('toolsInvalidUrl'));
}

export function SessionBrowser({visible,revision,appearance,file,loadFile}:{
  visible:boolean;revision:string;appearance:Appearance;file?:SessionArtifact;loadFile:ContentProps['loadFile'];
}){
  const [html,setHtml]=useState(file?.text);
  const [error,setError]=useState('');
  const frame=useRef<HTMLIFrameElement>(null);
  useEffect(()=>setHtml(file?.text),[file]);
  const page=html===undefined?undefined:framePolicy+html;
  usePreviewRefresh(visible&&Boolean(file?.path),revision,async current=>{
    if(!file?.path)return;
    const next=await loadFile(file.path,file.imageEvent);
    if(current()&&next.text!==html)setHtml(next.text);
  });
  async function reloadFile(){
    if(!file?.path)return;
    setError('');
    try{
      const next=await loadFile(file.path,file.imageEvent);
      if(next.text!==html)setHtml(next.text);
      else if(frame.current&&page)frame.current.srcdoc=page;
    }catch(e){setError(String(e))}
  }
  const reload=file?.path?reloadFile:undefined;
  return <>
    <BrowserBar address={file?.path||''} submit={reload} reload={reload}/>
    {error&&<p className="tool-error" role="alert">{error}</p>}
    <div className="tool-browser-surface">
      {page?<iframe ref={frame} title={file?.name} sandbox="allow-scripts" referrerPolicy="no-referrer" srcDoc={page}/>
        :<div className="tool-empty">{appearance.t('toolsDesktopOnly')}</div>}
    </div>
  </>;
}

export function BrowserBar({
  active,
  address,
  setAddress,
  submit,
  back,
  forward,
  reload,
  children,
}: {
  active?: boolean;
  address: string;
  setAddress?: (value: string) => void;
  submit?: () => void;
  back?: () => void;
  forward?: () => void;
  reload?: () => void;
  children?: React.ReactNode;
}) {
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!active) return;
    const frame = requestAnimationFrame(() => input.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [active]);
  const refresh = uiText('toolsReload');
  return (
    <form
      className="tool-address"
      onSubmit={(e) => {
        e.preventDefault();
        submit?.();
      }}
    >
      <button
        type="button"
        title={uiText('toolsBack')}
        aria-label={uiText('toolsBack')}
        disabled={!back}
        onClick={back}
      >
        <ArrowLeft size={14} />
      </button>
      <button
        type="button"
        title={uiText('toolsForward')}
        aria-label={uiText('toolsForward')}
        disabled={!forward}
        onClick={forward}
      >
        <ArrowRight size={14} />
      </button>
      <button type="button" title={refresh} aria-label={refresh} disabled={!reload} onClick={reload}>
        <RotateCw size={14} />
      </button>
      <input
        ref={input}
        disabled={!setAddress}
        aria-label={uiText('toolsAddress')}
        placeholder={uiText('toolsAddress')}
        value={address}
        onChange={(e) => setAddress?.(e.target.value)}
      />
      <button disabled={!submit} title={uiText('toolsGo')} aria-label={uiText('toolsGo')}>
        <ArrowRight size={15} />
      </button>
      {children}
    </form>
  );
}
