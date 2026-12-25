import type {Renderer,Token} from 'marked';

export type RootInfo = {name:string;project?:string;device?:string;branch?:string|null;git?:boolean;path:string;project_path?:string;separator:string};

// Map local file and sandbox URLs before Markdown sanitization. Remote schemes stay URLs.
export function localHref(href:string) {
  return href.replace(/^(?:file:\/\/(?:localhost)?|sandbox:)(?=\/)/i,'').replace(/^\/(?=[a-z]:\/)/i,'');
}

export const isPicture=(name:string)=>/\.(png|jpe?g|gif|webp)$/i.test(name);

function githubReference(href:string,tokens:Token[]) {
  const [label]=tokens;
  if(tokens.length!==1 || (label.type!=='text' && label.type!=='codespan'))return;
  const ref=href.match(/^https?:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/(.+?)(?:[?#]|$)/i);
  if(!ref)return;
  const [,repo,path]=ref;
  const sha=path.match(/^(?:commit|pull\/\d+\/commits)\/([a-f0-9]{7,40})\/?$/i)?.[1];
  if(sha && (label.text===href || (/^[a-f0-9]{7,40}$/i.test(label.text) && sha.toLowerCase().startsWith(label.text.toLowerCase()))))
    return sha.slice(0,7);
  const number=path.match(/^(?:pull|issues)\/(\d+)\/?$/)?.[1];
  if(number && label.text===href)return repo+'#'+number;
}

export function renderFileLinks(renderer:Renderer,previewImages:boolean) {
  const link=renderer.link.bind(renderer);
  const image=renderer.image.bind(renderer);
  const shown=new Set<string>();
  renderer.image=token=>{
    const href=localHref(token.href);
    shown.add(href);
    return image({...token,href});
  };
  renderer.link=token=>{
    const href=localHref(token.href);
    if(/^https?:\/\//i.test(href)) {
      const short=githubReference(href,token.tokens);
      const html=short?link({...token,text:short,tokens:[{type:'text',raw:short,text:short}]}):link(token);
      return html.replace('<a ',`<a ${short?'class="github-ref" ':''}target="_blank" rel="noopener noreferrer" `);
    }
    // Agents sometimes include a download link after the same embedded image.
    if(previewImages && !shown.has(href) && !token.tokens.some(t=>t.type==='image')) {
      const file=fileLink(href);
      if(file && isPicture(file.name) && !file.location)
        return renderer.image({...token,type:'image',title:token.title??null});
    }
    return link({...token,href:href.replace(/^[a-z]:\//i,'/$&')});
  };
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

// Coalesce paths across all messages mounted together, without reading file contents.
export function batchFileChecks(check:(paths:string[])=>Promise<string[]>) {
  let pending=new Map<string,(exists:boolean)=>void>();
  const cache=new Map<string,Promise<boolean>>();
  async function flush(){
    const batch=pending;
    pending=new Map();
    const found=new Set(await check([...batch.keys()]).catch(()=>[]));
    for(const [path,resolve] of batch){
      if(!found.has(path))cache.delete(path);
      resolve(found.has(path));
    }
  }
  return (path:string)=>{
    let answer=cache.get(path);
    if(!answer){
      if(!pending.size)queueMicrotask(flush);
      answer=new Promise<boolean>(resolve=>pending.set(path,resolve));
      cache.set(path,answer);
    }
    return answer;
  };
}

export function chatPaths(text:string,inline:boolean){
  const matches=inline ? text.matchAll(/^\S(?:.*\S)?$/gu)
    : text.matchAll(/(?:^|(?<=[\s(\[{"'“（：，、]))[^\s<>"'“”。，；：！？、（）\[\]{}()]+/gu);
  const paths=[];
  for(const match of matches){
    const label=inline?match[0]:match[0].replace(/[.,;:!?]+$/,'');
    const href=label.replace(/:([1-9]\d*)(?::\d+)?$/,'#L$1');
    const name=href.split('#',1)[0];
    if(!/[\\/]|\.[a-z][\w+-]*$|^(?:Makefile|Dockerfile|README|LICENSE)$/i.test(name))continue;
    const file=fileLink(href);
    if(file)paths.push({start:match.index,label,href,path:file.path});
  }
  return paths;
}

export function linkChatPaths(root:HTMLElement,exists:(path:string)=>Promise<boolean>){
  const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
  let active=true;
  for(let node=walker.nextNode();node;node=walker.nextNode()){
    const parent=node.parentElement;
    if(!parent||parent.closest('a,pre,button,kbd,svg'))continue;
    const text=node as Text;
    const paths=chatPaths(text.data,!!parent.closest('code'));
    if(!paths.length)continue;
    void Promise.all(paths.map(item=>exists(item.path))).then(found=>{
      if(!active||!root.contains(text))return;
      // Work backwards so earlier offsets stay valid.
      for(let i=paths.length-1;i>=0;i--){
        if(!found[i])continue;
        const {start,label,href}=paths[i];
        const link=document.createElement('a');
        link.setAttribute('href',href);
        link.textContent=label;
        const target=text.splitText(start);
        target.splitText(label.length);
        target.replaceWith(link);
      }
    });
  }
  return ()=>{active=false};
}
