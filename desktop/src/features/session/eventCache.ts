import type {WorkspaceApi} from '../topics/AgentPicker';
import type {SessionEvent} from './transcript';
type Cache={cursor:number;tasks:Map<string,SessionEvent[]>;pending?:Promise<void>};
const hosts=new Map<string,Cache>();
// One incremental stream per executor. Switching Tasks reuses rich events, not text-only history.
export async function readTaskEvents(api:WorkspaceApi,hostId:string,taskId:string){
 let cache=hosts.get(hostId);if(!cache){cache={cursor:0,tasks:new Map()};hosts.set(hostId,cache)}
 const store=cache;
 if(!store.pending){store.pending=(async()=>{let batch:{events:SessionEvent[];next_cursor:number};do{batch=await api('events',{after:store.cursor});const incoming=new Map<string,SessionEvent[]>();for(const event of batch.events){if(event.id<=store.cursor)continue;const rows=incoming.get(event.task_id)||[];rows.push(event);incoming.set(event.task_id,rows)}for(const [id,rows] of incoming)store.tasks.set(id,[...(store.tasks.get(id)||[]),...rows]);store.cursor=batch.next_cursor;}while(batch.events.length===500)})().finally(()=>{store.pending=undefined})}
 await store.pending;return store.tasks.get(taskId)||[];
}
export function cachedTaskEvents(hostId:string,taskId:string){return hosts.get(hostId)?.tasks.get(taskId)||[]}
