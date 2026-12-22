import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Tabs } from '@base-ui/react/tabs';
import { ChevronRight, LayoutGrid, LoaderCircle, Pin, Search, X } from 'lucide-react';
import { uiText } from '../../i18n';
import { duration } from '../../i18n/format';
import { Modal } from '../../ui/Modal';
import { useSessionFile, type SessionProps } from '../session/SessionFrame';
import { ArtifactView, Markdown } from '../session/SessionContent';
import { SessionImageDialog, type ChatImage } from '../session/SessionImageDialog';
import type { SessionArtifact } from '../session/transcript';
import { AgentIcon, agentNames, effortLabel } from './AgentPicker';
import { agentDescription } from './CardExtensions';
import { RaceBadge, statusText } from './RaceRoster';
import { useRaceActions } from './RaceRound';
import { complete, raceAttention, raceStatus, type BoardRace } from './raceBoard';
import { entryLabel } from './raceDraft';
import type { ExecutionTask } from './TopicExecutionCard';

export type RaceView = {
  round: BoardRace;
  index: number;
  select: (task: ExecutionTask, attention?: boolean) => void;
};
export type RacePageProps = {
  session: SessionProps;
  view: RaceView;
  children: (tabs: React.ReactNode) => React.ReactNode;
};

function describe(task: ExecutionTask) {
  const lead = agentDescription(task);
  const worker = task.worker_config;
  const second = worker && [agentNames[worker.agent] || worker.agent, worker.model,
    worker.reasoning_effort && effortLabel(worker.reasoning_effort)].filter(Boolean).join(' · ');
  return { ...lead, second, full: [lead.title, second].filter(Boolean).join(' → ') };
}

