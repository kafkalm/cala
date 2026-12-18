import {pipeline,env} from '@huggingface/transformers';
import {autoLanguage,speechCache,speechManifest,speechModel} from './speechResources';
env.allowLocalModels=false;
env.useBrowserCache=false;
env.useWasmCache=false;
const wasm=env.backends.onnx.wasm!;
const runtime=wasm.wasmPaths as {wasm:string;mjs:string};
let runtimeReady=false;
let transcriber:Promise<any>|undefined;
const networkFetch=self.fetch.bind(self),urls=new Set<string>();
let installing=false;
const received=new Map<string,number>();
self.fetch=async(input:RequestInfo|URL,init?:RequestInit)=>{
 const url=typeof input==='string'?input:input instanceof URL?input.href:input.url;
 const cache=await caches.open(speechCache),cached=await cache.match(url);urls.add(url);
 if(cached)return cached;
 if(!installing)throw Error('speechMissing');
 // Metadata probes request one byte; cache the full resource once for offline use.
 const headers=new Headers(init?.headers);headers.delete('Range');
 const response=await networkFetch(input,{...init,headers});
 if(!response.ok){if(response.status===404){await cache.put(url,response.clone());return response}throw Object.assign(Error("downloadFailedStatus"),{status:response.status})}

 if(!response.body){await cache.put(url,response.clone());return response}
 const reader=response.body.getReader(),chunks:Uint8Array[]=[];let loaded=0;
 while(true){const {done,value}=await reader.read();if(done)break;chunks.push(value);loaded+=value.byteLength;if(url.includes('huggingface.co/'))received.set(url,loaded);self.postMessage({kind:'progress',loaded:[...received.values()].reduce((a,b)=>a+b,0)})}
 const result=new Response(new Blob(chunks as BlobPart[]),{status:response.status,headers:response.headers});
 await cache.put(url,result.clone());return result;
};
// Transformers captures fetch at import time; route its requests through the same gate.
env.fetch=self.fetch;
self.onmessage=async({data})=>{
 try{
  installing=data.kind==='install';
  if(!runtimeReady){
   const [binary,module]=await Promise.all([fetch(runtime.wasm),fetch(runtime.mjs)]);
   if(!binary.ok||!module.ok)throw Error('speechUnavailable');
   wasm.wasmBinary=await binary.arrayBuffer();
   wasm.wasmPaths={mjs:URL.createObjectURL(new Blob([await module.text()],{type:'text/javascript'}))};
   runtimeReady=true;
  }
  const model=data.model??speechModel;
  transcriber??=pipeline('automatic-speech-recognition',model,{dtype:'q8',device:'wasm'});
  const run=await transcriber;
  if(data.kind==='install'){
   const cache=await caches.open(speechCache);await cache.put(speechManifest(model),new Response(JSON.stringify([...urls])));
   installing=false;self.postMessage({kind:'ready'});return;
  }
  if(data.kind==='load'){self.postMessage({kind:'ready'});return}
  const options=data.language==='auto'?autoLanguage(run.model.generation_config):{language:data.language};
  const result=await run(data.audio,{task:'transcribe',...options,chunk_length_s:30,stride_length_s:5});
  self.postMessage({kind:'result',text:result.text});
 }catch(error){transcriber=undefined;self.postMessage({kind:'error',message:error instanceof Error?error.message:String(error),status:(error as {status?:number})?.status})}
};
