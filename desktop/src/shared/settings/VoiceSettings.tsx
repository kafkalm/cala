import {uiText} from '../../i18n';
import {InstallInfo} from '../../ui/InstallInfo';
import {useEffect,useRef,useState} from 'react';
import {ArrowLeft,Check,X,RotateCcw} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {VoiceInput} from '../session/VoiceInput';
import {speechInstalled,speechDownloadSize,speechWorker} from '../session/speechResources';
type ModelProps={onReady:(ready:boolean)=>void};
export function VoiceSettings({back,Models=BaseModel}:{back?:()=>void;Models?:React.ComponentType<ModelProps>}){
 const [ready,setReady]=useState(false),[revision,setRevision]=useState(0);
 const [microphoneError,setMicrophoneError]=useState(false),[devices,setDevices]=useState<MediaDeviceInfo[]>([]),[device,setDevice]=useState(()=>localStorage.getItem('cala.voice.microphone')||''),[transcript,setTranscript]=useState(''),[audio,setAudio]=useState(''),[level,setLevel]=useState(0);
 useEffect(()=>{
   const update=()=>setDevice(localStorage.getItem('cala.voice.microphone')||'');
   window.addEventListener('cala:microphone',update);
   return ()=>window.removeEventListener('cala:microphone',update);
 },[]);
 async function listDevices(){setMicrophoneError(false);if(navigator.mediaDevices)try{setDevices((await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==='audioinput'))}catch{setMicrophoneError(true)}}
 useEffect(()=>{void listDevices();navigator.mediaDevices?.addEventListener('devicechange',listDevices);return()=>{navigator.mediaDevices?.removeEventListener('devicechange',listDevices)}},[]);
 useEffect(()=>()=>{if(audio)URL.revokeObjectURL(audio)},[audio]);
 return <div className="voice-settings">
 {back&&<button className="settings-breadcrumb" onClick={back}><ArrowLeft size={15}/>{uiText('back')}</button>}
 <header className="settings-page-heading"><h1>{uiText('voiceInput')}</h1><span className="voice-device-tag">{uiText('thisDevice')}</span></header>
 <Models key={revision} onReady={setReady}/>
 <section className="settings-section voice-microphone"><ChoicePicker label={uiText('microphone')} value={device} onChange={value=>{setDevice(value);localStorage.setItem('cala.voice.microphone',value)}} items={[{value:'',label:uiText('systemDefaultMicrophone')},...devices.filter(d=>d.deviceId&&d.deviceId!=='default').map((d,i)=>({value:d.deviceId,label:d.label||(uiText('microphoneName',{value:i+1}))}))]}/>
 {microphoneError&&<div className="voice-error" role="alert"><span>{uiText('couldNotReadMicrophoneDevices')}</span><button onClick={listDevices}><RotateCcw size={14}/>{uiText('retry')}</button></div>}
 <h2>{uiText('testMicrophone')}</h2><div className="voice-test-row">{transcript?<span>{transcript}</span>:<div className="voice-meter" aria-hidden="true">{Array.from({length:32},(_,i)=><i key={i} style={{height:3+level*(8+18*Math.sin(i*1.7)**2)}}/>)}</div>}<VoiceInput test onLevel={setLevel} key={device} deviceId={device} disabled={!ready} onSetup={()=>setRevision(v=>v+1)} onText={value=>{setTranscript(value);void listDevices()}} onRecording={blob=>setAudio(URL.createObjectURL(blob))}/></div>
 {audio&&<audio className="voice-playback" controls src={audio}/>}
 </section>{Models===BaseModel&&ready&&back&&<button className="settings-button voice-return" onClick={back}>{uiText('back')}</button>}
 </div>
}

function BaseModel({onReady}:ModelProps){
 const [state,setState]=useState<'checking'|'missing'|'installing'|'ready'>('checking'),[size,setSize]=useState<number>(),[loaded,setLoaded]=useState(0),[error,setError]=useState(''),[retryInstall,setRetryInstall]=useState(false);
 const worker=useRef<Worker|undefined>(undefined),abort=useRef<AbortController|undefined>(undefined);
 async function inspect(){const controller=new AbortController();abort.current?.abort();abort.current=controller;setRetryInstall(false);setError('');try{const ready=await speechInstalled();if(controller.signal.aborted)return;setState(ready?'ready':'missing');if(!ready){const bytes=await speechDownloadSize(controller.signal);if(!controller.signal.aborted)setSize(bytes)}}catch(e){if(!controller.signal.aborted){setState('missing');setError(uiText('couldNotReadModelInformationRetry'))}}}
 useEffect(()=>{void inspect();return()=>{abort.current?.abort();worker.current?.terminate()}},[]);
 useEffect(()=>onReady(state==='ready'),[state,onReady]);
 function install(){setRetryInstall(true);setError('');setState('installing');setLoaded(0);const w=speechWorker();worker.current=w;w.onmessage=({data})=>{if(data.kind==='progress')setLoaded(data.loaded);if(data.kind==='ready'){setState('ready');w.terminate();worker.current=undefined}if(data.kind==='error'){console.error('Speech installation:',data.message);setError(uiText('installationFailedRetry'));setState('missing');w.terminate();worker.current=undefined}};w.onerror=()=>{setError(uiText('installationFailedRetry'));setState('missing');w.terminate();worker.current=undefined};w.postMessage({kind:'install'})}
 function cancel(){worker.current?.terminate();worker.current=undefined;setState('missing');setLoaded(0)}
 const mb=(n:number)=>`${(n/1048576).toFixed(1)} MB`;
 return<section className="settings-section"><h2>{uiText('speechModel')}</h2><div className="voice-model-card">
 <div className="voice-model-row"><div><strong>Whisper Base</strong><small>{uiText('localMultilingual')}</small></div>{state==='ready'?<span className="voice-ready"><Check size={16}/>{uiText('installed')}</span>:state==='installing'?<button className="voice-cancel" onClick={cancel} aria-label={uiText('cancelDownload')}><X size={17}/></button>:<span className="install-actions"><button className="settings-primary" disabled={!size||state==='checking'} onClick={install}>{uiText('install')}</button><InstallInfo>{uiText('speechDownloadDescription')}</InstallInfo></span>}</div>
 {state!=='ready'&&<div className="voice-download" aria-live="polite">{state==='installing'?<><progress aria-label={uiText('downloadingModel')}/><span>{mb(loaded)}</span></>:<><span>{uiText('modelSize')}</span><span>{size?mb(size):error?'—':uiText('checking')}</span></>}</div>}
 </div>{error&&<div className="voice-error" role="alert"><span>{error}</span><button onClick={()=>retryInstall?install():void inspect()}><RotateCcw size={14}/>{uiText('retry')}</button></div>}</section>
}
