import type {WorkspaceApi} from '../topics/AgentPicker';
import {workspaceRef} from '../../api/workspaceSnapshot';
export type ActivityDay={from_ms:number;to_ms:number;total_tokens:number|null;complete:boolean;turns:number};
export type DeviceActivity={id:string;name:string;report?:{days:ActivityDay[]}|null;error?:string|null};
export type GroupBy='none'|'agent'|'model';
export type ActivityReport={days:ActivityDay[];groups:{id:string;label:string|null;days:ActivityDay[]}[];devices:DeviceActivity[]};
export const presets=['today','lastSevenDays','lastThirtyDays','thisMonth','thisYear','lastYear'] as const;
export type Preset=typeof presets[number];
export type Period={from:number;to:number;preset:Preset|'customRange'};

// Use local midnights throughout. Adding 24 hours skips or repeats a date at DST changes.
export function shiftDay(at:number,offset:number){
  const day=new Date(at);
  return new Date(day.getFullYear(),day.getMonth(),day.getDate()+offset).getTime();
}
export function presetPeriod(preset:Preset,today:number):Period{
  const date=new Date(today),year=date.getFullYear();
  if(preset==='lastYear')return {preset,from:+new Date(year-1,0,1),to:+new Date(year,0,0)};
  const from=preset==='thisYear'?+new Date(year,0,1):preset==='thisMonth'?+new Date(year,date.getMonth(),1)
    :shiftDay(today,preset==='lastThirtyDays'?-29:preset==='lastSevenDays'?-6:0);
  return {preset,from,to:today};
}
export function dayBoundaries(from:number,to:number){
  const result=[from];
  while(from<=to){
    from=shiftDay(from,1);
    result.push(from);
  }
  return result;
}

export function readTokenActivity(api:WorkspaceApi,space:string,scope:string,boundaries:number[],group_by:GroupBy){
  const project=scope==='ALL'?undefined:workspaceRef(scope);
  return api<ActivityReport>('tokenActivity',{space,executor:project?.hostId,project_id:project?.id,boundaries_ms:boundaries,group_by});
}
