import { Collapsible } from '@base-ui/react/collapsible';
import { Archive, ChevronDown, LoaderCircle, RefreshCw, Search } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { workspaceError } from '../../api/workspace';
import { currentLocale, uiText } from '../../i18n';
import type { DeviceToolsProps } from '../../shared/settings/DeviceGit';
import { useTopicWindow } from '../../shared/topics/useTopicWindow';

type Status = 'working' | 'needs_you' | 'archived' | 'done';
type Topic = { id: string; title: string; project: string; status: Status; bytes: number; count: number };
type Usage = { count: number; bytes: number; topics: Topic[] };
type Scan = Usage | { scanning: true; count: number; entries?: number };

// Keep the last successful breakdown visible while Core checks for changes.
const lastUsage = new Map<string, Usage>();

function size(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const unit = Math.min(units.length - 1, Math.floor(Math.log10(Math.max(bytes, 1)) / 3));
  return (bytes / 1000 ** unit).toLocaleString(currentLocale(), { maximumFractionDigits: 1 }) + ' ' + units[unit];
}

function countText(count: number) {
  return uiText(count === 1 ? 'worktreeSingle' : 'worktreeCount', { count });
}

// An archived checkout may already be gone. Keep the undo button at the
// same position, without attributing any bytes to a removed directory.
function withReceipts(next: Usage, previous: Usage | undefined, receipts: Set<string>) {
  if (!previous || !receipts.size) return next;
  const live = new Map(next.topics.map(topic => [topic.id, topic]));
  const topics = next.topics.filter(topic => !receipts.has(topic.id));
  previous.topics.forEach((topic, index) => {
    if (receipts.has(topic.id)) topics.splice(index, 0, live.get(topic.id) ?? { ...topic, count: 0, bytes: 0 });
  });
  return { ...next, topics };
}

export function WorktreeUsage({ api, hostId, minutes }: DeviceToolsProps & { minutes: number }) {
  const [usage, setUsage] = useState(() => lastUsage.get(hostId));
  const [revision, setRevision] = useState(0);
  const [progress, setProgress] = useState<number | null>(0);
  const [error, setError] = useState('');
  const [actions, setActions] = useState<Record<string, string>>({});
  const receipts = useRef(new Set<string>());
  const forceRefresh = useRef(false);
  const scanning = progress !== null;

  useEffect(() => {
    let active = true;
    setProgress(0);
    setError('');
    async function scan() {
      const cached = !forceRefresh.current;
      forceRefresh.current = false;
      let poll = false;
      while (active) {
        const next = await api<Scan>('worktreeUsage', { hostId, poll, cached });
        if (!active) return;
        if ('bytes' in next) {
          lastUsage.set(hostId, next);
          const keep = new Set(receipts.current);
          setUsage(previous => withReceipts(next, previous, keep));
          setProgress(null);
          return;
        }
        setProgress(next.entries ?? next.count);
        poll = true;
      }
    }
    void scan().catch(e => {
      if (active) { setError(workspaceError(e)); setProgress(null); }
    });
    return () => { active = false; };
  }, [api, hostId, minutes, revision]);

  async function toggleArchive(topic: Topic) {
    const { id } = topic;
    if (actions[id] === 'busy') return;
    setActions(prev => ({ ...prev, [id]: 'busy' }));
    try {
      const result = await api<{ status: Status }>('archiveTopic', { id, hostId, archived: topic.status !== 'archived' });
      receipts.current.add(id);
      setActions(prev => ({ ...prev, [id]: '' }));
      setUsage(prev => prev && ({
        ...prev, topics: prev.topics.map(row => row.id === id ? { ...row, status: result.status } : row),
      }));
      setRevision(n => n + 1);
    } catch (e) {
      setActions(prev => ({ ...prev, [id]: workspaceError(e) }));
    }
  }

  function refresh() {
    if (scanning) return;
    forceRefresh.current = true;
    receipts.current.clear();
    setRevision(n => n + 1);
  }

  function statusText() {
    if (progress) return uiText('scanningWorktrees', { count: progress.toLocaleString(currentLocale()) });
    if (usage) return countText(usage.count);
    return uiText(scanning ? 'loading' : 'usageUnavailable');
  }

  return <Collapsible.Root className="worktree-usage">
    <div className="settings-row">
      <Collapsible.Trigger className="worktree-summary">
        {uiText('worktreeDisk')}<ChevronDown size={16} aria-hidden="true" />
        <span role="status">{statusText()}</span>
        {usage && <strong>{size(usage.bytes)}</strong>}
      </Collapsible.Trigger>
      <button type="button" className="worktree-refresh" aria-busy={scanning} aria-disabled={scanning}
        title={uiText('refreshStatistics')} aria-label={uiText('refreshStatistics')}
        onClick={refresh}>
        {scanning ? <LoaderCircle className="spin" size={17} /> : <RefreshCw size={17} />}
      </button>
    </div>
    {error && <p className="settings-error" role="alert">{error}</p>}
    <Collapsible.Panel className="worktree-detail">
      {usage && (usage.topics.length
        ? <TopicChart topics={usage.topics} actions={actions} toggle={toggleArchive} />
        : <p className="worktree-empty">{uiText('noWorktrees')}</p>)}
    </Collapsible.Panel>
  </Collapsible.Root>;
}

