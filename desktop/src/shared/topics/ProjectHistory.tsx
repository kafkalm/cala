import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, Search, X } from 'lucide-react';
import { currentLocale, uiText } from '../../i18n';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { newId } from '../../ui/newId';
import { SubmitButton } from '../../ui/SubmitButton';
import { AgentIcon, agentNames } from './AgentPicker';
import type { SessionTask } from '../session/transcript';
import type { CreatedTopic } from './TopicCreateDialog';

type Item = {
  native?: string;
  task?: string;
  topic?: string;
  ready?: string;
  thread?: string;
  account?: string;
  title: string;
  agent: string;
  open?: boolean;
  active?: boolean;
  at: string | number;
};
type Page = { items: Item[]; next?: string; unavailable?: string[] };
type Message = { role: string; text: string; turn?: string; cursor?: string };
type Preview = { messages: Message[]; next?: string; files?: { commit: string; changes: string } };
type Props = {
  api: WorkspaceApi;
  hostId: string;
  project: string;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  back: () => void;
  close: () => void;
  open: (row: Item) => void;
  created: (result: CreatedTopic) => void;
};
const sources = ['linked', 'local', 'codex'] as const;
const key = (row: Item) => row.ready ?? JSON.stringify([row.agent, row.account, row.thread]);
const time = (row: Item) => new Date(row.at).getTime();

