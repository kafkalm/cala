import React,{useId,useState} from 'react';
import type {SessionReply} from './transcript';
export type Question={id:string;header?:string;text:string;mode:'text'|'single'|'multiple';allow_text:boolean;secret:boolean;options:{id:string;label:string;description?:string;preview?:string|null}[]};
export type Interaction={kind:'question';questions:Question[];blocking:boolean}|{kind:'approval';detail:unknown;actions:{id:string;label:string}[]};
export type SessionRequestData={id:string;interaction:Interaction};
export function SessionRequest({request,respond,busy,zh}:{request:SessionRequestData;respond:(r:SessionRequestData,v:SessionReply)=>void;busy:boolean;zh:boolean}){
  const interaction=request.interaction,uid=useId();
  const [answers,setAnswers]=useState<Record<string,{option_ids:string[];text:string}>>({});
  if(!interaction)return null;
  const questions=interaction.kind==='question'?interaction.questions:[];
  const valid=questions.every(q=>{const a=answers[q.id];return a&&(a.option_ids.length>0||a.text.trim().length>0)});
  return <form tabIndex={-1} className="chat-approval session-request" aria-label={zh?'需要你':'Needs You'} onKeyDown={e=>{if(e.key==='Enter'&&e.nativeEvent.isComposing)e.preventDefault()}} onSubmit={e=>{e.preventDefault();if(valid)respond(request,{kind:'question',answers:questions.map(q=>({question_id:q.id,...(answers[q.id].option_ids.length?{option_ids:answers[q.id].option_ids}:{}),...(answers[q.id].text.trim()?{text:answers[q.id].text}:{})}))})}}>
    {interaction.kind==='question'?questions.map(q=>{const a=answers[q.id]||{option_ids:[],text:''};return <fieldset key={q.id} disabled={busy}><legend id={uid+q.id}>{q.text}</legend>
      {q.options.map(o=><label className="session-question-option" key={o.id} htmlFor={uid+q.id+o.id}><input id={uid+q.id+o.id} type={q.mode==='multiple'?'checkbox':'radio'} name={request.id+q.id} checked={a.option_ids.includes(o.id)} onChange={()=>setAnswers({...answers,[q.id]:{text:q.mode==='single'?'':a.text,option_ids:q.mode==='single'?[o.id]:a.option_ids.includes(o.id)?a.option_ids.filter(id=>id!==o.id):[...a.option_ids,o.id]}})}/><span>{o.label}{o.description&&<small>{o.description}</small>}{o.preview&&<pre>{o.preview}</pre>}</span></label>)}
      {(q.allow_text||q.mode==='text')&&<input type={q.secret?'password':'text'} autoComplete="off" aria-labelledby={uid+q.id} name={q.id} placeholder={q.options.length?(zh?'其他…':'Other…'):undefined} value={a.text} onChange={e=>setAnswers({...answers,[q.id]:{option_ids:q.mode==='single'?[]:a.option_ids,text:e.target.value}})}/>}
    </fieldset>}):<pre>{typeof interaction.detail==='string'?interaction.detail:JSON.stringify(interaction.detail,null,2)}</pre>}
    <div className="chat-review-actions">{interaction.kind==='approval'?interaction.actions.map(action=><button key={action.id} type="button" disabled={busy} onClick={()=>respond(request,{kind:'approval',action_id:action.id})}>{action.label}</button>):<button disabled={busy||!valid}>{zh?'提交':'Submit'}</button>}</div>
  </form>;
}
