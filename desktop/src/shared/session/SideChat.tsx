import { matches } from '../shortcuts';
import {useLayoutEffect,useRef,useSyncExternalStore,useMemo} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {ArrowUp,GitBranch,LoaderCircle,MessageSquare,Square,X} from 'lucide-react';
import {uiText} from '../../i18n';
import {newId} from '../../ui/newId';
import {workspaceError} from '../../api/workspace';
import type {WorkspaceApi} from '../../api/workspace';
import {SessionTranscript,type ContentProps} from './SessionContent';
import type {ChatEntry} from './transcript';

type Answer={running:true}|{text:string}|{error:string};
type SideTurn={agent?:string;question:string;sentAt:string;answer?:string;answeredAt?:string};

type Conversation={turns:SideTurn[];draft:string;error:string;request?:string};

function conversation(key:string){
  const draftKey=key+'.draft';
  let state:Conversation={turns:[],draft:'',error:''};
  try{
    const saved=localStorage.getItem(key);
    if(saved)state.turns=JSON.parse(saved);
    state.draft=localStorage.getItem(draftKey)??'';
  }catch{}
  const listeners=new Set<()=>void>();
  function release(){
    if(!listeners.size&&!state.request)chats.delete(key);
  }
  const store={
    snapshot:()=>state,
    subscribe:(listener:()=>void)=>{
      chats.set(key,store);
      listeners.add(listener);
      return ()=>{listeners.delete(listener);release()};
    },
    update(change:Partial<Conversation>){
      state={...state,...change};
      const {turns,draft,request}=state;
      // If the app quits during a request, recover the question as editable text.
      const text=request?restore(turns.at(-1)!.question,draft):draft;
      try{
        if(change.turns&&!request)localStorage.setItem(key,JSON.stringify(turns));
        if(text)localStorage.setItem(draftKey,text);
        else localStorage.removeItem(draftKey);
      }catch{}
      listeners.forEach(listener=>listener());
      release();
    },
  };
  return store;
}
function restore(question:string,draft:string){return [question,draft].filter(Boolean).join('\n\n')}
const chats=new Map<string,ReturnType<typeof conversation>>();

export function useSideChat(api:WorkspaceApi,id:string,key:string,agent:string){
  const chat=useMemo(()=>chats.get(key)??conversation(key),[key]);
  const {turns,draft,error,request}=useSyncExternalStore(chat.subscribe,chat.snapshot);
  function stop(message=''){
    const current=chat.snapshot();
    chat.update({turns:current.turns.slice(0,-1),request:undefined,error:message,
      draft:restore(current.turns.at(-1)!.question,current.draft)});
  }
  async function ask(prompt:string,fromMain=false){
    if(!prompt.trim()||chat.snapshot().request)return;
    const request=newId(),params={id,request};
    const question={agent,question:prompt,sentAt:new Date().toISOString()};
    chat.update({request,turns:[...turns,question],error:'',draft:fromMain?draft:''});
    try{
      const history=turns.map(t=>[t.question,t.answer]);
      await api('sideAsk',{...params,prompt,history});
      while(chat.snapshot().request===request){
        const response=await api<Answer>('sideStatus',params);
        if(chat.snapshot().request!==request)return;
        if('error' in response)throw Error(response.error);
        if('text' in response){
          chat.update({request:undefined,turns:[...turns,{...question,answer:response.text,answeredAt:new Date().toISOString()}]});
          return;
        }
        await new Promise(resolve=>setTimeout(resolve,600));
      }
    }catch(e){
      if(chat.snapshot().request===request)stop(workspaceError(e));
    }finally{
      void api('sideStop',params).catch(()=>{});
    }
  }
  return {turns,draft,setDraft:(draft:string)=>chat.update({draft}),error,ask,pending:!!request,stop};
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
  chat:ReturnType<typeof useSideChat>;agent:string;visible:boolean;inTool?:boolean;
};
export function SideChat({multiline,chat,agent,visible,inTool,...props}:Props){
  const {turns,pending,draft,setDraft,ask,stop,error}=chat;
  const field=useRef<HTMLTextAreaElement>(null),scroll=useRef<HTMLDivElement>(null);
  const stick=useRef(true);
  const lastComposition=useRef(-Infinity);
  useLayoutEffect(()=>{
    if(visible&&inTool)field.current?.focus({preventScroll:true});
  },[visible,inTool]);
  useLayoutEffect(()=>{
    const node=scroll.current;
    if(node&&visible&&(pending||stick.current))node.scrollTop=node.scrollHeight;
  },[turns,visible]);
  const entries:ChatEntry[]=turns.flatMap(({agent,question,sentAt,answer,answeredAt},i)=>{
    const row:ChatEntry={id:'q'+i,kind:'user',text:question,sentAt};
    return answer?[row,{id:'a'+i,kind:'assistant',agent,text:answer,sentAt:answeredAt}]:[row];
  });
  function submit(){
    if(!pending){
      stick.current=true;
      void ask(draft);
      if(!multiline)field.current?.focus({preventScroll:true});
    }
  }
  return <aside className="side-chat" aria-label={uiText('sideChat')} hidden={!visible}>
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
        <textarea ref={field} rows={inTool?2:1} aria-label={uiText('sideChat')} placeholder={uiText('chatMessage')}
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
