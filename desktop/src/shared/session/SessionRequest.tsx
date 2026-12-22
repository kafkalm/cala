import {uiText} from '../../i18n';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {scopedKey,offlineDrafts} from '../../api/offline';
import {useId,useState} from 'react';
import {LoaderCircle} from 'lucide-react';
import {approvalActions,type SessionReply} from './transcript';
export type Question={id:string;picker?:'ProjectPicker'|'AgentPicker';header?:string;text:string;mode:'text'|'single'|'multiple';allow_text:boolean;secret:boolean;options:{id:string;label:string;description?:string;preview?:string|null}[]};
export type Interaction={kind:'question';questions:Question[];blocking:boolean}|{kind:'approval';detail:unknown;actions:{id:string;label:string;effect?:'allow'|'deny'}[]};
export type SessionRequestData={id:string;interaction:Interaction};
function ApprovalDetail({detail,children}:{detail:unknown;children:React.ReactNode}){
  type ToolInput={command?:unknown;file_path?:unknown};
  const fields=detail as {
    reason?:unknown;command?:unknown;grantRoot?:string;tool_name?:unknown;input?:ToolInput;
    toolCall?:{title?:unknown;rawInput?:ToolInput};networkApprovalContext?:{host?:string;protocol?:string};
    permissions?:{network?:{enabled?:boolean};fileSystem?:unknown};additionalPermissions?:unknown;
  }|null;
  const network=fields?.networkApprovalContext;
  const target=network?.host&&[network.protocol,network.host].filter(Boolean).join(' · ');
  const input=fields?.input??fields?.toolCall?.rawInput;
  const permissions=fields?.permissions;
  const command=fields?.command??input?.command;
  const reason=fields?.reason;
  const heading=typeof reason==='string'&&reason.trim()?reason:
    command?uiText('approvalCommand'):permissions?.network?.enabled?uiText('networkAccess'):null;
  const context=[
    typeof detail==='string'?detail:null,target,fields?.toolCall?.title,fields?.tool_name,command,input?.file_path,fields?.grantRoot,
    permissions?.network?.enabled&&heading!==uiText('networkAccess')&&uiText('networkAccess'),
    permissions?.fileSystem&&JSON.stringify(permissions.fileSystem,null,2),
    fields?.additionalPermissions&&JSON.stringify(fields.additionalPermissions,null,2),
  ].filter((value):value is string=>typeof value==='string'&&Boolean(value.trim()));
  const summary=Array.from(new Set(context)).join('\n');
  const raw=<pre>{JSON.stringify(detail,null,2)}</pre>;
  const described=heading||summary;
  return <div className="approval-detail">
    {heading&&<div className="approval-heading">{heading}</div>}
    {summary?<pre>{summary}</pre>:!described&&raw}
    {children}
    {described&&typeof detail!=='string'&&<details className="request-source">
      <summary>{uiText('originalDetails')}</summary>{raw}
    </details>}
  </div>;
}
export function SessionRequest({request,respond,busy,verified=true,separateStop,submitLabel}:{submitLabel?:string;request:SessionRequestData;separateStop:boolean;respond:(r:SessionRequestData,v:SessionReply)=>Promise<void>;busy:boolean;verified?:boolean;}){
  const interaction=request.interaction,uid=useId();
  type Answers=Record<string,{option_ids:string[];text:string}>;
  const key=scopedKey('answer.'+request.id);
  const signature=JSON.stringify(interaction);
  const [submitting,setSubmitting]=useState('');
  const [answers,update]=useState<Answers>(()=>{
    const saved=JSON.parse(offlineDrafts()?.getItem(key)||'null');
    return saved?.signature===signature?saved.answers:{};
  });
  function setAnswers(value:Answers){
    update(value);
    const storage=offlineDrafts();
    if(storage&&interaction.kind==='question'){
      const safe=Object.fromEntries(interaction.questions.filter(q=>!q.secret&&value[q.id]).map(q=>[q.id,value[q.id]]));
      storage.setItem(key,JSON.stringify({signature,answers:safe}));
    }
  }
  if(!interaction)return null;
  async function submit(id:string,reply:SessionReply){
    setSubmitting(id);
    try{await respond(request,reply)}finally{setSubmitting('')}
  }
  const questions=interaction.kind==='question'?interaction.questions:[];
  const valid=questions.every(q=>{const a=answers[q.id];return a&&(a.option_ids.length>0||a.text.trim().length>0)});
  return <form tabIndex={-1} className="chat-approval session-request" data-request-id={request.id} aria-label={uiText('boardNeedsYou')} aria-busy={busy&&Boolean(submitting)} onKeyDown={e=>{if(e.key==='Enter'&&(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229))e.preventDefault()}} onSubmit={e=>{
    e.preventDefault();
    if(interaction.kind!=='question'||!valid||!verified||busy)return;
    void submit('question',{kind:'question',answers:questions.map(q=>({question_id:q.id,...(answers[q.id].option_ids.length?{option_ids:answers[q.id].option_ids}:{}),...(answers[q.id].text.trim()?{text:answers[q.id].text}:{})}))});
  }}>
    {interaction.kind==='approval'?<ApprovalDetail detail={interaction.detail}>
      <div className="chat-review-actions" onKeyDown={e=>{
        if(e.key!=='ArrowUp'&&e.key!=='ArrowDown')return;
        e.preventDefault();
        const row=e.target as HTMLButtonElement;
        const next=e.key==='ArrowUp'?row.previousElementSibling:row.nextElementSibling;
        if(next instanceof HTMLButtonElement)next.focus();
      }}>{approvalActions(interaction,separateStop).map((action,index)=>
        <button key={action.id} type="button" disabled={busy||!verified} value={action.id}
          data-decision={action.decision}
          aria-busy={submitting===action.id}
          onClick={()=>void submit(action.id,{kind:'approval',action_id:action.id})}>
          {submitting===action.id&&<LoaderCircle size={16} className="status-spin"/>}
          <span aria-hidden="true">{index+1}.</span><span>{action.label}</span>
        </button>
      )}</div>
    </ApprovalDetail>:<>
      {questions.map(q=>{const a=answers[q.id]||{option_ids:[],text:''};return <fieldset key={q.id} disabled={busy}><legend id={uid+q.id}>{q.text}</legend>
      {q.picker?<ChoicePicker hideLabel label={q.text} disabled={busy} value={a.option_ids[0]||''}
        items={q.options.map(o=>({value:o.id,label:o.label}))}
        onChange={id=>setAnswers({...answers,[q.id]:{text:'',option_ids:[id]}})}/>:q.options.map(o=><label className="session-question-option" key={o.id} htmlFor={uid+q.id+o.id}><input id={uid+q.id+o.id} type={q.mode==='multiple'?'checkbox':'radio'} name={request.id+q.id} checked={a.option_ids.includes(o.id)} onChange={()=>setAnswers({...answers,[q.id]:{text:q.mode==='single'?'':a.text,option_ids:q.mode==='single'?[o.id]:a.option_ids.includes(o.id)?a.option_ids.filter(id=>id!==o.id):[...a.option_ids,o.id]}})}/><span>{o.label}{o.description&&<small>{o.description}</small>}{o.preview&&<pre>{o.preview}</pre>}</span></label>)}
      {(q.allow_text||q.mode==='text')&&<input type={q.secret?'password':'text'} autoComplete="off" aria-labelledby={uid+q.id} name={q.id} placeholder={q.options.length?uiText('other'):undefined} value={a.text} onChange={e=>setAnswers({...answers,[q.id]:{option_ids:q.mode==='single'?[]:a.option_ids,text:e.target.value}})}/>}
    </fieldset>})}
      <div className="chat-review-actions"><button type="submit" disabled={busy||!verified||!valid} aria-busy={submitting==='question'}>
        {submitting==='question'&&<LoaderCircle size={16} className="status-spin"/>}
        <span>{submitLabel||uiText('submit')}</span>
      </button></div>
    </>}
  </form>;
}
