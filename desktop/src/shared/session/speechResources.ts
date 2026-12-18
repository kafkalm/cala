import {currentLocale,uiText} from '../../i18n/catalog.cjs';

declare global {
  interface Window {
    calaAppleSpeech?: {
      locales: () => Promise<string[]>;
      transcribe: (locale:string,samples:Int16Array) => Promise<string>;
    };
  }
}

export const speechCache='cala-speech-v2';
export const speechModel='onnx-community/whisper-base';
export const speechModels=[
  {id:'onnx-community/whisper-tiny', name:'Whisper Tiny', mb:41.6, feature:'speechLight'},
  {id:speechModel, name:'Whisper Base', mb:76, feature:'speechBalanced'},
  {id:'onnx-community/whisper-small', name:'Whisper Small', mb:240.2, feature:'speechAccurate'},
  {id:'onnx-community/whisper-large-v3-turbo', name:'Whisper Large v3 Turbo', mb:1034, feature:'speechQuality'},
] as const;
export const modelKey='cala.voice.model';
export const localeKey='cala.voice.locale';
export const whisperLanguageKey='cala.voice.whisperLanguage';
export function whisperLanguage(){
  return localStorage.getItem(whisperLanguageKey) || 'auto';
}
export function speechManifest(model:string){
  const root='https://cala.local/speech-manifest';
  return model===speechModel?root:root+'/'+model;
}
export async function nativeLocales(){
  return await window.calaAppleSpeech?.locales().catch(()=>[])??[];
}
export function nativeLanguage(locales:string[]){
  const saved=localStorage.getItem(localeKey);
  const wanted=currentLocale().replace('-','_');
  return locales.find(id=>id===saved)??locales.find(id=>id===wanted)??locales.find(id=>id.split('_')[0]===wanted.split('_')[0])??locales[0];
}
export async function selectedSpeech(locales?:string[],baseReady?:boolean){
  const saved=localStorage.getItem(modelKey);
  if(saved&&speechModels.some(m=>m.id===saved))return saved;
  if(!saved && (baseReady??await speechInstalled(speechModel)))return speechModel;
  const locale=nativeLanguage(locales??await nativeLocales());
  return locale?'apple:'+locale:speechModel;
}
export async function speechInstalled(model?:string){
  model??=await selectedSpeech();
  if(model.startsWith('apple:'))return true;
  if(!window.caches)return false;
  const cache=await caches.open(speechCache),entry=await cache.match(speechManifest(model));
  if(!entry)return false;
  const urls:string[]=await entry.json();
  return urls.length>0&&(await Promise.all(urls.map(url=>cache.match(url)))).every(Boolean);
}
export function speechWorker(){
 const url=URL.createObjectURL(new Blob([window.CalaSpeechWorker],{type:'text/javascript'}));
 const worker=new Worker(url,{type:'module'});URL.revokeObjectURL(url);return worker;
}
export async function speechDownloadSize(signal:AbortSignal){
 const response=await fetch(`https://huggingface.co/api/models/${speechModel}/tree/main?recursive=true`,{signal});
 if(!response.ok)throw Error(uiText('couldNotReadModelSize'));
 const files:{path:string;size:number}[]=await response.json();
 const wanted=files.filter(f=>/^(config|generation_config|preprocessor_config|tokenizer_config|tokenizer|special_tokens_map)\.json$/.test(f.path)||/^onnx\/(encoder_model|decoder_model_merged)_quantized\.onnx$/.test(f.path));
 if(wanted.filter(f=>f.path.endsWith('.onnx')).length!==2)throw Error(uiText('modelFilesUnavailable'));
 return wanted.reduce((sum,f)=>sum+f.size,0);
}

// Transformers.js defaults to English when language is omitted. Let Whisper
// predict the language token at the start of each chunk, then force transcription
// (not translation) without timestamps. Reuse the same encoder pass and KV cache.
export function autoLanguage(config:{
  decoder_start_token_id:number;
  lang_to_id:Record<string,number>;
  task_to_id:{transcribe:number};
  no_timestamps_token_id:number;
}){
  const languages=Object.values(config.lang_to_id);
  function prefix([ids]:bigint[][],scores:{data:Float32Array}){
    if(ids.length>3)return scores;
    const logits=scores.data;
    const token=ids.length===1
      ?languages.reduce((a,b)=>logits[a]>=logits[b]?a:b)
      :ids.length===2?config.task_to_id.transcribe:config.no_timestamps_token_id;
    logits.fill(-Infinity);
    logits[token]=0;
    return scores;
  }
  return {decoder_input_ids:[config.decoder_start_token_id],logits_processor:[prefix]};
}
