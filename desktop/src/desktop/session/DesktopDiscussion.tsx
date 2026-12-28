import type {CSSProperties} from 'react';
import {MessageSquare, X} from 'lucide-react';
import {uiText} from '../../i18n';
import {AgentIcon,agentNames} from '../../shared/topics/AgentPicker';
import {Conversation,DiscussionComposer,Standards,StartRace,Contestants,currentCriteria,type DiscussionProps} from '../../shared/topics/Criteria';

export function DesktopDiscussion(props:DiscussionProps) {
  const {discussion,objective,title,fontSize,edit,busy}=props;
  const {agent}=discussion;
  const items=currentCriteria(discussion);
  return <section className="session-page race-discussion" data-expanded="true" aria-label={uiText('criteriaDiscuss')}
    style={{'--chat-size':fontSize+'px'} as CSSProperties}
    onKeyDown={e=>{if(!busy&&e.key==='Escape'&&!e.nativeEvent.isComposing){e.stopPropagation();props.close()}}}>
    <header className="race-comparison-bar">
      <button className="session-back" disabled={busy} aria-label={uiText('chatClose')} onClick={props.close}><X size={17}/></button>
      <h1>{title}</h1><span>{uiText('criteriaDiscuss')}</span>
    </header>
    {objective&&objective!==title&&<div className="race-question"><MessageSquare size={15}/><span title={objective}>{objective}</span></div>}
    <div className="discussion-workspace">
      <div className="discussion-chat">
        <h2><AgentIcon agent={agent.agent} size={19}/>{agentNames[agent.agent]}<span>{uiText('acceptance')}</span></h2>
        <Conversation {...props}/><DiscussionComposer {...props}/>
      </div>
      <aside>
        <h2>{uiText('criteriaTitle')}{items.length>0&&<span>{uiText('criteriaCount',{count:items.length})}</span>}</h2>
        {items.length>0&&<Standards items={items}/>}
        <h2>{uiText('criteriaEntries')}<button type="button" disabled={busy} onClick={edit}>{uiText('edit')}</button></h2>
        <Contestants {...props}/>
        <footer><StartRace {...props}/></footer>
      </aside>
    </div>
  </section>;
}
