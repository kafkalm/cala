import {useEffect, useEffectEvent, useRef} from 'react';

// Keep hidden tabs pending. Opening a fresh tab already loaded its content.
export function usePreviewRefresh(active:boolean, revision:string|number, read:(current:()=>boolean)=>Promise<void>) {
  const seen=useRef(revision);
  const refresh=useEffectEvent(read);
  useEffect(()=>{
    if(!active||seen.current===revision)return;
    let current=true;
    const timer=setTimeout(async()=>{
      try{
        await refresh(()=>current);
        if(current)seen.current=revision;
      }catch{
        // Keep the last good preview and retry on the next change or activation.
      }
    },250);
    return ()=>{current=false;clearTimeout(timer)};
  },[active,revision]);
}
