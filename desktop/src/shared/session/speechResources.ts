import {uiText} from '../../i18n/catalog.cjs';
export const speechCache='cala-speech-v2';
export const speechManifest='https://cala.local/speech-manifest';
export const speechModel='onnx-community/whisper-base';
export async function speechInstalled(){
 const cache=await caches.open(speechCache),entry=await cache.match(speechManifest);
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
 if(!wanted.some(f=>f.path.endsWith('.onnx')))throw Error(uiText('modelFilesUnavailable'));
 return wanted.reduce((sum,f)=>sum+f.size,0);
}
