import {nativeMobile} from '../../api/mobileHost';
import {scopedKey} from '../../api/mobileCache';
import React,{useId,useState} from 'react';
import {LoaderCircle} from 'lucide-react';
import type {SessionReply} from './transcript';
export type Question={id:string;header?:string;text:string;mode:'text'|'single'|'multiple';allow_text:boolean;secret:boolean;options:{id:string;label:string;description?:string;preview?:string|null}[]};
export type Interaction={kind:'question';questions:Question[];blocking:boolean}|{kind:'approval';detail:unknown;actions:{id:string;label:string}[]};
export type SessionRequestData={id:string;interaction:Interaction};
function ApprovalDetail({detail,zh}:{detail:unknown;zh:boolean}){
  if(typeof detail==='string')return <pre>{detail}</pre>;
  const fields=detail as {reason?:unknown;command?:unknown;toolCall?:{title?:unknown};tool_name?:unknown}|null;
  const context=[fields?.reason,fields?.command,fields?.toolCall?.title,fields?.tool_name].filter((value):value is string=>typeof value==='string'&&Boolean(value.trim()));
  const summary=Array.from(new Set(context)).join('\n');
  const raw=<pre>{JSON.stringify(detail,null,2)}</pre>;
  return summary?<><pre>{summary}</pre><details className="request-source"><summary>{zh?'原始详情':'Original details'}</summary>{raw}</details></>:raw;
}
export function SessionRequest({request,respond,busy,zh,verified=true}:{request:SessionRequestData;respond:(r:SessionRequestData,v:SessionReply)=>void;busy:boolean;verified?:boolean;zh:boolean}){
  const interaction=request.interaction,uid=useId();
  type Answers=Record<string,{option_ids:string[];text:string}>;
  const key=scopedKey('answer.'+request.id);
  const signature=JSON.stringify(interaction);
  const [submitting,setSubmitting]=useState('');
  const [answers,update]=useState<Answers>(()=>{
    if(!nativeMobile?.scope)return {};
    const saved=JSON.parse(localStorage.getItem(key)||'null');
    return saved?.signature===signature?saved.answers:{};
  });
  function setAnswers(value:Answers){
    update(value);
    if(nativeMobile?.scope&&interaction.kind==='question'){
      const safe=Object.fromEntries(interaction.questions.filter(q=>!q.secret&&value[q.id]).map(q=>[q.id,value[q.id]]));
      localStorage.setItem(key,JSON.stringify({signature,answers:safe}));
    }
  }
  if(!interaction)return null;
  const questions=interaction.kind==='question'?interaction.questions:[];
  const valid=questions.every(q=>{const a=answers[q.id];return a&&(a.option_ids.length>0||a.text.trim().length>0)});
  return <form tabIndex={-1} className="chat-approval session-request" data-request-id={request.id} aria-label={zh?'需要你':'Needs You'} aria-busy={busy&&Boolean(submitting)} onKeyDown={e=>{if(e.key==='Enter'&&(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229))e.preventDefault()}} onSubmit={e=>{
    e.preventDefault();
    if(!valid||!verified||busy)return;
    setSubmitting('question');
    respond(request,{kind:'question',answers:questions.map(q=>({question_id:q.id,...(answers[q.id].option_ids.length?{option_ids:answers[q.id].option_ids}:{}),...(answers[q.id].text.trim()?{text:answers[q.id].text}:{})}))});
  }}>
    {interaction.kind==='question'?questions.map(q=>{const a=answers[q.id]||{option_ids:[],text:''};return <fieldset key={q.id} disabled={busy}><legend id={uid+q.id}>{q.text}</legend>
      {q.options.map(o=><label className="session-question-option" key={o.id} htmlFor={uid+q.id+o.id}><input id={uid+q.id+o.id} type={q.mode==='multiple'?'checkbox':'radio'} name={request.id+q.id} checked={a.option_ids.includes(o.id)} onChange={()=>setAnswers({...answers,[q.id]:{text:q.mode==='single'?'':a.text,option_ids:q.mode==='single'?[o.id]:a.option_ids.includes(o.id)?a.option_ids.filter(id=>id!==o.id):[...a.option_ids,o.id]}})}/><span>{o.label}{o.description&&<small>{o.description}</small>}{o.preview&&<pre>{o.preview}</pre>}</span></label>)}
      {(q.allow_text||q.mode==='text')&&<input type={q.secret?'password':'text'} autoComplete="off" aria-labelledby={uid+q.id} name={q.id} placeholder={q.options.length?(zh?'其他…':'Other…'):undefined} value={a.text} onChange={e=>setAnswers({...answers,[q.id]:{option_ids:q.mode==='single'?[]:a.option_ids,text:e.target.value}})}/>}
    </fieldset>}):<ApprovalDetail detail={interaction.detail} zh={zh}/>}
    <div className="chat-review-actions">{interaction.kind==='approval'?interaction.actions.map(action=><button key={action.id} type="button" disabled={busy||!verified}
      data-primary={action.id==='accept'||undefined} onClick={()=>{setSubmitting(action.id);respond(request,{kind:'approval',action_id:action.id})}}>
      {busy&&submitting===action.id&&<LoaderCircle size={14} className="status-spin"/>}{action.label}
    </button>):<button type="submit" disabled={busy||!verified||!valid}>{busy&&submitting==='question'&&<LoaderCircle size={14} className="status-spin"/>}{zh?'提交':'Submit'}</button>}</div>
  </form>;
}
