import { displayPaused } from '../spaces/workspacePolling';
import { useEffect, useLayoutEffect, useState } from 'react';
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
import { literal } from '../../ui/textMatches';
import { workspaceApi as api } from '../../api/workspace';
import { DecisionDetails, decision, type Entry } from './BotMessage';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { type Controls, type Navigation, stamp, target } from './model';
import { End, SearchBox, useList } from './lists';
function caption(e: Entry) {
  return (
    (
      {
        user: t('botYou'),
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

export function ActivityEntry({ entry, query, controls: { nav, revision } }: { entry: Entry; query?: string; controls: Controls }) {
  const [watching, set] = useState(entry.watching);
  const [busy, wait] = useState(false);
  useEffect(() => {
    // The Topic may have transitioned again since this notice was opened.
    if (entry.kind === 'notice' && document.hasFocus() && !displayPaused())
      void api('botRead', { ids: [entry.id] }).then(nav.refresh, nav.error);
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
      <small className="bot-metadata">
        {entry.projectName && <ProjectLabel name={entry.projectName} />}
        {entry.topicTitle && <span>{entry.topicTitle}</span>}
        <span>{original}</span>
        <span>{stamp(entry.at)}</span>
      </small>
      <DecisionDetails entry={entry} />
      <div className="bot-links">
        {source && (
          <button className="bot-secondary" onClick={() => nav.jump(entry.id, undefined, query)}>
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

function Excerpt({ text, query }: { text: string; query: string }) {
  const pattern = literal(query);
  const first = text.search(pattern);
  if (first < 0) return text;
  // Keep the first hit near the start even when the two-line preview is narrow.
  const prefix = Array.from(text.slice(Math.max(0, first - 48), first));
  const start = prefix.length > 24
    ? '…' + prefix.slice(-12).join('').replace(/^.{0,3}?[，。、,.;；:：·]\s*|^\s+/u, '')
    : prefix.join('');
  const snippet = start + text.slice(first, first + query.length + 96);
  const parts = [];
  let pos = 0;
  for (const hit of snippet.matchAll(pattern)) {
    parts.push(snippet.slice(pos, hit.index), <mark key={hit.index}>{hit[0]}</mark>);
    pos = hit.index + hit[0].length;
  }
  return <>{parts}{snippet.slice(pos)}</>;
}

function Record({ entry: e, nav, short, query }: { entry: Entry; nav: Navigation; short?: boolean; query?: string }) {
  const { title, choice } = decision(e);
  const Icon = short ? (e.decision ? BookmarkCheck : Bell) : e.data?.schedule ? CalendarClock : History;
  return (
    <button
      type="button"
      className={short ? 'bot-line' : 'bot-record'}
      data-unread={e.unread}
      onClick={() => {
        if (!short && !e.decision && e.flow) nav.jump(e.id, undefined, query);
        else nav.inspect({ kind: 'entry', entry: e, query });
      }}
    >
      <Icon size={16} />
      {short ? (
        <span>{choice ? title + ' · ' + choice : title}</span>
      ) : (
        <span>
          {query ? (
            <strong className="bot-excerpt"><Excerpt text={e.text} query={query} /></strong>
          ) : (
            <>
              <strong>{title}</strong>
              {choice && <small>{choice}</small>}
            </>
          )}
          <small className="bot-metadata">
            <span>{caption(e)}</span>
            {e.projectName && <ProjectLabel name={e.projectName} />}
            <span>{stamp(e.at)}</span>
          </small>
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
      <h3>{tab === 'following' ? t('botFollow') : t('botRecentDecisions')}</h3>
      {data.items.map((item) => (
        <Record key={item.id} entry={item} nav={nav} short />
      ))}
    </section>
  );
}

export function SearchRecords({ controls: { nav, revision }, single }: { controls: Controls; single: boolean }) {
  const [q, set] = useState('');
  const list = useList<Entry>('botActivity', { tab: 'chat', q }, revision);
  // The timeline includes receipts and notices. Core also matches project names and raw payloads.
  const query = q.trim().toLowerCase();
  // In split view the original stays highlighted until the search changes or closes.
  useLayoutEffect(() => {
    if (!single) return () => { CSS.highlights?.delete('cala-bot-match'); };
  }, [query, single]);
  const messages = list.items.filter(
    (e) => ['user', 'ask', 'show'].includes(e.kind) && e.text.toLowerCase().includes(query),
  );
  return (
    <>
      <div className="bot-collection-head">
        <SearchBox q={q} set={set} placeholder={t('botSearch')} />
      </div>
      {messages.map((item) => (
        <Record key={item.id} nav={nav} entry={item} query={query} />
      ))}
      <End list={{ ...list, items: messages }} />
    </>
  );
}
