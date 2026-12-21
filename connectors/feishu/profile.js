import {readFile,rename,writeFile} from 'node:fs/promises';
import {join} from 'node:path';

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
    try{
      await writeFile(file+'.tmp',JSON.stringify(current),{mode:0o600});
      await rename(file+'.tmp',file);
    }catch{/* Keep serving the in-memory identity if the disk is unavailable. */}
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
