import { Fragment, useLayoutEffect, useRef } from 'react';
import { ArrowUp, ChevronDown, LoaderCircle, Square } from 'lucide-react';
import { uiText } from '../../i18n';
import { VoiceInput } from '../session/VoiceInput';
import { AgentIcon, AgentPicker, agentNames, type AgentSelection, type AgentOptions } from './AgentPicker';
import { entryLabel, type RaceEntry } from './raceDraft';
import type { WorkspaceApi } from '../../api/workspace';

export type Criterion = {title:string; description:string};
export type Proposal = {base:string; message:string; criteria:Criterion[]};
export type Exchange = Omit<Proposal,'base'> & {user:string};
export type Discussion = {
  context:string; agent:AgentSelection; history:Exchange[]; feedback:string; base?:string;
};

export type DiscussionProps = {
  title:string; project:string; objective:string; fontSize:string;
  entries:RaceEntry[]; team:boolean; discussion:Discussion;
  busy:boolean; thinking:boolean; error:string; blocked:boolean;
  close:()=>void;edit:()=>void; change:(value:string)=>void; send:()=>void; cancel:()=>void;
  confirm:()=>void; voiceSettings:()=>void;
};

export function CriteriaPicker({api,hostId,options,agent,busy,choose,begin,blocked}:{
  api:WorkspaceApi;hostId:string;options:AgentOptions;agent?:AgentSelection;busy:boolean;
  choose:(agent?:AgentSelection)=>void;begin:(agent:AgentSelection)=>void;blocked:boolean;
}) {
  const ids=options.agents?.filter(a=>a.capabilities.race_acceptance&&options.installed.ids?.includes(a.id)).map(a=>a.id);
  if(!agent) return ids?.length ? <button type="button" className="race-add discuss-first" disabled={blocked}
    onClick={()=>begin({agent:ids[0]})}>{uiText('draftCriteria')}</button>:null;
  return <AgentPicker api={api} hostId={hostId} installed={{ids}} openAbove disabled={busy}
    label={uiText('acceptance')} value={agent} onChange={choose} off={()=>choose()}
    triggerContent={<span className="criteria-selection"><span>{uiText('acceptance')}</span>
      <AgentIcon agent={agent.agent} size={16}/><strong>{agent.model||agentNames[agent.agent]}</strong><ChevronDown size={14}/></span>}/>;
}

export function currentCriteria(discussion:Discussion) {
  return discussion.history.at(-1)?.criteria ?? [];
}

export function Conversation({discussion,thinking,busy,error,send,multiline=false}:DiscussionProps&{multiline?:boolean}) {
  const chat=useRef<HTMLDivElement>(null);
  const {history,feedback,agent}=discussion;
  useLayoutEffect(()=>{
    const scroll=chat.current!;
    scroll.scrollTop=scroll.scrollHeight;
  },[history,thinking,error]);
  const author=multiline&&<div className="chat-author"><AgentIcon agent={agent.agent} size={16}/>{agentNames[agent.agent]}</div>;
  return <div className="session-scroll" ref={chat}>
    <div className="session-transcript" role="log">
      {history.map(({user,message},i)=><Fragment key={i}>
        {user&&<div className="chat-message chat-user"><p>{user}</p></div>}
        <div className="chat-message chat-assistant">{author}<p>{message}</p></div>
      </Fragment>)}
      {thinking&&feedback&&<div className="chat-message chat-user"><p>{feedback}</p></div>}
      {thinking&&<div className="criteria-loading" role="status"><LoaderCircle size={16} className="spin"/>{uiText('criteriaThinking')}</div>}
      {error&&<p className="session-error" role="alert">{error}</p>}
      {!busy&&!discussion.base&&<button className="discussion-retry" onClick={send}>{uiText('retry')}</button>}
    </div>
  </div>;
}

export function DiscussionComposer({discussion,busy,thinking,change,send,cancel,voiceSettings,multiline=false}:DiscussionProps&{multiline?:boolean}){
  const input=useRef<HTMLTextAreaElement>(null);
  const text=discussion.feedback;
  useLayoutEffect(()=>{
    if(!multiline&&!busy)input.current?.focus({preventScroll:true});
  },[busy,multiline]);
  return <div className="session-compose-wrap">
    <form className="session-compose" onSubmit={event=>{event.preventDefault();if(!busy&&text.trim())send()}}>
      <textarea rows={1} ref={input} aria-label={uiText('chatMessage')} placeholder={uiText('chatMessage')}
        value={thinking?'':text} onChange={event=>change(event.target.value)} readOnly={busy}
        onKeyDown={e=>{
          if(e.key!=='Enter'||e.nativeEvent.isComposing||e.shiftKey||multiline&&!(e.ctrlKey||e.metaKey))return;
          e.preventDefault();
          if(!e.repeat&&!busy&&text.trim())send();
        }}/>
      <div className="session-send-actions">
        <VoiceInput compact onSetup={voiceSettings} disabled={busy} deviceId={localStorage.getItem('cala.voice.microphone')||''}
          onText={value=>change([text,value].filter(Boolean).join(' '))}/>
        {thinking?<button type="button" className="chat-stop" aria-label={uiText('stop')} onClick={cancel}><Square size={15}/></button>:
          <button type="submit" className="chat-send" aria-label={uiText('chatSend')} disabled={busy||!text.trim()}><ArrowUp size={18}/></button>}
      </div>
    </form>
  </div>;
}

export function Standards({items}:{items:Criterion[]}) {
  return <ol className="discussion-standards">{items.map(({title,description},i)=><li key={i}><span>{i+1}</span><div><strong>{title}</strong><p>{description}</p></div></li>)}</ol>;
}

export function Contestants({entries,team}:Pick<DiscussionProps,'entries'|'team'>){
  return <ol className="discussion-entries">{entries.map((row,i)=><li key={i}>
    <span className="race-letter">{entryLabel(i)}</span>
    {(team?[row.agent,row.worker]:[row.agent]).map((choice,n)=><span className="discussion-agent" key={n}>
      <AgentIcon agent={choice.agent} size={16}/>
      <span>{[agentNames[choice.agent]||choice.agent,choice.model,choice.reasoning_effort,choice.service_tier].filter(Boolean).join(' · ')}</span>
    </span>)}
  </li>)}</ol>;
}

export function StartRace({busy,thinking,confirm,blocked}: DiscussionProps){
  const starting=busy&&!thinking;
  return <button type="button" className="settings-primary discussion-start" disabled={blocked} aria-busy={starting} onClick={confirm}>
    {starting&&<LoaderCircle className="spin" size={16}/>}
    {uiText(starting?'startingRace':'criteriaConfirm')}
  </button>;
}
