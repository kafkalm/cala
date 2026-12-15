export type RootInfo = {name:string;git?:boolean;path:string;project_path?:string;separator:string};

// Map a local file URL before Markdown sanitization. Remote schemes stay URLs.
export function localHref(href:string) {
  return href.replace(/^file:\/\/(?:localhost)?(?=\/)/i,'').replace(/^\/(?=[a-z]:\/)/i,'');
}

export function fileLink(raw:string, documentPath='') {
  const href=localHref(raw);
  if (!href || /^(?:#|\/\/)/.test(href) || (!absolute(href) && /^[a-z][\w+.-]*:/i.test(href))) return;
  const [encoded,fragment='']=href.split('#',2);
  const anchor=fragment.match(/^L([1-9]\d*)(?:C\d+)?(?:-L?([1-9]\d*)(?:C\d+)?)?$/i);
  let path=encoded;
  try {path=decodeURIComponent(encoded)} catch { /* Literal % in a file name. */ }
  path=path.replaceAll('\\','/');
  if (!absolute(path)) {
    const parts=documentPath.split('/').slice(0,-1);
    for(const part of path.split('/')) {
      if(!part||part==='.')continue;
      if(part==='..'&&parts.length&&parts.at(-1)!=='..')parts.pop();
      else parts.push(part);
    }
    path=parts.join('/');
  }
  if(!path)return;
  return {path,name:path.split('/').at(-1)||path,location:anchor?{
    line:Number(anchor[1]),endLine:anchor[2]?Number(anchor[2]):undefined
  }:undefined};
}
export const absolute=(path:string)=>/^(?:[a-z]:)?\//i.test(path);

export function workspacePath(path:string,root:RootInfo) {
  for (const dir of [root.path,root.project_path]) {
    if(!dir)continue;
    const prefix=dir.replaceAll('\\','/').replace(/\/?$/,'/');
    if(path.startsWith(prefix))return path.slice(prefix.length);
  }
  return path;
}

export function fullPath(path:string,root?:RootInfo) {
  if(!root || absolute(path))return path;
  const {separator}=root;
  return root.path+(root.path.endsWith(separator)?'':separator)+path.split('/').join(separator);
}
