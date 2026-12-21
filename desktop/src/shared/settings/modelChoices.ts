export type ModelEntry = {
  id: string; name: string; match_id?: string; is_default?: boolean; resolved_model?: string;
  reasoning_efforts?: string[]; accounts?: {id:string;reasoning_efforts:string[]}[];
};
export type SourceCatalog = {id:string; name:string; api:boolean; models:ModelEntry[]};
export type Offer = {provider:string; name:string; api:boolean; model:string; account?:string; levels:string[]};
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
    const offer={provider:source.id,api:source.api,model:m.id,name:source.name,levels};
    if(m.accounts){
      for(const a of m.accounts)choice.offers.push({...offer,account:a.id,name:accounts[a.id]||source.name,levels:a.reasoning_efforts});
    }else choice.offers.push(offer);
  }
  return [...choices.values()];
}

export function matchingOffers(choice:ModelChoice|undefined, effort?:string){
  return choice?.offers.filter(o=>!effort||o.levels.includes(effort))??[];
}
