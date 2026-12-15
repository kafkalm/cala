type Catalog={status:string;models:{id:string;name:string;resolved_model?:string;reasoning_efforts?:string[];default_reasoning_effort?:string;is_default?:boolean}[]};
export type ProviderOption={id:string;name:string;builtin?:boolean;kind?:string};

const lifetime=5*60_000;
type Entry<T>={request:Promise<T>;value?:T;expires:number};

// Closing a picker detaches its listener. Another picker can still use the same request.
function pickerCache<T>(usable:(value:T)=>boolean){
  const entries=new Map<string,Entry<T>>();
  function read(key:string,load:()=>Promise<T>){
    const now=Date.now();
    for(const [id,entry] of entries)if(entry.expires<=now)entries.delete(id);
    const hit=entries.get(key);
    if(hit)return hit;
    const entry:Entry<T>={request:load(),expires:Infinity};
    entries.set(key,entry);
    function discard(){if(entries.get(key)===entry)entries.delete(key)}
    entry.request.then(value=>{
      if(!usable(value))return discard();
      entry.value=value;
      entry.expires=Date.now()+lifetime;
    },discard);
    return entry;
  }
  return {read,clear:()=>entries.clear()};
}

export type PickerCache<T>=ReturnType<typeof pickerCache<T>>;
export const pickerModels=pickerCache<Catalog>(data=>data.status==='available'&&data.models.length>0);
export const pickerProviders=pickerCache<ProviderOption[]>(providers=>providers.length>0);

const catalogChanges=new Set([
  'createProvider','updateProvider','deleteProvider','loginProvider',
  'installAgent','updateAgent','agentExecutable','loginCodexAccount','reorderAccounts',
  'loginSubscriptionAccount','removeSubscriptionAccount','reorderSubscriptionAccounts',
]);
export function invalidatePicker(action:string){
  if(!catalogChanges.has(action))return;
  pickerModels.clear();
  pickerProviders.clear();
}
