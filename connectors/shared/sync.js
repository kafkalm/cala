import {conflictingChannels} from './conversation.js';
import {qualified} from './routes.js';

// Only a deliberately mapped project can publish to a channel or its Space Base.
export async function syncBindings(chat,base,bindings,local){
  const sources=new Map([['local',local]]);
  const direct=chat.connection?await chat.remoteChannels():[];
  const conflicts=conflictingChannels(bindings,direct);
  for(const binding of direct)sources.set(binding.host,null);
  for(const project of local.projects){
    for(const host of Object.keys(chat.routes.mappings(project.id)))sources.set(host,null);
  }
  await Promise.all([...sources].map(async ([host,snapshot])=>{
    try{
      const remote=host!=='local';
      snapshot??=await chat.routes.request(host,'snapshot');
      const cursorKey=qualified(host,'cursor');
      const page=await chat.routes.request(host,'events?after='+(chat.state.get(cursorKey)||0));
      for(const e of page.events){
        const key='summary:'+qualified(host,e.task_id);
        if(e.kind==='started')chat.state.set(key,'');
        if(['completed','failed','interrupted'].includes(e.kind))chat.state.set(key,String(e.payload.summary||e.payload.error||e.payload.reason||'').slice(0,5000));
      }
      if(page.events.length)chat.state.set(cursorKey,page.next_cursor);
      for(const binding of direct.filter(b=>b.host===host&&!b.unavailable&&!conflicts.has(b.target))){
        try{await chat.sync(binding,snapshot,host,true)}catch(err){console.error('Remote channel',binding.target,err.message)}
      }
      for(const b of bindings){
        try{
          if(b.kind==='chat'){
            if(!conflicts.has(b.target) && local.projects.some(p=>p.id===b.project_id) && chat.routes.project(b.project_id,host))await chat.sync(b,snapshot,host);
          }else if(!remote)await base.sync(b,local);
          else for(const p of local.projects.filter(p=>p.space_id===b.space_id)){
            const project=chat.routes.project(p.id,host);
            if(project)await base.sync(b,snapshot,host,{project,anchor:p.id,name:p.name});
          }
        }catch(err){console.error('Connector binding',b.target,err.message)}
      }
    }catch(err){console.error('Executor sync',host,err.message)}
  }));
}
