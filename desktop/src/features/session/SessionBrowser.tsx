import React,{useEffect,useRef,useState} from 'react';
import type {WebviewTag} from 'electron';
import {ArrowLeft,ArrowRight,RotateCw,Square} from 'lucide-react';
import type {Appearance} from '../../useAppearance';

export function SessionBrowser({appearance}:{appearance:Appearance}){
  const {t}=appearance;
  const native=Boolean((window as Window & {calaBrowser?:boolean}).calaBrowser);
  const container=useRef<HTMLDivElement>(null),guest=useRef<WebviewTag|null>(null);
  const [address,setAddress]=useState(''),[error,setError]=useState('');
  const [nav,setNav]=useState({back:false,forward:false,loading:false,ready:false});
  useEffect(()=>{
    if(!native||!container.current)return;
    const view=document.createElement('webview') as WebviewTag;
    view.setAttribute('partition','persist:cala-browser');
    view.setAttribute('allowpopups','');
    view.setAttribute('webpreferences','contextIsolation=yes,sandbox=yes,nodeIntegration=no');
    view.setAttribute('aria-label',t('toolsBrowser'));
    const sync=()=>{setNav({back:view.canGoBack(),forward:view.canGoForward(),loading:view.isLoading(),ready:true});const url=view.getURL();if(url!=='about:blank')setAddress(url)};
    const fail=(e:Electron.DidFailLoadEvent)=>{if(e.isMainFrame&&e.errorCode!==-3)setError(e.errorDescription)};
    const start=()=>{setError('');setNav(v=>({...v,loading:true}))};
    view.addEventListener('dom-ready',sync);
    view.addEventListener('did-navigate',sync);
    view.addEventListener('did-navigate-in-page',sync);
    view.addEventListener('did-stop-loading',sync);
    view.addEventListener('did-start-loading',start);
    view.addEventListener('did-fail-load',fail);
    view.src='about:blank';container.current.appendChild(view);guest.current=view;
    return()=>{guest.current=null;view.remove()};
  },[native]);
  function navigate(e:React.FormEvent){
    e.preventDefault();if(!guest.current)return;
    try{const url=new URL(address.includes('://')?address:'https://'+address);if(!['http:','https:'].includes(url.protocol))throw Error();setError('');void guest.current.loadURL(url.href).catch(()=>{});}catch{setError(t('toolsInvalidUrl'))}
  }
  return <>
    <form className="tool-address" onSubmit={navigate}>
      <button type="button" title={t('toolsBack')} aria-label={t('toolsBack')} disabled={!nav.back} onClick={()=>guest.current?.goBack()}><ArrowLeft size={14}/></button>
      <button type="button" title={t('toolsForward')} aria-label={t('toolsForward')} disabled={!nav.forward} onClick={()=>guest.current?.goForward()}><ArrowRight size={14}/></button>
      <button type="button" title={t(nav.loading?'toolsStop':'toolsReload')} aria-label={t(nav.loading?'toolsStop':'toolsReload')} disabled={!nav.ready} onClick={()=>nav.loading?guest.current?.stop():guest.current?.reload()}>{nav.loading?<Square size={12}/>:<RotateCw size={14}/>}</button>
      <input disabled={!native} aria-label={t('toolsAddress')} placeholder={t('toolsAddress')} value={address} onChange={e=>setAddress(e.target.value)}/>
      <button disabled={!nav.ready} title={t('toolsGo')} aria-label={t('toolsGo')}><ArrowRight size={15}/></button>
    </form>
    {error&&<p className="tool-error" role="alert">{error}</p>}
    <div className="tool-browser-surface" ref={container}>{!native&&<div className="tool-empty">{t('toolsDesktopOnly')}</div>}</div>
  </>;
}
