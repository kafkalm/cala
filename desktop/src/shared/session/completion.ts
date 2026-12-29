// Only replace the token at a collapsed caret. Leave URLs, paths and email addresses alone.
export function tokenAt(value:string,caret:number){
  if(caret<0||/[\p{L}\p{N}_.:-]/u.test(value[caret]||''))return;
  const match=value.slice(0,caret).match(/(?:^|[\s（(，。；：]|(?<=[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]))([$/][\p{L}\p{N}_.:-]*|@"[^"\n]*|@[^\s@"，。；：]*)$/u);
  if(!match)return;
  const token=match[1];
  return {start:caret-token.length,end:caret,mark:token[0],query:token.slice(1)};
}

export function continuation(draft:string,prediction:string){
  if(draft.length>=prediction.length||!prediction.toLowerCase().startsWith(draft.toLowerCase()))return '';
  return prediction.slice(draft.length);
}

export type Choice={name:string;detail:string;insert:string;directory?:boolean};
// Only an initial, standalone /side is a command. Empty text opens the pane.
export function sideQuestion(draft:string){
  const message=draft.trim();
  if(/^\/side(?:\s|$)/.test(message))return message.slice(5).trim();
}

export function commandChoice(token:ReturnType<typeof tokenAt>,name:'clear'|'compact'|'side',label:string):Choice|undefined{
  if(token?.mark==='/'&&token.start===0&&name.startsWith(token.query))
    return {name,detail:label,insert:'/'+name};
}
export function isContextCommand(draft:string){
  const text=draft.trim();
  return text==='/clear'||text==='/compact';
}
export type NativeCommand={name:string;description?:string|null;hint?:string|null};
export function skillChoices(skills:{name:string;detail:string}[],query:string,agent:string,commands:NativeCommand[]=[]):Choice[]{
  const local=new Map(skills.map(skill=>[skill.name,skill]));
  const native=new Map<string,Choice>();
  for(const {name,description,hint} of commands){
    if(!name||native.has(name))continue;
    // Some agents expose a skill as /skill:name. Keep its advertised spelling.
    const key=name.replace(/^skill:/,'');
    const detail=[hint,description||local.get(key)?.detail].filter(Boolean).join(' · ');
    native.set(name,{name,detail,insert:'/'+name});
    local.delete(key);
  }
  const q=query.toLowerCase();
  const rank=(skill:typeof skills[number])=>{
    const name=skill.name.toLowerCase();
    return name===q?0:name.startsWith(q)?1:name.includes(q)?2:skill.detail.toLowerCase().includes(q)?3:4;
  };
  const files=[...local.values()].sort((a,b)=>a.name.localeCompare(b.name))
    .map(skill=>({...skill,insert:(agent==='codex'?'$':'/')+skill.name}));
  // Preserve the agent's order for equal matches, ahead of file-only skills.
  return [...native.values(),...files].filter(skill=>rank(skill)<4).sort((a,b)=>rank(a)-rank(b));
}

export function insertChoice(value:string,token:{start:number;end:number},choice:Choice){
  const tail=value.slice(token.end);
  const prefix=value.slice(0,token.start)+choice.insert+(choice.directory||/^\s/.test(tail)?'':' ');
  return {value:prefix+tail,caret:prefix.length};
}
