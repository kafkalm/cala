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
