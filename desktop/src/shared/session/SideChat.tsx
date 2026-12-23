import { matches } from '../shortcuts';
import {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {ArrowUp,GitBranch,LoaderCircle,MessageSquare,Minus,Square,X} from 'lucide-react';
import {uiText} from '../../i18n';
import {newId} from '../../ui/newId';
import {workspaceError} from '../../api/workspace';
import type {WorkspaceApi} from '../../api/workspace';
import {SessionTranscript,type ContentProps} from './SessionContent';
import type {ChatEntry} from './transcript';

type Answer={running:true}|{text:string}|{error:string};
type SideTurn={question:string;sentAt:string;answer?:string;answeredAt?:string};

export function useSideChat(api:WorkspaceApi,id:string){
  const [turns,setTurns]=useState<SideTurn[]>([]);
  const [draft,setDraft]=useState('');
  const [error,setError]=useState('');
  const current=useRef<string>(undefined);
  const pending=turns.length>0&&turns.at(-1)?.answer===undefined;
  useEffect(()=>()=>{current.current=undefined},[]);
  function restore(prompt:string){
    setDraft(value=>[prompt,value].filter(Boolean).join('\n\n'));
  }
  async function ask(prompt:string,fromMain=false){
    if(!prompt.trim()||current.current)return;
    const request=newId(),key={id,request};
    current.current=request;
    const question={question:prompt,sentAt:new Date().toISOString()};
    setTurns([...turns,question]);
    setError('');
    if(!fromMain)setDraft('');
    try{
      const history=turns.map(t=>[t.question,t.answer]);
      await api('sideAsk',{...key,prompt,history});
      while(current.current===request){
        const response=await api<Answer>('sideStatus',key);
        if(current.current!==request)return;
        if('error' in response)throw Error(response.error);
        if('text' in response){
          setTurns([...turns,{...question,answer:response.text,answeredAt:new Date().toISOString()}]);
          return;
        }
        await new Promise(resolve=>setTimeout(resolve,600));
      }
    }catch(e){
      if(current.current===request){
        setTurns(turns);
        restore(prompt);
        setError(workspaceError(e));
      }
    }finally{
      if(current.current===request)current.current=undefined;
      void api('sideStop',key).catch(()=>{});
    }
  }
  function stop(){
    current.current=undefined;
    restore(turns.at(-1)?.question||'');
    setTurns(turns.slice(0,-1));
  }
  function clear(){
    current.current=undefined;
    setDraft('');setError('');setTurns([]);
  }
  return {turns,draft,setDraft,error,ask,pending,stop,clear};
}

export function ChatSwitch({side,select,close}:{side:boolean;select:(side:boolean)=>void;close:()=>void}){
  return <div className="side-switch">
    <Tabs.Root value={side?'side':'main'} onValueChange={value=>select(value==='side')}>
      <Tabs.List aria-label={uiText('chatSession')}>
        <Tabs.Tab value="main"><MessageSquare size={15}/>{uiText('mainChat')}</Tabs.Tab>
        <Tabs.Tab value="side"><GitBranch size={15}/>{uiText('sideChat')}</Tabs.Tab>
      </Tabs.List>
    </Tabs.Root>
    <button type="button" className="session-back" aria-label={uiText('closeNamed',{name:uiText('sideChat')})} onClick={close}><X size={18}/></button>
  </div>;
}

type Props=ContentProps&{multiline?:boolean;
  chat:ReturnType<typeof useSideChat>;agent:string;visible:boolean;parallel:boolean;
  collapse:()=>void;close:()=>void;
};
export function SideChat({multiline,chat,agent,visible,parallel,collapse,close,...props}:Props){
  const {turns,pending,draft,setDraft,ask,stop,error}=chat;
  const field=useRef<HTMLTextAreaElement>(null),scroll=useRef<HTMLDivElement>(null);
  const stick=useRef(true);
  const lastComposition=useRef(-Infinity);
  useLayoutEffect(()=>{
    if(visible&&parallel)field.current?.focus({preventScroll:true});
  },[visible,parallel]);
  useLayoutEffect(()=>{
    const node=scroll.current;
    if(node&&visible&&(pending||stick.current))node.scrollTop=node.scrollHeight;
  },[turns,visible]);
  const entries:ChatEntry[]=turns.flatMap(({question,sentAt,answer,answeredAt},i)=>{
    const row:ChatEntry={id:'q'+i,kind:'user',text:question,sentAt};
    return answer?[row,{id:'a'+i,kind:'assistant',text:answer,sentAt:answeredAt}]:[row];
  });
  function submit(){
    if(!pending){
      stick.current=true;
      void ask(draft);
      if(!multiline)field.current?.focus({preventScroll:true});
    }
  }
  return <aside className="side-chat" aria-label={uiText('sideChat')} hidden={!visible}>
    {parallel&&<header className="side-heading">
      <GitBranch size={16}/><strong>{uiText('sideChat')}</strong>
      <button className="session-back" onClick={collapse} aria-label={uiText('collapse')} title={uiText('collapse')}><Minus size={16}/></button>
      <button className="session-back" onClick={close} aria-label={uiText('closeNamed',{name:uiText('sideChat')})} title={uiText('close')}><X size={16}/></button>
    </header>}
    <div className="session-scroll" ref={scroll} onScroll={e=>{
      const el=e.currentTarget;
      stick.current=el.scrollHeight-el.scrollTop-el.clientHeight<4;
    }}>
      <div className="session-transcript">
        <SessionTranscript entries={entries} agent={agent} {...props}/>
        {pending&&<span role="status" aria-label={uiText('loading')} className="side-thinking"><LoaderCircle size={16} className="status-spin"/></span>}
      </div>
    </div>
    <div className="session-compose-wrap">
      {error&&<p role="alert" className="session-error">{error}</p>}
      <form className="session-compose" onSubmit={e=>{e.preventDefault();submit()}}>
        <textarea ref={field} rows={parallel?2:1} aria-label={uiText('sideChat')} placeholder={uiText('chatMessage')}
          value={draft} onChange={e=>setDraft(e.target.value)}
          onCompositionEnd={e=>{lastComposition.current=e.timeStamp}}
          onKeyDown={e=>{
            if(e.nativeEvent.isComposing||e.nativeEvent.keyCode===229){e.stopPropagation();return}
            if(multiline ? e.key==='Enter'&&!e.shiftKey&&(e.ctrlKey||e.metaKey) : matches('send',e)){
              e.preventDefault();
              if(!e.repeat&&e.timeStamp-lastComposition.current>50)submit();
            }
          }}/>
        <div className="session-compose-actions">
          <div className="session-send-actions">
            <button type={pending?'button':'submit'} className={pending?'chat-stop':'chat-send'}
              disabled={!pending&&!draft.trim()} aria-label={uiText(pending?'chatStop':'chatSend')}
              onPointerDown={e=>{if(e.pointerType==='touch'&&document.activeElement===field.current)e.preventDefault()}}
              onClick={pending?e=>{e.preventDefault();stop();if(!multiline)field.current?.focus()}:undefined}>
              <ArrowUp size={20}/><Square size={13} fill="currentColor"/>
            </button>
          </div>
        </div>
      </form>
    </div>
  </aside>;
}
