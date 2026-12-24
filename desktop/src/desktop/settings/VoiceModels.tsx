import { Check, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { currentLocale, uiText } from '../../i18n';
import { dictationKey, dictationMode } from '../session/dictation';
import { ChoicePicker } from '../../ui/ChoicePicker';
import {
  localeKey, modelKey, nativeLanguage, nativeLocales, selectedSpeech,
  speechInstalled, speechModel, speechModels, speechWorker, whisperLanguage, whisperLanguageKey,
} from '../../shared/session/speechResources';

const apple = {id:'apple', name:'Apple Speech', feature:'speechSystem', mb:0} as const;

// Language tokens shared by all four multilingual Whisper checkpoints.
const whisperCodes='en zh de es ru ko fr ja pt tr pl ca nl ar sv it id hi fi vi he uk el ms cs ro da hu ta no th ur hr bg lt la mi ml cy sk te fa lv bn sr az sl kn et mk br eu is hy ne mn bs kk sq sw gl mr pa si km sn yo so af oc ka be tg sd gu am yi lo uz fo ht ps tk nn mt sa lb my bo tl mg as tt haw ln ha ba jw su'.split(' ');

export function VoiceModels({onReady}:{onReady:(ready:boolean)=>void}) {
  const [locales,setLocales]=useState<string[]>([]);
  const [language,setLanguage]=useState('');
  const [whisper,setWhisper]=useState(whisperLanguage);
  const [installed,setInstalled]=useState<string[]>();
  const [current,setCurrent]=useState('');
  const [download,setDownload]=useState<{id:string;loaded:number}>();
  const [failed,setFailed]=useState('');
  const worker=useRef<Worker>(null);
  useEffect(()=>{
    let alive=true;
    async function inspect(){
      const [languages,ready]=await Promise.all([
        nativeLocales(),
        Promise.all(speechModels.map(m=>speechInstalled(m.id).catch(()=>false))),
      ]);
      const ids:string[]=speechModels.filter((_,i)=>ready[i]).map(m=>m.id);
      const selected=await selectedSpeech(languages,ids.includes(speechModel));
      if(!alive)return;
      setLocales(languages);
      setLanguage(nativeLanguage(languages));
      if(languages.length)ids.push(apple.id);
      setInstalled(ids);
      const id=selected.startsWith('apple:')?apple.id:selected;
      setCurrent(ids.includes(id)?id:'');
    }
    void inspect();
    return ()=>{alive=false;worker.current?.terminate()};
  },[]);
  useEffect(()=>onReady(!!current),[onReady,current]);

  function select(id:string){
    localStorage.setItem(modelKey,id);
    setCurrent(id);
  }
  function stop(){
    worker.current?.terminate();
    worker.current=null;
    setDownload(undefined);
  }
  function install(id:string){
    setFailed('');
    setDownload({id,loaded:0});
    const w=speechWorker();
    worker.current=w;
    const fail=()=>{if(worker.current===w){stop();setFailed(id)}};
    w.onerror=fail;
    w.onmessage=({data})=>{
      if(worker.current!==w)return;
      if(data.kind==='progress')setDownload({id,loaded:data.loaded});
      if(data.kind==='error')fail();
      if(data.kind==='ready'){
        stop();
        setInstalled(ids=>[...(ids??[]),id]);
        if(!current)select(id);
      }
    };
    w.postMessage({kind:'install',model:id});
  }

  const native=current===apple.id;
  const options=useMemo(()=>{
    const names=new Intl.DisplayNames([currentLocale()],{type:'language'});
    const items=(native?locales:whisperCodes).map(value=>({value,label:names.of(value.replaceAll('_','-'))||value}))
      .sort((a,b)=>a.label.localeCompare(b.label,currentLocale()));
    return native?items:[{value:'auto',label:uiText('speechAuto')},...items];
  },[native,locales,currentLocale()]);
  const models=locales.length?[apple,...speechModels]:speechModels;
  const [mode,setMode]=useState(dictationMode);
  return <section className="settings-section speech-list">
    <h2>{uiText('speechModel')}</h2>
    <div className="speech-table" aria-busy={!installed}>
      <div className="speech-head"><span>{uiText('speechName')}</span><span>{uiText('speechFeature')}</span><span>{uiText('modelSize')}</span></div>
      {models.map(({id,name,feature,mb})=>{
        const active=current===id;
        const ready=installed?.includes(id);
        const loading=download?.id===id;
        return <div className="speech-option" key={id} data-active={active}>
          <strong>{name}</strong>
          <span>{uiText(feature)}</span>
          <span>{loading?<progress aria-label={uiText('downloadingModel')} value={download.loaded} max={mb*1048576}/>
            :mb===0?'—':mb>=1024?(mb/1024).toFixed(2)+' GB':mb+' MB'}</span>
          {active?<span className="voice-ready"><Check size={14}/>{uiText('speechUsing')}</span>
            :loading?<button type="button" className="voice-cancel" onClick={stop} aria-label={uiText('cancelDownload')}><X size={15}/></button>
            :<button type="button" className="speech-action" disabled={!installed||(!ready&&!!download)}
              onClick={()=>ready?select(id):install(id)}>{uiText(ready?'speechUse':failed===id?'retry':'install')}</button>}
          {failed===id&&<small role="alert">{uiText('installationFailedRetry')}</small>}
        </div>
      })}
      {installed&&<div className="speech-language">
        <span>{uiText('speechLanguage')}</span>
        <ChoicePicker label={uiText('speechLanguage')} value={native?language:whisper} hideLabel triggerStyle="capsule"
          items={options} onChange={value=>{
            localStorage.setItem(native?localeKey:whisperLanguageKey,value);
            if(native)setLanguage(value);
            else setWhisper(value);
          }}/>
      </div>}
      <div className="speech-language">
        <span>{uiText('dictationMode')}</span>
        <ChoicePicker label={uiText('dictationMode')} value={mode} hideLabel triggerStyle="capsule"
          items={[
            {value:'auto',label:uiText('dictationAuto')},
            {value:'hold',label:uiText('dictationHold')},
            {value:'toggle',label:uiText('dictationToggle')},
          ]} onChange={value=>{
            localStorage.setItem(dictationKey,value);
            setMode(value);
          }}/>
      </div>
    </div>
  </section>;
}
