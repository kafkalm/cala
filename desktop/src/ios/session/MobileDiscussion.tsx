import {useState,type CSSProperties} from 'react';
import {ChevronLeft,ChevronRight,ChevronUp,Folder,Ellipsis} from 'lucide-react';
import {uiText} from '../../i18n';
import {Modal} from '../../ui/Modal';
import {AgentIcon} from '../../shared/topics/AgentPicker';
import {Conversation,DiscussionComposer,Standards,StartRace,currentCriteria,type DiscussionProps} from '../../shared/topics/Criteria';

export function MobileDiscussion(props:DiscussionProps){
  const {discussion,project,entries,title,fontSize,edit,busy,error}=props;
  const items=currentCriteria(discussion);
  const [sheet,open]=useState(false);
  const close=()=>{if(!busy)open(false)};
  return <section className="session-page race-discussion" data-expanded="true" aria-label={uiText('criteriaDiscuss')}
    style={{'--chat-size':fontSize+'px'} as CSSProperties}>
    <header className="session-header">
      <div className="mobile-session-heading">
        <button className="session-back" disabled={busy} onClick={props.close} aria-label={uiText('back')}><ChevronLeft size={22}/></button>
        <h1>{title}</h1>
        <button className="session-back" disabled={busy} onClick={edit} aria-label={uiText('edit')}><Ellipsis size={22}/></button>
      </div>
      <div className="mobile-session-context"><Folder size={14}/><span>{project}</span><span>{uiText('criteriaDiscuss')}</span></div>
    </header>
    <Conversation {...props} multiline/>
    {items.length>0&&<button className="discussion-open" disabled={busy} onClick={()=>open(true)}>
      {uiText('criteriaTitle')}　{uiText('criteriaCount',{count:items.length})}<ChevronUp size={16}/>
    </button>}
    <DiscussionComposer {...props} multiline/>
    {sheet&&<Modal className="entry-sheet discussion-sheet" aria-label={uiText('criteriaTitle')} onClose={close}>
      <header><h2>{uiText('criteriaTitle')}</h2><button disabled={busy} onClick={close}>{uiText('metricDone')}</button></header>
      <Standards items={items}/>
      <button className="discussion-roster" disabled={busy} onClick={edit}>
        <strong>{uiText('criteriaEntries')}</strong>
        {entries.slice(0,3).map(({agent},i)=><AgentIcon agent={agent.agent} key={i} size={18}/>)}
        {entries.length}<ChevronRight size={16}/>
      </button>
      {error&&<p role="alert">{error}</p>}
      <StartRace {...props}/>
    </Modal>}
  </section>;
}
