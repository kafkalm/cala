export type ServiceTier = {id:string;name:string;description?:string};
export type SpeedOptions = {service_tiers?:ServiceTier[];default_service_tier?:string|null};
export type WindowOptions = {raw:number;auto_tokens?:number;percent:number;standard?:number|null};
type Capacity = {context_options?:WindowOptions};
export type ModelEntry = SpeedOptions & Capacity & {
  id: string; name: string; match_id?: string; is_default?: boolean; resolved_model?: string;
  reasoning_efforts?: string[]; accounts?: (SpeedOptions & Capacity & {id:string;reasoning_efforts:string[]})[];
};
export type SourceCatalog = {id:string; name:string; api:boolean; models:ModelEntry[]};
export type Offer = SpeedOptions & {provider:string; name:string; api:boolean; model:string; account?:string; levels:string[]};
export type ModelChoice = {id:string; name:string; offers:Offer[]; levels:string[]; isDefault:boolean};

export function modelChoices(catalogs:SourceCatalog[], accounts:Record<string,string>) {
  const choices=new Map<string,ModelChoice>();
  for(const source of catalogs) for(const m of source.models){
    const id=m.match_id||m.id;
    let choice=choices.get(id);
    if(!choice){
      choice={id,name:m.name||id,offers:[],levels:[],isDefault:!source.api&&!!m.is_default};
      choices.set(id,choice);
    }
    const levels=m.reasoning_efforts??[];
    for(const level of levels) if(!choice.levels.includes(level))choice.levels.push(level);
    const offer={provider:source.id,api:source.api,model:m.id,name:source.name,levels,service_tiers:m.service_tiers,default_service_tier:m.default_service_tier};
    if(m.accounts){
      for(const a of m.accounts)choice.offers.push({...offer,service_tiers:a.service_tiers,default_service_tier:a.default_service_tier,account:a.id,name:accounts[a.id]||source.name,levels:a.reasoning_efforts});
    }else choice.offers.push(offer);
  }
  return [...choices.values()];
}

export function matchingOffers(choice:ModelChoice|undefined, effort?:string, tier?:string){
  return choice?.offers.filter(o=>(!effort||o.levels.includes(effort))&&(!tier||supportsTier(o,tier)))??[];
}

// A source can be selected even before its catalog is available.
export function switchModelSource(provider_id:string,choice?:ModelChoice,effort?:string,tier?:string){
  const offers=choice?.offers.filter(o=>o.provider===provider_id)??[];
  const withEffort=offers.filter(o=>!effort||o.levels.includes(effort));
  const candidates=withEffort.length?withEffort:offers;
  const match=candidates.find(o=>!tier||supportsTier(o,tier));
  return {
    provider_id,
    model:(match??candidates[0])?.model,
    reasoning_effort:withEffort.length?effort:undefined,
    service_tier:match?tier:undefined,
  };
}

export function supportsTier(options:SpeedOptions,tier:string){
  return options.service_tiers?.some(t=>tier==='default'||t.id===tier)??false;
}

export function availableSpeeds(model?:Pick<ModelEntry,'accounts'|'service_tiers'|'default_service_tier'>,effort?:string):SpeedOptions{
  if(!model?.accounts)return model??{};
  const accounts=model.accounts.filter(a=>!effort||a.reasoning_efforts.includes(effort));
  const tiers=new Map<string,ServiceTier>();
  for(const a of accounts)for(const t of a.service_tiers??[])if(!tiers.has(t.id))tiers.set(t.id,t);
  return {service_tiers:[...tiers.values()],default_service_tier:accounts[0]?.default_service_tier};
}

// Until a pool has chosen an account, offer only sizes supported by every candidate.
export function availableWindow(model?:ModelEntry,effort?:string,tier?:string):WindowOptions|undefined {
  if(!model?.accounts||model.context_options)return model?.context_options;
  const eligible=model.accounts.filter(a=>(!effort||a.reasoning_efforts.includes(effort))&&(!tier||supportsTier(a,tier)));
  const first=eligible[0]?.context_options;
  if(!first||eligible.some(a=>!a.context_options))return;
  if(eligible.length===1)return first;
  return {raw:Math.min(...eligible.map(a=>a.context_options!.raw)),percent:first.percent,standard:first.standard};
}

export function windowChoices(options?:WindowOptions){
  if(!options)return [];
  const sizes=new Set([128000,200000,500000,1000000]);
  if(options.standard)sizes.add(options.standard);
  return [...sizes].filter(n=>n<options.raw).sort((a,b)=>a-b);
}

export function windowLabel(tokens:number){
  return tokens>=1000000?tokens/1000000+'M':tokens/1000+'k';
}

export function customWindow(input:string,options:WindowOptions){
  const digits=input.trim().replace(',','.');
  if(!/^\d+(?:\.\d{1,3})?$/.test(digits))return;
  const tokens=Math.round(Number(digits)*1000);
  if(tokens<options.raw&&Math.floor(tokens*options.percent/100)>0)return tokens;
}
