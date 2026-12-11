import {InstallInfo} from '../../ui/InstallInfo';
import React,{useEffect,useRef,useState} from 'react';
import {ArrowLeft,Check,X,RotateCcw} from 'lucide-react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {VoiceInput} from '../session/VoiceInput';
import {speechInstalled,speechDownloadSize,speechWorker} from '../session/speechResources';
export function VoiceSettings({zh,back}:{zh:boolean;back?:()=>void}){
 const [state,setState]=useState<'checking'|'missing'|'installing'|'ready'>('checking'),[size,setSize]=useState<number>(),[loaded,setLoaded]=useState(0),[error,setError]=useState(''),[microphoneError,setMicrophoneError]=useState(false),[retryInstall,setRetryInstall]=useState(false),[devices,setDevices]=useState<MediaDeviceInfo[]>([]),[device,setDevice]=useState(()=>localStorage.getItem('cala.voice.microphone')||''),[transcript,setTranscript]=useState(''),[audio,setAudio]=useState(''),[level,setLevel]=useState(0);
 const worker=useRef<Worker|undefined>(undefined),abort=useRef<AbortController|undefined>(undefined);
 async function inspect(){const controller=new AbortController();abort.current?.abort();abort.current=controller;setRetryInstall(false);setError('');try{const ready=await speechInstalled();if(controller.signal.aborted)return;setState(ready?'ready':'missing');if(!ready){const bytes=await speechDownloadSize(controller.signal);if(!controller.signal.aborted)setSize(bytes)}}catch(e){if(!controller.signal.aborted){setState('missing');setError(zh?'无法读取模型信息，请重试。':'Could not read model information. Retry.')}}}
 async function listDevices(){setMicrophoneError(false);if(navigator.mediaDevices)try{setDevices((await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==='audioinput'))}catch{setMicrophoneError(true)}}
 useEffect(()=>{void inspect();void listDevices();navigator.mediaDevices?.addEventListener('devicechange',listDevices);return()=>{abort.current?.abort();worker.current?.terminate();navigator.mediaDevices?.removeEventListener('devicechange',listDevices)}},[]);
 useEffect(()=>()=>{if(audio)URL.revokeObjectURL(audio)},[audio]);
 function install(){setRetryInstall(true);setError('');setState('installing');setLoaded(0);const w=speechWorker();worker.current=w;w.onmessage=({data})=>{if(data.kind==='progress')setLoaded(data.loaded);if(data.kind==='ready'){setState('ready');w.terminate();worker.current=undefined}if(data.kind==='error'){console.error('Speech installation:',data.message);setError(zh?'安装失败，请重试。':'Installation failed. Retry.');setState('missing');w.terminate();worker.current=undefined}};w.onerror=()=>{setError(zh?'安装失败，请重试。':'Installation failed. Retry.');setState('missing');w.terminate();worker.current=undefined};w.postMessage({kind:'install'})}
 function cancel(){worker.current?.terminate();worker.current=undefined;setState('missing');setLoaded(0)}
 const mb=(n:number)=>`${(n/1048576).toFixed(1)} MB`;
 return <div className="voice-settings">
 {back&&<button className="settings-breadcrumb" onClick={back}><ArrowLeft size={15}/>{zh?'返回':'Back'}</button>}
 <header className="settings-page-heading"><h1>{zh?'语音输入':'Voice input'}</h1><span className="voice-device-tag">{zh?'本机':'This device'}</span></header>
 <section className="settings-section"><h2>{zh?'语音模型':'Speech model'}</h2><div className="voice-model-card">
 <div className="voice-model-row"><div><strong>Whisper Base</strong><small>{zh?'本机 · 多语言':'Local · Multilingual'}</small></div>{state==='ready'?<span className="voice-ready"><Check size={16}/>{zh?'已安装':'Installed'}</span>:state==='installing'?<button className="voice-cancel" onClick={cancel} aria-label={zh?'取消下载':'Cancel download'}><X size={17}/></button>:<span className="install-actions"><button className="settings-primary" disabled={!size||state==='checking'} onClick={install}>{zh?'安装':'Install'}</button><InstallInfo zh={zh}>{zh?'从 Hugging Face 下载 Whisper Base，保存到此设备，用于语音转文字。':'Download Whisper Base from Hugging Face to this device for speech transcription.'}</InstallInfo></span>}</div>
 {state!=='ready'&&<div className="voice-download" aria-live="polite">{state==='installing'?<><progress aria-label={zh?'下载模型':'Downloading model'}/><span>{mb(loaded)}</span></>:<><span>{zh?'模型大小':'Model size'}</span><span>{size?mb(size):error?'—':zh?'检测中…':'Checking…'}</span></>}</div>}
 </div>{error&&<div className="voice-error" role="alert"><span>{error}</span><button onClick={()=>retryInstall?install():void inspect()}><RotateCcw size={14}/>{zh?'重试':'Retry'}</button></div>}</section>
 <section className="settings-section voice-microphone"><ChoicePicker label={zh?'麦克风':'Microphone'} value={device} onChange={value=>{setDevice(value);localStorage.setItem('cala.voice.microphone',value)}} items={[{value:'',label:zh?'系统默认麦克风':'System default microphone'},...devices.filter(d=>d.deviceId&&d.deviceId!=='default').map((d,i)=>({value:d.deviceId,label:d.label||(zh?`麦克风 ${i+1}`:`Microphone ${i+1}`)}))]}/>
 {microphoneError&&<div className="voice-error" role="alert"><span>{zh?'无法读取麦克风设备。':'Could not read microphone devices.'}</span><button onClick={listDevices}><RotateCcw size={14}/>{zh?'重试':'Retry'}</button></div>}
 <h2>{zh?'测试麦克风':'Test microphone'}</h2><div className="voice-test-row">{transcript?<span>{transcript}</span>:<div className="voice-meter" aria-hidden="true">{Array.from({length:32},(_,i)=><i key={i} style={{height:3+level*(8+18*Math.sin(i*1.7)**2)}}/>)}</div>}<VoiceInput test onLevel={setLevel} key={device} deviceId={device} zh={zh} disabled={state!=='ready'} onSetup={()=>void inspect()} onText={value=>{setTranscript(value);void listDevices()}} onRecording={blob=>setAudio(URL.createObjectURL(blob))}/></div>
 {audio&&<audio className="voice-playback" controls src={audio}/>}
 </section>{state==='ready'&&back&&<button className="settings-primary voice-return" onClick={back}>{zh?'返回':'Back'}</button>}
 </div>
}