type Result = { id: string; status: string; summary: string | null; event: number | null };
export function useComparison({ session, view }: Pick<RacePageProps, 'session' | 'view'>, startInComparison: boolean) {
  const { round, index, select } = view;
  const { groups, race } = round;
  const [comparing, setComparing] = useState(startInComparison && !session.attentionVisit);
  const [directory, showDirectory] = useState(false);
  const [pinned, pin] = useState<number | undefined>(groups.length > 3 || !startInComparison ? 0 : undefined);
  const [previous, setPrevious] = useState(index === 0 ? 1 : 0);
  const [query, search] = useState('');
  const [filter, setFilter] = useState('all');
  const positions = useRef(new Map<number, number>());
  const focusTab = useRef(false);
  const [results, setResults] = useState<Result[]>();
  const [error, setError] = useState('');
  const [reload, retry] = useState(0);
  const { api, visible, attentionVisit } = session;
  const status = groups.map(([root]) => root?.status).join();
  useEffect(() => {
    if (attentionVisit) setComparing(false);
  }, [attentionVisit]);
  useEffect(() => {
    if (!comparing || !visible) return;
    let current = true;
    setError('');
    api<{ entries: Result[] }>('raceResults', { id: race.id })
      .then(({ entries }) => { if (current) setResults(entries); })
      .catch(e => { if (current) setError(String(e)); });
    return () => { current = false; };
  }, [api, race.id, comparing, visible, status, reload]);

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
  }, id => choose(race.roots.indexOf(id), true));
  const other = previous !== index ? previous : index === 0 ? 1 : 0;
  const anchor = pinned ?? other;
  const pair = [anchor, anchor === index ? other : index];
  return {
    ...view, session, comparing, setComparing, pair, pinned, pin, choose,
    directory, showDirectory, query, search, filter, setFilter, positions, focusTab,
    actions, results, error, retry: () => retry(n => n + 1),
  };
}
type Comparison = ReturnType<typeof useComparison>;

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
  const matches = entries.filter(item =>
    (filter === 'all' || (filter === 'needsYou' ? item.attention : item.status === 'completed')) &&
    (item.label + ' ' + item.full).toLowerCase().includes(query.trim().toLowerCase())
  );
  const count = entries.filter(item => item.attention).length;
  const list = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    list.current?.querySelector('[aria-current=true]')?.scrollIntoView({ block: 'nearest' });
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
    <div className="entry-list" ref={list}>
      {matches.map(({ i, agent, title, second, full, attention, status }) =>
        <button key={i} aria-current={i === index} title={full} onClick={() => choose(i)}>
          <RaceBadge status={status} index={i}/>
          <AgentIcon agent={agent} size={17}/>
          <span><strong>{title}</strong>{second && <small>→ {second}</small>}
            {attention && <small className="entry-issue">{statusText(status)}</small>}</span>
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

function ResultText({ result, session }: { result: Result; session: SessionProps }) {
  const { loadFile, resolveFile } = useSessionFile(session.api, result.id);
  const [image, setImage] = useState<ChatImage>();
  const [file, setFile] = useState<SessionArtifact>();
  const [error, setError] = useState('');
  async function open(value: SessionArtifact) {
    const trigger = document.activeElement;
    setError('');
    try {
      if (value.path && !value.src && value.text === undefined)
        value = await resolveFile(value, result.event ?? undefined);
      if (value.kind === 'image' && value.src) setImage({ src: value.src, name: value.name, trigger });
      else setFile(value);
    } catch (e) { setError(String(e)); }
  }
  const content = { open, loadFile, imageEvent: result.event };
  return <>
    <Markdown text={result.summary!} assistant {...content}/>
    {error && <p role="alert">{error}</p>}
    {file && <Modal className="entry-file" aria-label={file.name} onClose={() => setFile(undefined)}>
      <header>{file.name}<button aria-label={uiText('back')} onClick={() => setFile(undefined)}><X size={18}/></button></header>
      <ArtifactView artifact={file} {...content}/>
    </Modal>}
    {image && <SessionImageDialog image={image} closed={() => setImage(undefined)}/>}
  </>;
}

function ResultColumn({ state, i }: { state: Comparison; i: number }) {
  const { round: { race, groups }, actions, index, pinned, pin, choose, positions, results, session } = state;
  const body = useRef<HTMLDivElement>(null);
  const group = groups[i], task = group[0];
  const result = results?.find(item => item.id === race.roots[i] && item.status === task?.status);
  useLayoutEffect(() => {
    const node = body.current;
    if (!node || !result?.summary) return;
    node.scrollTop = positions.current.get(i) || 0;
    return () => { positions.current.set(i, node.scrollTop); };
  }, [result?.summary, i, positions]);
  if (!task) return null;
  const { agent, title, second, full } = describe(task);
  const attention = raceAttention(group);
  const status = raceStatus(group, attention);
  const time = task.timing?.elapsed_ms;
  const isPinned = pinned === i;
  const label = uiText(isPinned ? 'unpinEntry' : 'pinEntry', { value: entryLabel(i) });
  return <article className="comparison-entry" data-entry={entryLabel(i)} data-current={i === index} data-pinned={isPinned}>
    <header>
      <RaceBadge status={status} index={i}/>
      <AgentIcon agent={agent} size={19}/>
      <div className="entry-identity" title={full}><strong>{title}</strong>{second && <small>→ {second}</small>}</div>
      {!!time && <time>{duration(time)}</time>}
      {groups.length > 2 && <button className="entry-pin" title={label} aria-label={label} aria-pressed={isPinned}
        onClick={() => pin(isPinned ? undefined : i)}><Pin size={16} fill={isPinned ? 'currentColor' : 'none'}/></button>}
    </header>
    <div className="result-scroll chat-message" ref={body} tabIndex={0}>
      {attention ? <button className="entry-issue" onClick={() => choose(i, true)}>{statusText(status)}<ChevronRight size={15}/></button>
        : result?.summary ? <ResultText result={result} session={session}/>
        : <div className="result-state" role="status">{!complete(group) || !result ? <LoaderCircle className="spin" size={15}/> : null}
          {result || !complete(group) ? statusText(status) : uiText('loading')}</div>}
    </div>
    <footer>
      <button className="view-entry" onClick={() => choose(i, true)}>{uiText('viewRaceSession')}<ChevronRight size={15}/></button>
      {actions.choice(i, true)}
      {actions.notice(race.roots[i])}
    </footer>
  </article>;
}

export function RaceResults({ state, indices }: { state: Comparison; indices: number[] }) {
  if (state.error) return <div className="result-state" role="alert">
    {state.error}<button onClick={state.retry}>{uiText('retry')}</button>
  </div>;
  return <div className="race-results">
    {indices.map(i => <ResultColumn state={state} key={i} i={i}/>)}
  </div>;
}
