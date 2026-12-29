import {RaceChecks,checkState,checkText} from './RaceChecks';
import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Tabs } from '@base-ui/react/tabs';
import { ChevronRight, LayoutGrid, Pin, Search, X } from 'lucide-react';
import { workspaceError } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { uiText } from '../../i18n';
import { duration } from '../../i18n/format';
import { Modal } from '../../ui/Modal';
import { useSession, type SessionProps } from '../session/SessionFrame';
import { AgentIcon, useAgentAccess } from './AgentPicker';
import { raceAgentDescription as describe } from './CardExtensions';
import { RaceBadge, statusText } from './RaceRoster';
import { useRaceActions } from './RaceRound';
import { complete, raceAttention, raceStatus, type BoardRace } from './raceBoard';
import { entryLabel } from './raceDraft';
import type { ExecutionTask } from './TopicExecutionCard';

export type RaceView = {
  round: BoardRace;
  compare?: boolean;
  chatOnly?: boolean;
  checks?: boolean;
  index: number;
  select: (task: ExecutionTask, attention?: boolean) => void;
  adopted: (id: string, origin: DOMRect) => void;
};
export type RacePageProps = {
  session: SessionProps;
  view: RaceView;
  children: (tabs: React.ReactNode) => React.ReactNode;
};

export function useComparison({ session, view }: Pick<RacePageProps, 'session' | 'view'>, startInComparison: boolean) {
  const { round, index, select } = view;
  const { groups } = round;
  const [comparing, setComparing] = useState(
    Boolean(view.compare) || (!view.chatOnly && !view.checks && startInComparison && !session.attentionVisit),
  );
  const [directory, showDirectory] = useState(!!view.checks);
  const [condition,setCondition]=useState(view.checks&&round.race.acceptance&&round.race.roots.some(root=>checkState(round.race.acceptance!,root)!=='passed')?'pending':'all');
  const scroll=useRef(0);
  const [pinned, pin] = useState<number | undefined>(groups.length > 3 || !startInComparison ? 0 : undefined);
  const [previous, setPrevious] = useState(index === 0 ? 1 : 0);
  const [query, search] = useState('');
  const [filter, setFilter] = useState('all');
  const focusTab = useRef(false);
  const { api, attentionVisit } = session;
  // The same race remains mounted when the sidebar opens another view.
  useLayoutEffect(() => {
    if (view.compare) setComparing(true);
    else if (attentionVisit || view.checks) setComparing(false);
    if (view.checks) showDirectory(true);
  }, [session.openLayout, attentionVisit, view.compare, view.checks]);
  function choose(i: number, chat = false) {
    const group = groups[i];
    if (!group?.length) return;
    const attention = raceAttention(group);
    showDirectory(false);
    if (chat || attention) setComparing(false);
    if (index !== i) setPrevious(index);
    select(attention || group[0], !!attention);
  }
  const actions = useRaceActions({
    round, api, hostId: session.hostId || '', refresh: session.refresh,
  }, view.adopted);
  const other = previous !== index ? previous : index === 0 ? 1 : 0;
  // Focusing the other editor must not swap two unpinned panes.
  const pair = pinned == null ? [other, index].sort((a, b) => a - b) : [pinned, pinned === index ? other : index];
  return {
    ...view, session, comparing, setComparing, pair, pinned, pin, choose,
    directory, showDirectory, condition,setCondition,scroll,query, search, filter, setFilter, focusTab, actions,
    activate(i: number) {
      if (i === index) return;
      setPrevious(index);
      select(groups[i][0]);
    },
  };
}
type Comparison = ReturnType<typeof useComparison>;

export function ForkReview({state}: {state:Comparison}) {
  const {round:{race,groups},session:{related,api,refresh}}=state;
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const id=groups[0]?.[0]?.fork_from;
  const parent=id&&related?.tasks.find(t=>workspaceRef(t.id).id===id);
  if(!parent||!related||groups.filter(complete).length<2)return null;
  return <div className="fork-review">
    <button disabled={busy||parent.status!=='completed'} aria-busy={busy} onClick={async()=>{
      setBusy(true);setError('');
      try {
        const prompt=uiText('forkReview')+'\n`cala race get '+race.id+'` · `cala task read ID --last` · `cala task changes ID`';
        await api('reply',{id,prompt,expected_idle:true});
        related.openTask(parent.id);
        void refresh();
      }catch(e){setError(workspaceError(e));setBusy(false)}
    }}>{uiText(busy?'loading':'compareFork')}</button>
    {error&&<span role="alert">{error}</span>}
  </div>;
}