export function ProjectHistory({ api, hostId, project, busy, setBusy, back, close, open, created }: Props) {
  const [query, search] = useState(''),
    [rows, setRows] = useState<Item[]>([]),
    [selected, select] = useState<Item>();
  const [preview, show] = useState<Preview>(),
    [copy, choose] = useState<Message>(),
    [prompt, write] = useState('');
  const [error, fail] = useState(''),
    [retry, reload] = useState(0),
    [loading, load] = useState(false);
  const [listing, scan] = useState(true);
  const [listError, warn] = useState('');
  const reading = useRef(0);
  const [count, limit] = useState(20);
  const directory = useRef<HTMLDivElement>(null),
    chat = useRef<HTMLDivElement>(null);
  const chatScroll = useRef(0),
    scroll = useRef(0),
    generation = useRef(0),
    before = useRef(0);
  const cursors = useRef<Record<string, string>>({});
  const request = useRef({ body: '', id: '' });
  const location = { hostId, project_id: project };
  async function list(first = false) {
    const token = generation.current;
    scan(true);
    warn('');
    await Promise.all(
      sources.map(async (history) => {
        let cursor = cursors.current[history];
        if (!first && !cursor) return;
        try {
          do {
            const page = await api<Page>('projectHistory', {
              ...location,
              history,
              search: query.trim() || undefined,
              cursor,
            });
            if (token !== generation.current) return;
            if (page.unavailable?.length) {
              warn([...page.unavailable.map((id) => agentNames[id]), uiText('historyLoadError')].join(' · '));
            }
            cursor = page.next || '';
            cursors.current[history] = cursor;
            setRows((old) => {
              const all = new Map([...old, ...page.items].map((row) => [key(row), row]));
              return [...all.values()].sort((a, b) => time(b) - time(a));
            });
            if (page.items.length) break;
          } while (cursor);
        } catch {
          if (token === generation.current) warn((history === 'codex' ? 'Codex · ' : '') + uiText('historyLoadError'));
        }
      }),
    );
    if (token === generation.current) scan(false);
  }
  useEffect(() => {
    generation.current++;
    cursors.current = {};
    limit(20);
    setRows([]);
    scan(true);
    warn('');
    const timer = setTimeout(() => void list(true), query ? 180 : 0);
    return () => {
      clearTimeout(timer);
      reading.current++;
      generation.current++;
    };
  }, [api, hostId, project, query, retry]);
  async function read(row: Item, cursor?: string) {
    const token = ++reading.current;
    load(true);
    fail('');
    try {
      const page = await api<Preview>('projectHistory', {
        ...location,
        history: row.thread ? row.agent : 'linked',
        ready: row.ready,
        thread: row.thread,
        account: row.account,
        cursor,
      });
      if (token !== reading.current) return;
      before.current = cursor && chat.current ? chat.current.scrollHeight - chat.current.scrollTop : 0;
      show((old) => (cursor && old ? { ...page, messages: [...page.messages, ...old.messages] } : page));
    } catch {
      if (token === reading.current) fail(uiText('historyLoadError'));
    } finally {
      if (token === reading.current) load(false);
    }
  }
  async function visit(row: Item) {
    if (row.open) {
      // A different device may have switched Agents since the directory loaded.
      const token = ++reading.current;
      try {
        const task = await api<SessionTask>('getTask', { hostId, id: row.task });
        if (token !== reading.current) return;
        if (
          task.session.native_session_id === row.native &&
          task.session.agent === row.agent &&
          task.race_state !== 'inactive'
        ) {
          open(row);
          return;
        }
      } catch {
        if (token === reading.current) fail(uiText('historyLoadError'));
        return;
      }
    }
    chatScroll.current = 0;
    scroll.current = directory.current?.scrollTop || 0;
    select(row);
    void read(row);
  }
  useLayoutEffect(() => {
    if (chat.current) chat.current.scrollTop = chat.current.scrollHeight - before.current;
    if (directory.current) directory.current.scrollTop = scroll.current;
  }, [preview, selected]);
  useLayoutEffect(() => {
    if (!copy && chat.current && chatScroll.current) chat.current.scrollTop = chatScroll.current;
  }, [copy]);
  function previous() {
    if (copy) {
      choose(undefined);
      fail('');
      return;
    }
    if (!selected) {
      back();
      return;
    }
    reading.current++;
    select(undefined);
    show(undefined);
    write('');
    load(false);
    fail('');
  }
  async function send(e: React.FormEvent) {
    e.preventDefault();
    if (!copy || !selected || busy || !prompt.trim()) return;
    const body = {
      ...location,
      title: selected.title,
      prompt,
      from_session: {
        agent: selected.agent,
        thread: selected.thread,
        account: selected.account,
        turn: copy.turn,
        cursor: copy.cursor,
        commit: preview?.files?.commit,
      },
    };
    const encoded = JSON.stringify(body);
    if (request.current.body !== encoded) request.current = { body: encoded, id: newId() };
    setBusy(true);
    fail('');
    try {
      created(await api<CreatedTopic>('startTopic', { ...body, idempotencyKey: request.current.id }));
    } catch (e) {
      const stale = /source changed|reply changed|account changed|session unavailable/i.test(workspaceError(e));
      fail(uiText(stale ? 'historyChanged' : 'historyCreateError'));
    } finally {
      setBusy(false);
    }
  }
  const issue = selected ? error : listError || error;
  const title = copy ? uiText('openCopy') : selected?.title || uiText('existingSessions');
  return (
    <form className="project-history" onSubmit={send}>
      <header className="project-sheet-heading">
        <button
          type="button"
          className="sheet-dismiss"
          disabled={busy}
          aria-label={uiText('back')}
          onClick={previous}
        >
          <ChevronLeft size={19} />
        </button>
        <h1 id="topic-create-title" title={title}>
          {title}
        </h1>
        <button
          type="button"
          className="sheet-dismiss"
          disabled={busy}
          aria-label={uiText('close')}
          onClick={close}
        >
          <X size={18} />
        </button>
      </header>
      <div className="topic-create-fields history-fields">
        {!selected ? (
          <>
            <label className="history-search">
              <Search size={16} />
              <input
                type="search"
                placeholder={uiText('searchSessions')}
                aria-label={uiText('searchSessions')}
                value={query}
                onChange={(e) => {
                  scroll.current = 0;
                  search(e.target.value);
                }}
              />
            </label>
            <div
              className="history-list"
              ref={directory}
              onScroll={(e) => {
                const el = e.currentTarget;
                if (!listing && el.scrollTop + el.clientHeight > el.scrollHeight - 140) {
                  const more = Object.values(cursors.current).some(Boolean);
                  if (count < rows.length || more) limit(count + 20);
                  if (more) void list();
                }
              }}
            >
              {rows.slice(0, count).map((row) => (
                <button key={key(row)} type="button" onClick={() => void visit(row)}>
                  <i className="history-agent">
                    <AgentIcon agent={row.agent} size={20} />
                  </i>
                  <span>
                    <strong>{row.title}</strong>
                    <small>
                      {agentNames[row.agent] || row.agent} ·{' '}
                      {new Date(row.at).toLocaleString(currentLocale(), {
                        month: 'short',
                        day: 'numeric',
                        hour: '2-digit',
                        minute: '2-digit',
                      })}
                    </small>
                  </span>
                  <small>
                    {row.open
                      ? uiText('openSession')
                      : row.active
                        ? uiText('sessionsWorking')
                        : uiText('historyReadOnly')}
                  </small>
                  <ChevronRight size={15} />
                </button>
              ))}
              {!listing && !issue && !rows.length && <p role="status">{uiText('noHistory')}</p>}
            </div>
          </>
        ) : copy ? (
          <div className="history-copy">
            <strong>{selected.title}</strong>
            <blockquote>{copy.text}</blockquote>
            <p>{uiText('newSessionAt', { value: preview!.files!.commit.slice(0, 10) })}</p>
            {preview?.files?.changes && (
              <details open>
                <summary>{uiText('excludedChanges')}</summary>
                <pre>{preview.files.changes}</pre>
              </details>
            )}
            <textarea
              autoFocus
              rows={3}
              disabled={busy}
              value={prompt}
              onChange={(e) => write(e.target.value)}
              placeholder={uiText('whatWouldYouLikeToDo')}
              aria-label={uiText('whatWouldYouLikeToDo')}
            />
          </div>
        ) : (
          <div className="history-messages" ref={chat}>
            {preview?.next && (
              <button type="button" disabled={loading} onClick={() => void read(selected, preview.next)}>
                {uiText('earlierTurns')}
              </button>
            )}
            {preview?.messages.map((item, i) => (
              <article key={i} data-role={item.role}>
                <p>{item.text}</p>
                {item.turn && preview.files && (
                  <button
                    type="button"
                    onClick={() => {
                      chatScroll.current = chat.current?.scrollTop || 0;
                      choose(item);
                    }}
                  >
                    {uiText('openCopy')}
                    <ChevronRight size={14} />
                  </button>
                )}
              </article>
            ))}
            {preview && !preview.messages.length && <p role="status">{uiText('noHistory')}</p>}
          </div>
        )}
        {(selected ? loading : listing) && <p role="status">{uiText('loading')}</p>}
        {issue && (
          <p role="alert">
            {issue}{' '}
            {!copy && (
              <button
                type="button"
                onClick={() => {
                  fail('');
                  if (selected) void read(selected);
                  else reload(retry + 1);
                }}
              >
                {uiText('retry')}
              </button>
            )}
          </p>
        )}
      </div>
      {copy && (
        <footer>
          <SubmitButton busy={busy} disabled={!prompt.trim()}>
            {uiText('sendCopy')}
          </SubmitButton>
        </footer>
      )}
    </form>
  );
}
