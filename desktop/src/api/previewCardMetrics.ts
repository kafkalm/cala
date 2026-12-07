import type {Topic} from '../features/topics/topic';
// Static examples only; actual Host metrics always come from its snapshot.
export function previewCardMetrics(card:Topic){
  const device={device_type:card.project==='PRJ_HYDRA'?'desktop':'laptop',name:card.project==='PRJ_HYDRA'?'Mac mini':'MacBook Pro',state:card.id==='IDEA-205'?'offline':'online'};
  let total=0;
  const presentation={...card,sessions:card.sessions.map((session,index)=>{
    const input=4200+index*1300,output=1800+index*900;total+=input+output;
    return {...session,agent:index%2?'claude':'codex',model:index%2?'Claude Sonnet':'GPT-6.2',reasoning_effort:index%2?null:'high',timing:{elapsed_ms:192000+index*74000,running_ms:192000+index*74000,waiting_ms:session.status==='BLOCKED'?180000:0},usage:{input_tokens:input,output_tokens:output,cached_input_tokens:1200,total_tokens:input+output,complete:session.status==='DONE'},attention:session.status==='BLOCKED'?{kind:card.id==='TASK-408'?'approval':'question',title:card.id==='TASK-408'?'Review scaling budget':'Choose an approach'}:undefined};
  })};
  return {presentation,device,timing:{elapsed_ms:440000,running_ms:260000,waiting_ms:card.column==='HITL'?180000:0},usage:{total_tokens:total,complete:card.sessions.every(s=>s.status==='DONE')}};
}
