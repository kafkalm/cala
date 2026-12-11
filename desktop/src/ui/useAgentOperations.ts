import {useEffect,useRef,useState} from 'react';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
import type {AgentInstallation} from './InstallInfo';

type Operation = NonNullable<AgentInstallation['operation']>;

export function useAgentOperations(api:WorkspaceApi,hostId='') {
  const [rows,setAgents]=useState<AgentInstallation[]>([]);
  const [local,setLocal]=useState<Record<string,Operation>>({});
  const [pollError,setPollError]=useState('');
  const agents=rows.map(row=>local[row.id]?{...row,operation:local[row.id]}:row);
  const running=agents.some(agent=>agent.operation?.status==='running');
  const generation=useRef(0);

  useEffect(()=>{
    if(!running)return;
    let active=true;
    let timer:ReturnType<typeof setTimeout>;
    async function poll(){
      const started=generation.current;
      try{
        const result=await api<{agents:AgentInstallation[]}>('agentInstallations',{hostId});
        if(active&&started===generation.current){
          // Package managers briefly remove executables while replacing them.
          // Keep the row in its current section until the operation finishes.
          setAgents(previous=>result.agents.map(next=>{
            const current=previous.find(row=>row.id===next.id);
            return next.operation?.status==='running'&&current?{...current,operation:next.operation}:next;
          }));
          setPollError('');
        }
      }catch(error){
        if(active)setPollError(String(error));
      }
      if(active)timer=setTimeout(poll,2500);
    }
    timer=setTimeout(poll,1500);
    return ()=>{active=false;clearTimeout(timer)};
  },[api,hostId,running]);

  async function install(id:string,update=false,component?:string){
    const stage=update?'updating':'installing';
    setPollError('');
    setLocal(items=>({...items,[id]:{status:'running',component,stage}}));
    try{
      const operation=await api<Operation>(update?'updateAgent':'installAgent',{hostId,agent:id,component});
      // Discard polls started before this host acknowledged the operation.
      generation.current++;
      setAgents(items=>items.map(agent=>agent.id===id?{...agent,operation}:agent));
      setLocal(items=>{
        const next={...items};
        delete next[id];
        return next;
      });
    }catch(error){
      setLocal(items=>({...items,[id]:{status:'failed',component,stage,error:String(error)}}));
    }
  }
  return {agents,setAgents,install,pollError};
}
