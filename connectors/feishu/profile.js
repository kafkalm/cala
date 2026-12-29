import {readFile,rename,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {read} from './setup-state.js';

async function saveProfile(file,value){
  try{
    await writeFile(file+'.tmp',JSON.stringify(value),{mode:0o600});
    await rename(file+'.tmp',file);
  }catch{/* Keep serving the in-memory cache if the disk is unavailable. */}
}

// The grant and the live connection run in the same worker. All clients of
// this host share its request, and a restart keeps the remaining cooldown.
export const profileInterval=5*60*1000;
const profiles=new Map();
export function botProfile(data,appId,feishu){
  const file=join(data,'feishu-profile.json');
  if(profiles.get(file)?.appId===appId)return profiles.get(file);
  const identity=Promise.withResolvers();
  let current,pending;
  async function update(requestedAt){
    if(!current){
      try{current=JSON.parse(await readFile(file,'utf8'))}catch{/* First run or expired cache. */}
      if(current?.app_id!==appId)current={app_id:appId};
      if(current.open_id)identity.resolve(current.open_id);
    }
    if(requestedAt<current.refresh_after)return;
    const now=Date.now();
    try{
      const {bot}=await feishu('/bot/v3/info');
      const name=bot?.app_name?.trim()||bot?.name?.trim();
      if(name)current.name=name;
      if(bot?.open_id){
        current.open_id=bot.open_id;
        identity.resolve(bot.open_id);
      }
      if(typeof bot?.avatar_url==='string')current.avatar_url=bot.avatar_url;
    }catch{/* Keep the previous profile and throttle failed attempts too. */}
    current.refresh_after=now+profileInterval;
    await saveProfile(file,current);
  }
  const profile={
    appId,
    get id(){return current?.open_id},
    identified:identity.promise,
    refresh(requestedAt=Date.now()){
      if(pending)return pending;
      if(requestedAt<current?.refresh_after)return;
      pending=update(requestedAt).finally(()=>{pending=undefined});
      return pending;
    }
  };
  profiles.set(file,profile);
  return profile;
}

const chatInterval=10*60*1000;
export function chatProfiles(data,feishu){
  const file=join(data,'feishu-chats.json');
  let cache,pending;
  try{cache=read(file)}catch{/* Rebuild an unreadable cache from bindings. */}
  if(!cache||typeof cache!=='object'||Array.isArray(cache))cache={};
  const attempts=new Map();
  let writing=Promise.resolve();
  function save(){
    writing=writing.then(()=>saveProfile(file,cache));
    return writing;
  }
  function record(id,name,avatar){
    if(!name?.trim())return false;
    cache[id]={name:name.trim(),avatar:avatar||cache[id]?.avatar,updated_at:Date.now()};
    return true;
  }
  function remember(id,name,avatar){
    if(record(id,name,avatar))return save();
  }
  async function update(ids){
    // Keep a slow or inaccessible group out of the main polling loop.
    for(let i=0;i<ids.length;i+=4){
      let changed=false;
      await Promise.all(ids.slice(i,i+4).map(async id=>{
        attempts.set(id,Date.now());
        try{
          const info=await feishu('/im/v1/chats/'+encodeURIComponent(id));
          if(record(id,info?.name,info?.avatar))changed=true;
        }catch{/* Keep the previous name and retry after the cooldown. */}
      }));
      if(changed)await save();
    }
  }
  return {remember,refresh({bindings,remote_projects=[]}){
    if(pending)return pending;
    const ids=new Set(bindings.filter(b=>b.kind==='chat').map(b=>b.target));
    for(const p of remote_projects)for(const id of p.groups)ids.add(id);
    const cutoff=Date.now()-chatInterval;
    const due=[...ids].filter(id=>!(attempts.get(id)>cutoff)&&!(cache[id]?.name&&cache[id].updated_at>cutoff));
    if(due.length)pending=update(due).finally(()=>{pending=undefined});
    return pending;
  }};
}
