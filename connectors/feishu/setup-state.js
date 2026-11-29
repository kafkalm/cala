import {readFileSync,writeFileSync,renameSync} from 'node:fs';
import {join} from 'node:path';
export function atomic(file,data){
  writeFileSync(file+'.tmp',JSON.stringify(data),{mode:0o600});
  renameSync(file+'.tmp',file);
}
export function read(file){
  try{return JSON.parse(readFileSync(file,'utf8'))}catch(e){if(e.code==='ENOENT')return null;throw e}
}
export function progress(data,value){atomic(join(data,'feishu-status.json'),value)}
