export type FeishuGroup = {target:string; name:string; avatar?:string|null};
export type GroupPage = {groups:FeishuGroup[]; cursor?:string|null};

export function groupOptions(groups:FeishuGroup[], query:string, pinned:string[], excluded:string[]) {
  const search=query.trim().toLowerCase(), project=new Set(pinned), hidden=new Set(excluded);
  const names=new Set<string>(), duplicates=new Set<string>();
  for(const {name} of groups) {
    if(names.has(name)) duplicates.add(name);
    names.add(name);
  }
  return groups.filter(({target,name})=>!hidden.has(target)&&
    (!search||name.toLowerCase().includes(search)||target.toLowerCase().includes(search)))
    .map(group=>({...group,project:project.has(group.target),duplicate:duplicates.has(group.name)}))
    .sort((a,b)=>Number(b.project)-Number(a.project));
}

export function toggleGroups(selected:FeishuGroup[], choices:FeishuGroup[]) {
  const targets=new Set(selected.map(group=>group.target));
  const missing=choices.filter(group=>!targets.has(group.target));
  if(missing.length)return [...selected,...missing];
  const remove=new Set(choices.map(group=>group.target));
  return selected.filter(group=>!remove.has(group.target));
}

export async function saveGroups(groups:FeishuGroup[], save:(target:string)=>Promise<unknown>) {
  const saved:FeishuGroup[]=[], failed:FeishuGroup[]=[];
  let error:unknown;
  // Keep writes ordered on the same connection, including when the bot is on a peer.
  for(const group of groups) {
    try {
      await save(group.target);
      saved.push(group);
    } catch(e) {
      error??=e;
      failed.push(group);
    }
  }
  return {saved,failed,error};
}
