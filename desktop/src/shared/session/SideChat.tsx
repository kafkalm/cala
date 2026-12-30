import { matches } from '../shortcuts';
import {useEffect,useLayoutEffect,useRef,useSyncExternalStore,useMemo} from 'react';
import {Tabs} from '@base-ui/react/tabs';
import {ArrowUp,GitBranch,LoaderCircle,MessageSquare,Square,X} from 'lucide-react';
import {uiText} from '../../i18n';
import {sideConversation} from './sideConversation';
import type {WorkspaceApi} from '../../api/workspace';
import {SessionTranscript,type ContentProps} from './SessionContent';
import type {ChatEntry} from './transcript';

export function useSideChat(api:WorkspaceApi,id:string,key:string,agent:string){
  const chat=useMemo(()=>sideConversation(api,id,key),[api,id,key]);
  const {turns:completed,draft,error,request}=useSyncExternalStore(chat.subscribe,chat.snapshot);
  const turns=useMemo(()=>request?[...completed,request]:completed,[completed,request]);
  const ask=(prompt:string,fromMain=false)=>chat.ask(prompt,agent,fromMain);
  return {turns,draft,setDraft:chat.setDraft,error,ask,pending:!!request,stop:chat.stop,refresh:chat.refresh};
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
  const {turns,pending,draft,setDraft,ask,stop,error,refresh}=chat;
  useEffect(()=>{
    if(!visible)return;
    const read=()=>{if(!document.hidden)void refresh()};
    read();
    document.addEventListener('visibilitychange',read);
    window.addEventListener('online',read);
    return ()=>{
      document.removeEventListener('visibilitychange',read);
      window.removeEventListener('online',read);
    };
  },[visible,refresh]);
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
  const entries=useMemo(()=>turns.flatMap<ChatEntry>(({id,agent,question,sent_at,answer,answered_at},i)=>{
    const row:ChatEntry={id:'q'+(id??i),kind:'user',text:question,sentAt:sent_at};
    return answer?[row,{id:'a'+(id??i),kind:'assistant',agent:agent||undefined,text:answer,sentAt:answered_at}]:[row];
  }),[turns]);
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
