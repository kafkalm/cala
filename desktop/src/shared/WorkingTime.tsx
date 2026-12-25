import {useEffect,useState} from 'react';
import {uiText} from '../i18n';
import {duration} from '../i18n/format';

export function WorkingTime({since,clock=false}:{since:number;clock?:boolean}){
  const [now,setNow]=useState(Date.now);
  useEffect(()=>{
    const timer=setInterval(()=>setNow(Date.now()),1000);
    return()=>clearInterval(timer);
  },[]);
  if(clock){
    const seconds=Math.max(0,Math.floor((now-since)/1000));
    return <time>{Math.floor(seconds/60)}:{String(seconds%60).padStart(2,'0')}</time>
  }
  return <>{uiText('workedFor',{duration:duration(Math.max(0,now-since))})}</>;
}