export function EntryTabs({ state }: { state: Comparison }) {
  const { round: { groups }, index, choose, pinned, showDirectory } = state;
  const selected = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!state.focusTab.current) return;
    state.focusTab.current = false;
    selected.current?.focus({ preventScroll: true });
  }, [index, state.focusTab]);
  useLayoutEffect(() => {
    selected.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [index]);
  return <div className="entry-switch">
    <Tabs.Root value={index} onValueChange={i => {
      state.focusTab.current = !!document.activeElement?.matches('[role=tab]:focus-visible');
      choose(Number(i));
    }}>
      <Tabs.List aria-label={uiText('raceEntries')}>
        {groups.map(([task], i) => {
          if (!task) return null;
          const { agent, name, full } = describe(task);
          const label = entryLabel(i);
          return <Tabs.Tab key={task.id} ref={index === i ? selected : undefined}
            value={i} title={full} aria-label={label + ' · ' + full} data-pinned={pinned === i && state.comparing}>
            <b>{label}</b><AgentIcon agent={agent} size={15}/><span>{name}</span>
            {raceAttention(groups[i]) && <i/>}
          </Tabs.Tab>;
        })}
      </Tabs.List>
    </Tabs.Root>
    <button className="entry-grid" aria-label={uiText('raceEntries')} aria-haspopup="dialog"
      onClick={() => showDirectory(true)}><LayoutGrid size={18}/></button>
  </div>;
}

const filters = ['all', 'needsYou', 'boardDone'] as const;

export function EntryDirectory({ state }: { state: Comparison }) {
  const { round: { groups }, index, pinned, choose, filter, setFilter, query, search } = state;
  const entries = groups.flatMap((group, i) => {
    if (!group.length) return [];
    const info = describe(group[0]);
    const attention = raceAttention(group);
    return [{ ...info, i, label: entryLabel(i), attention, status: raceStatus(group, attention) }];
  });
  const {race}=state.round;
  const {condition,setCondition,scroll}=state;
  const {acceptance}=race;
  const matches = entries.filter(item =>
    (!acceptance||condition==='all'||(condition==='pending'?checkState(acceptance,race.roots[item.i])!=='passed':checkState(acceptance,race.roots[item.i])===condition)) &&
    (filter === 'all' || (filter === 'needsYou' ? item.attention : item.status === 'completed')) &&
    (item.label + ' ' + item.full).toLowerCase().includes(query.trim().toLowerCase())
  );
  const count = entries.filter(item => item.attention).length;
  const list = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if(list.current&&scroll.current)list.current.scrollTop=scroll.current;
    else list.current?.querySelector('[aria-current=true]')?.scrollIntoView({ block: 'nearest' });
  }, [index]);
  return <div className="entry-directory">
    <label className="entry-search"><Search size={16}/>
      <input type="search" value={query} aria-label={uiText('searchModels')} placeholder={uiText('searchModels')}
        onChange={e => search(e.target.value)}/>
    </label>
    <Tabs.Root value={filter} onValueChange={value => setFilter(String(value))}>
      <Tabs.List aria-label={uiText('raceEntries')}>
        {filters.map(key => <Tabs.Tab key={key} value={key}>
          {uiText(key)}{key === 'needsYou' && count ? ' ' + count : ''}
        </Tabs.Tab>)}
      </Tabs.List>
    </Tabs.Root>
    {acceptance&&<label className="check-filter">{uiText('acceptance')}
      <select value={condition} onChange={e=>setCondition(e.target.value)}>
        <option value="all">{uiText('all')}</option><option value="pending">{uiText('review')}</option>
        {['checking','passed','failed','review'].map(key=><option key={key} value={key}>{checkText(key)}</option>)}
      </select></label>}
    <div className="entry-list" ref={list} onScroll={e=>{scroll.current=e.currentTarget.scrollTop}}>
      {matches.map(({ i, agent, title, second, full, attention, status }) =>
        <button key={i} aria-current={i === index} title={full} onClick={() => choose(i)}>
          <RaceBadge status={status} index={i}/>
          <AgentIcon agent={agent} size={17}/>
          <span><strong>{title}</strong>{second && <small>→ {second}</small>}
            {attention?<small className="entry-issue">{statusText(status)}</small>:acceptance&&<small>{checkText(checkState(acceptance,race.roots[i]))}</small>}</span>
          {pinned === i && <Pin size={14} fill="currentColor"/>}
        </button>)}
      {!matches.length && <p role="status">{uiText('noResults')}</p>}
    </div>
  </div>;
}

