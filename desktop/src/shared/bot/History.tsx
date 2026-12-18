import { useEffect, useState } from 'react';
import {
  ArrowUpRight,
  Bell,
  BellOff,
  BookmarkCheck,
  CalendarClock,
  ChevronRight,
  History,
  LoaderCircle,
  Reply,
} from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceApi as api } from '../../api/workspace';
import { DecisionDetails, decision, type Entry } from './Surface';
import { type Controls, type Navigation, type HistoryFilter, stamp, target } from './model';
import { End, SearchBox, useList } from './lists';
function caption(e: Entry) {
  return (
    (
      {
        project: t('newProject'),
        topic: t('createTopic'),
        rename: t('botRename'),
        archive: t('archived'),
        restore: t('restore'),
        started: t('botStarted'),
        completed: t('boardDone'),
        failed: t('botFailed'),
        interrupted: t('botInterrupted'),
        'request.pending': t('boardNeedsYou'),
        'request.answered': t('answered'),
        race: t('botDecision'),
        notice: e.data?.status === 'done' ? t('boardDone') : t('boardNeedsYou'),
        follow: t('botFollow'),
        'message.steered': t('botSend'),
        'session.agent_switched': t('agentLabel'),
        'session.compact': 'Session',
      } as Record<string, string>
    )[e.kind] || 'Cala Bot'
  );
}

type Event = {
  id: string;
  seq: number;
  method: string;
  path: string;
  reason?: string;
  state: string;
  status?: number;
  at: number;
};
function Operations({ flow, revision }: { flow: string; revision: number }) {
  const ops = useList<Event>('botOperations', { flow }, revision);
  if (!ops.items.length && !ops.error) return null;
  return (
    <section className="bot-section">
      <h3>{t('botOperations')}</h3>
      {ops.items.map((op) => (
        <div className="bot-operation" data-state={op.state} key={op.id}>
          <strong>{op.reason || op.method}</strong>
          <small>
            {op.method} {op.path} · {op.status || t('botUnconfirmed')}
          </small>
        </div>
      ))}
      <End list={ops} />
    </section>
  );
}

export function ActivityEntry({ entry, controls: { nav, revision } }: { entry: Entry; controls: Controls }) {
  const [watching, set] = useState(entry.watching);
  const [busy, wait] = useState(false);
  useEffect(() => {
    if (entry.unread && entry.topic)
      void api('botWatch', { topic: entry.topic, read: true }).then(nav.refresh, nav.error);
  }, [entry.id]);
  async function watch() {
    wait(true);
    try {
      await api('botWatch', { topic: entry.topic, enabled: !watching });
      set(!watching);
      nav.refresh();
    } catch (e) {
      nav.error(e);
    } finally {
      wait(false);
    }
  }
  const source = entry.kind === 'notice' || entry.flow;
  const original = entry.data?.actor === 'bot' ? 'Cala Bot' : entry.decision ? t('botYou') : caption(entry);
  return (
    <>
      <small>
        {[entry.projectName, entry.topicTitle, original, stamp(entry.at)].filter(Boolean).join(' · ')}
      </small>
      <DecisionDetails entry={entry} />
      <div className="bot-links">
        {source && (
          <button className="bot-secondary" onClick={() => nav.jump(entry.id)}>
            <History size={15} />
            {t('botOriginal')}
          </button>
        )}
        <button
          className="bot-secondary"
          onClick={() => nav.quote({ name: decision(entry).title, reference: entry.id })}
        >
          <Reply size={15} />
          {t('botQuote')}
        </button>
      </div>
      {entry.project && (
        <button className="bot-line" onClick={() => nav.reveal(target(entry))}>
          <ArrowUpRight size={16} />
          {t('botOpen')}
        </button>
      )}
      {entry.topic && (
        <button className="bot-line" disabled={busy} onClick={watch}>
          {busy ? (
            <LoaderCircle size={15} className="spin" />
          ) : watching ? (
            <BellOff size={15} />
          ) : (
            <Bell size={15} />
          )}
          {watching ? t('botUnwatch') : t('botWatch')}
        </button>
      )}
      {entry.flow && <Operations flow={entry.flow} revision={revision} />}
    </>
  );
}

function Record({ entry: e, nav, short }: { entry: Entry; nav: Navigation; short?: boolean }) {
  const { title, choice } = decision(e);
  const Icon = e.decision ? BookmarkCheck : e.watching ? Bell : e.data?.schedule ? CalendarClock : History;
  return (
    <button
      type="button"
      className={short ? 'bot-line' : 'bot-record'}
      data-unread={e.unread}
      onClick={() => {
        if (!short && !e.decision && e.flow) nav.jump(e.id);
        else nav.inspect({ kind: 'entry', entry: e });
      }}
    >
      <Icon size={16} />
      {short ? (
        <span>{choice ? title + ' · ' + choice : title}</span>
      ) : (
        <span>
          <strong>{title}</strong>
          {choice && <small>{choice}</small>}
          <small>{[caption(e), e.projectName, stamp(e.at)].filter(Boolean).join(' · ')}</small>
        </span>
      )}
      {short ? <small>{stamp(e.at)}</small> : <ChevronRight size={14} />}
    </button>
  );
}

export function Recent({
  controls: { revision, nav },
  tab,
}: {
  controls: Controls;
  tab: 'following' | 'decisions';
}) {
  const data = useList<Entry>('botActivity', { tab, limit: 3 }, revision);
  if (!data.items.length) return null;
  return (
    <section className="bot-section">
      <h3>
        <button onClick={() => nav.open('search', tab)}>
          {tab === 'following' ? t('botFollow') : t('botRecentDecisions')}
          <ChevronRight size={15} />
        </button>
      </h3>
      {data.items.map((item) => (
        <Record key={item.id} entry={item} nav={nav} short />
      ))}
    </section>
  );
}

export function SearchRecords({
  controls: { nav, revision },
  filter,
  setFilter,
}: {
  controls: Controls;
  filter: HistoryFilter;
  setFilter: (tab: HistoryFilter) => void;
}) {
  const [q, set] = useState('');
  const list = useList<Entry>('botActivity', { q, tab: filter }, revision);
  const tabs: HistoryFilter[] = ['all', 'decisions', 'following'];
  return (
    <>
      <SearchBox q={q} set={set} placeholder={t('botSearch')} />
      <div className="bot-tabs">
        {tabs.map((tab) => (
          <button key={tab} aria-pressed={filter === tab} onClick={() => setFilter(tab)}>
            {tab === 'all' ? t('all') : tab === 'following' ? t('botFollow') : t('botDecision')}
          </button>
        ))}
      </div>
      {list.items.map((item) => (
        <Record key={item.id} nav={nav} entry={item} />
      ))}
      <End list={list} />
    </>
  );
}
