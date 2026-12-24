import {usePreviewRefresh} from './usePreviewRefresh';
import type {WorkspaceApi} from '../../api/workspace';
import {uiText} from '../../i18n';
import {newId} from '../../ui/newId';
import React,{useEffect,useRef,useState} from 'react';
import type {WebviewTag} from 'electron';
import {ArrowLeft,ArrowRight,RotateCw,Square} from 'lucide-react';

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

export function SessionBrowser({visible=false,revision='',editVersion=0,appearance,onTitle,api,taskId,initialUrl,active,file,loadFile}:{visible?:boolean;revision?:string;editVersion?:number;file?:SessionArtifact;loadFile?:ContentProps['loadFile'];appearance:Appearance;onTitle:(title:string)=>void;api:WorkspaceApi;taskId?:string;initialUrl?:string;active?:boolean}){
  const {t}=appearance;
  const apiRef=useRef(api);apiRef.current=api;
  const [destination,setDestination]=useState<{url:string;partition:string;previewId?:string;path?:string}>({url:'about:blank',partition:'cala-browser-'+newId()});
  const [html,setHtml]=useState(file?.text);
  useEffect(()=>setHtml(file?.text),[file]);
  const page=html===undefined?undefined:framePolicy+html;
  const localUrl=React.useMemo(()=>page?'data:text/html;charset=utf-8,'+encodeURIComponent(page):undefined,[page]);
  const navigation=useRef(0),mounted=useRef(true);
  useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;navigation.current++}},[]);
  async function openAddress(value:string){
    const version=++navigation.current;
    try{
      const url=browserAddress(value);
      setError('');
      if(taskId&&['localhost','127.0.0.1','[::1]'].includes(url.hostname)){
        const preview=await apiRef.current<{id:string;url:string}>('portPreview',{id:taskId,port:Number(url.port||(url.protocol==='https:'?443:80))});
        if(!mounted.current||version!==navigation.current){await apiRef.current('closePortPreview',{id:preview.id});return}
        setDestination({url:preview.url,partition:'cala-preview-'+preview.id,previewId:preview.id,path:url.pathname+url.search+url.hash});
      }else if(guest.current){await guest.current.loadURL(url.href)}else setDestination({url:url.href,partition:'cala-browser-'+newId()});
    }catch(e){if(mounted.current&&version===navigation.current)setError(String(e))}
  }
  useEffect(()=>{if(native&&initialUrl)void openAddress(initialUrl)},[initialUrl]);

  const titleCallback=useRef(onTitle);titleCallback.current=onTitle;
  const native=Boolean((window as Window & {calaBrowser?:boolean}).calaBrowser);
  const container=useRef<HTMLDivElement>(null),guest=useRef<WebviewTag|null>(null);
  const [address,setAddress]=useState(file?.path||''),[error,setError]=useState('');
  const [nav,setNav]=useState({back:false,forward:false,loading:false,ready:false});
  useEffect(()=>{
    if(!native||!container.current)return;
    const view=document.createElement('webview') as WebviewTag;
    view.setAttribute('partition',destination.partition);
    view.setAttribute('allowpopups','');
    view.setAttribute('webpreferences','contextIsolation=yes,sandbox=yes,nodeIntegration=no');
    view.setAttribute('aria-label',t('toolsBrowser'));
    let initialPath=destination.path;
    const sync=()=>{
      const url=view.getURL();
      if(initialPath&&url!=='about:blank'&&!new URL(url).pathname.startsWith('/.cala/open/')){
        const target=new URL(initialPath,url).href;
        initialPath=undefined;
        if(target!==url){void view.loadURL(target).catch(e=>setError(String(e)));return}
      }
      setNav({back:view.canGoBack(),forward:view.canGoForward(),loading:view.isLoading(),ready:true});
      if(url==='about:blank')return;
      const local=file&&localUrl&&url.split('#',1)[0]===localUrl;
      setAddress(local?file.path!:url);
      titleCallback.current(local?file.name:view.getTitle()||new URL(url).host);
    };
    const fail=(e:Electron.DidFailLoadEvent)=>{if(e.isMainFrame&&e.errorCode!==-3)setError(e.errorDescription)};
    const start=()=>{setError('');setNav(v=>({...v,loading:true}))};
    view.addEventListener('dom-ready',sync);
    view.addEventListener('did-navigate',sync);
    view.addEventListener('did-navigate-in-page',sync);
    view.addEventListener('did-stop-loading',sync);
    view.addEventListener('page-title-updated',sync);
    view.addEventListener('did-start-loading',start);
    view.addEventListener('did-fail-load',fail);
    view.src=localUrl&&!destination.previewId?localUrl:destination.url;container.current.appendChild(view);guest.current=view;
    return()=>{guest.current=null;view.remove();if(destination.previewId)void apiRef.current('closePortPreview',{id:destination.previewId}).catch(e=>console.warn(uiText('previewCloseFailed'),e))};
  },[native,destination,localUrl]);
  const local=file?.path&&address===file.path;
  const frame=useRef<HTMLIFrameElement>(null);
  usePreviewRefresh(visible&&Boolean(local),revision,async current=>{
    if(!file?.path||!loadFile)return;
    const next=await loadFile(file.path,file.imageEvent);
    if(current()&&next.text!==html)setHtml(next.text);
  });
  usePreviewRefresh(visible&&Boolean(destination.previewId)&&nav.ready&&!nav.loading,editVersion,async ()=>{
    const view=guest.current;
    if(view&&editVersion&&new URL(view.getURL()).origin===new URL(destination.url).origin)view.reload();
  });
  async function reloadFile(){
    if(!file?.path||!loadFile)return;
    setError('');
    try{
      const next=await loadFile(file.path,file.imageEvent);
      if(next.text!==html)setHtml(next.text);
      else if(guest.current)guest.current.reload();
      else if(frame.current)frame.current.srcdoc=page!;
    }catch(e){setError(String(e))}
  }
  return <>
    <BrowserBar
      active={active} address={address} setAddress={setAddress} disabled={!native}
      submit={local?reloadFile:nav.ready ? ()=>void openAddress(address) : undefined}
      back={nav.back ? ()=>guest.current?.goBack() : undefined}
      forward={nav.forward ? ()=>guest.current?.goForward() : undefined}
      loading={nav.loading}
      reload={local?reloadFile:nav.ready ? ()=>nav.loading?guest.current?.stop():guest.current?.reload() : undefined}
    />
    {error&&<p className="tool-error" role="alert">{error}</p>}
    <div className="tool-browser-surface" ref={container}>{!native&&(page?<iframe ref={frame} title={file?.name} sandbox="allow-scripts" referrerPolicy="no-referrer" srcDoc={page}/>:<div className="tool-empty">{t('toolsDesktopOnly')}</div>)}</div>
  </>;
}

export function BrowserBar({
  active,
  address,
  setAddress,
  disabled,
  submit,
  back,
  forward,
  loading,
  reload,
  children,
}: {
  active?: boolean;
  address: string;
  setAddress: (value: string) => void;
  disabled?: boolean;
  submit?: () => void;
  back?: () => void;
  forward?: () => void;
  loading?: boolean;
  reload?: () => void;
  children?: React.ReactNode;
}) {
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!active) return;
    const frame = requestAnimationFrame(() => input.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [active]);
  const refresh = uiText(loading ? 'toolsStop' : 'toolsReload');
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
        {loading ? <Square size={12} /> : <RotateCw size={14} />}
      </button>
      <input
        ref={input}
        disabled={disabled}
        aria-label={uiText('toolsAddress')}
        placeholder={uiText('toolsAddress')}
        value={address}
        onChange={(e) => setAddress(e.target.value)}
      />
      <button disabled={!submit} title={uiText('toolsGo')} aria-label={uiText('toolsGo')}>
        <ArrowRight size={15} />
      </button>
      {children}
    </form>
  );
}
