import type {WorkspaceApi} from '../topics/AgentPicker';
import {workspaceRef} from '../../api/workspaceSnapshot';
export type ActivityDay={from_ms:number;to_ms:number;total_tokens:number|null;complete:boolean;turns:number};
export type DeviceActivity={id:string;name:string;report?:{days:ActivityDay[]}|null;error?:string|null};
export type GroupBy='none'|'agent'|'model';
export type ActivityReport={days:ActivityDay[];groups:{id:string;label:string|null;days:ActivityDay[]}[];devices:DeviceActivity[]};
// Construct local midnights independently: a day is not always 24 hours.
export function yearBoundaries(year:number){
  const result:number[]=[];
  for(let date=new Date(year,0,1);date.getFullYear()===year;date=new Date(year,0,result.length+1))result.push(date.getTime());
  result.push(new Date(year+1,0,1).getTime());
  return result;
}

export function readTokenActivity(api:WorkspaceApi,space:string,scope:string,boundaries:number[],group_by:GroupBy){
  const project=scope==='ALL'?undefined:workspaceRef(scope);
  return api<ActivityReport>('tokenActivity',{space,executor:project?.hostId,project_id:project?.id,boundaries_ms:boundaries,group_by});
}
