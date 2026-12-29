export type FileEntry = {path:string; directory:boolean};
export type FileEdit = {path:string} & (
  | {action:'file';data?:string}
  | {action:'folder'|'trash'}
  | {action:'copy'|'move';to:string}
  | {action:'restore';ticket:string}
);
export type FileResult = {changes:{path:string;to?:string;ticket?:string}[];error?:string};
export const parentPath=(path:string)=>path.slice(0,Math.max(0,path.lastIndexOf('/')));
export const baseName=(path:string)=>path.slice(path.lastIndexOf('/')+1);
export const childPath=(dir:string,name:string)=>dir?dir+'/'+name:name;
export const within=(path:string,dir:string)=>path===dir||path.startsWith(dir+'/');
export const fileDragType=(task:string)=>'application/x-cala-files-'+task.toLowerCase();

export function topLevel(paths:string[]) {
  const selected=new Set(paths);
  return [...selected].filter(path=>{
    for(let dir=parentPath(path);dir;dir=parentPath(dir))if(selected.has(dir))return false;
    return true;
  });
}

export function transfer(paths:string[],dir:string,copy:boolean):FileEdit[]{
  return topLevel(paths).flatMap(path=>{
    const to=childPath(dir,baseName(path));
    return !copy&&to===path?[]:[{action:copy?'copy':'move',path,to}];
  });
}

export function remap(path:string,edits:FileEdit[]){
  for(const edit of edits){
    if(!within(path,edit.path))continue;
    if(edit.action==='trash')return undefined;
    if(edit.action==='move')return edit.to+path.slice(edit.path.length);
  }
  return path;
}

export function inverse(edits:FileEdit[],result:FileResult):FileEdit[]{
  return result.changes.map<FileEdit>(({path,to,ticket},i)=>{
    if(ticket)return {action:'restore',ticket,path};
    if(edits[i].action==='move')return {action:'move',path:to!,to:path};
    return {action:'trash',path:to??path};
  }).reverse();
}

export function fileReference(entry:FileEntry,completing=false){
  const target=entry.path+(entry.directory?'/':'');
  return '@'+(/[\s"\\]/.test(target)?JSON.stringify(target).slice(0,entry.directory&&completing?-1:undefined):target);
}

export function insertFiles(draft:string,at:number,entries:FileEntry[]){
  const before=draft.slice(0,at), after=draft.slice(at);
  const prefix=before+(/\S$/.test(before)?' ':'')+entries.map(entry=>fileReference(entry)).join(' ')+(/^\s/.test(after)?'':' ');
  return {value:prefix+after,caret:prefix.length};
}