export function EntrySheet({ state }: { state: Comparison }) {
  const close = () => state.showDirectory(false);
  return state.directory && <Modal className="entry-sheet" aria-label={uiText('raceEntries')} onClose={close}>
    <header>{uiText('raceEntries')} · {state.round.groups.length}
      <button aria-label={uiText('back')} onClick={close}><X size={19}/></button>
    </header>
    <EntryDirectory state={state}/>
  </Modal>;
}

type Interaction = (props: SessionProps) => Parameters<typeof useSession>[1];

function RaceColumn({ state, i, interaction }: { state: Comparison; i: number; interaction: Interaction }) {
  const { round: { race, groups }, actions, index, pinned, pin, choose, session } = state;
  const group = groups[i], task = group[0];
  const props: SessionProps = {
    ...session,
    searchHit: session.task.id === race.roots[i] ? session.searchHit : undefined,
    task: { ...task, id: race.roots[i], topic_id: session.topic.id },
    raceAction: undefined, attentionVisit: 0, attentionRequest: undefined, cachedAttention: undefined,
  };
  const chat = useSession(props, interaction(props));
  const { agent, title, second, full } = describe(task);
  const attention = raceAttention(group);
  const status = raceStatus(group, attention);
  const time = task.timing?.elapsed_ms;
  const isPinned = pinned === i;
  const label = uiText(isPinned ? 'unpinEntry' : 'pinEntry', { value: entryLabel(i) });
  const closePanel = chat.toolsOpen ? chat.hideTools : () => chat.returnToMain(true);
  const panelTitle = uiText(chat.toolsOpen ? 'openTools' : 'sideChat');
  return <article className="comparison-entry" ref={chat.page} aria-label={entryLabel(i) + ' · ' + full}
    data-entry={entryLabel(i)} data-current={i === index} data-pinned={isPinned}
    onFocusCapture={e => { if (e.target.matches('textarea,input')) state.activate(i); }}>
    <header>
      <RaceBadge status={status} index={i}/>
      <AgentIcon agent={agent} size={19}/>
      <div className="entry-identity" title={full}><strong>{title}</strong>{second && <small>→ {second}</small>}</div>
      {!!time && <time>{duration(time)}</time>}
      {groups.length > 2 && <button className="entry-pin" title={label} aria-label={label} aria-pressed={isPinned}
        onClick={() => pin(isPinned ? undefined : i)}><Pin size={16} fill={isPinned ? 'currentColor' : 'none'}/></button>}
    </header>
    {chat.messages(chat.running)}
    {chat.verified&&race.acceptance&&<RaceChecks race={race} index={i} api={session.api} hostId={session.hostId||''} feedback={chat.raceFeedback}/>}
    <footer>
      {attention && attention !== task && <button className="entry-issue" onClick={() => choose(i, true)}>
        {statusText(status)}<ChevronRight size={15}/>
      </button>}
      {chat.verified && actions.choice(i, true)}
      {actions.notice(race.roots[i])}
    </footer>
    {chat.compose({ rows: 1 })}
    {chat.image}
    {(chat.toolsOpen || chat.showingSide) &&
      <Modal className="entry-file" aria-label={panelTitle} onClose={closePanel}>
        <header>{panelTitle}<button aria-label={uiText('back')} onClick={closePanel}><X size={18}/></button></header>
        {chat.toolsOpen ? chat.tools(chat.hideTools) : chat.sideChat}
      </Modal>}
  </article>;
}

export function RaceSessions({ state, indices, interaction }: {
  state: Comparison; indices: number[]; interaction: Interaction;
}) {
  const { session } = state;
  const agents = useAgentAccess(session.api, session.hostId || '', session.visible && !interaction(session).snapshotOnly);
  const paneInteraction: Interaction = props => ({ ...interaction(props), comparisonAgents: agents });
  return <div className="race-results">
    {indices.map(i => state.round.groups[i][0] &&
      <RaceColumn key={state.round.race.roots[i]} state={state} i={i} interaction={paneInteraction}/>)}
  </div>;
}