function TopicChart({ topics, actions, toggle }: {
  topics: Topic[]; actions: Record<string, string>; toggle: (topic: Topic) => Promise<void>;
}) {
  const [query, setQuery] = useState('');
  const [focused, setFocused] = useState(0);
  const list = useRef<HTMLUListElement>(null);
  const rows = useMemo(() => {
    const q = query.trim().toLocaleLowerCase();
    return q ? topics.filter(t => (t.title + ' ' + t.project).toLocaleLowerCase().includes(q)) : topics;
  }, [query, topics]);
  const max = topics.reduce((largest, row) => Math.max(largest, row.bytes), 1);
  const pinned = useMemo(() => [0, focused - 1, focused, focused + 1], [focused]);
  const render = useTopicWindow({ list, items: rows, pinned, estimate: 62 });
  return <>
    <div className="worktree-chart-heading">
      {uiText('worktreeBreakdown')}
      <label><Search size={15} aria-hidden="true" />
        <input type="search" placeholder={uiText('searchDiskTopics')} aria-label={uiText('searchDiskTopics')}
          value={query} onChange={e => {
            setQuery(e.target.value);
            if (list.current) list.current.scrollTop = 0;
          }} />
      </label>
    </div>
    <ul className="worktree-chart" ref={list} aria-label={uiText('worktreeBreakdown')}>
      {render((topic, index, layout) => {
        const { title, project, status, id, bytes } = topic;
        const undo = status === 'archived';
        const action = uiText(undo ? 'undoArchive' : 'archive');
        const busy = actions[id] === 'busy';
        return <li key={id} {...layout}>
          <span className="worktree-name">
            <span title={title}>{title}</span>
            <small title={project}>{project}{topic.count > 1 && ' · ' + countText(topic.count)}</small>
          </span>
          <span className="worktree-bar" aria-hidden="true"><i style={{ width: (100 * bytes / max) + '%' }} /></span>
          <span className="worktree-bytes">{size(bytes)}</span>
          {status === 'working' || status === 'needs_you'
            ? <span className="worktree-state">{uiText(status === 'working' ? 'sessionsWorking' : 'sessionsAttention')}</span>
            : <button type="button" className={undo ? 'settings-link' : 'settings-button'}
              aria-label={action + ' · ' + title} aria-busy={busy} aria-disabled={busy}
              onFocus={() => setFocused(index)} onClick={() => void toggle(topic)}>
              {busy ? <LoaderCircle size={14} className="spin" /> : !undo && <Archive size={14} />}
              {action}
            </button>}
          {!busy && actions[id] && <p role="alert" className="settings-error">{actions[id]}</p>}
        </li>;
      })}
    </ul>
    {!rows.length && <p className="worktree-empty">{uiText('noResults')}</p>}
  </>;
}
