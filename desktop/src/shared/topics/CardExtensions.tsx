import type {WorkspaceApi} from '../../api/workspace';
import React, { useEffect, useState } from 'react';
import { Collapsible } from '@base-ui/react/collapsible';
import {
  Brain,
  GitMerge,
  ArrowUpRight,
  ChevronDown,
  Clock3,
  Layers,
  ListChecks,
  Monitor,
  Laptop,
  Puzzle,
  RefreshCw,
  Search,
  TriangleAlert,
  Bot,
} from 'lucide-react';
import { uiText as t, currentLocale } from '../../i18n';
import { compactNumber, duration } from '../../i18n/format';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { workspaceError } from '../../api/workspace';
import { canEditTopicSources } from '../../api/host';
import { gitPresentation } from '../monitor/MergeQueue';
import { SourceIcon } from '../projects/RadarSourceIcon';
import type { Snapshot } from '../spaces/boardModel';
import type { ExecutionTask } from './TopicExecutionCard';
import { AgentIcon, agentNames, effortLabel} from './AgentPicker';
import { SourcePanel } from './TopicSources';
import {
  zones as cardZones,
  alarming,
  cardItems,
  defaultExtensions,
  extensionName,
  type ExtensionItem,
  type Zone,
  type ZoneMap,
} from './cardExtensionModel';

type Props = {
  topic: Snapshot['topics'][number];
  tasks: ExecutionTask[];
  onGit?: (anchor: HTMLButtonElement) => void;
  order: string[];
  zones?: ZoneMap;
  api: WorkspaceApi;
  refresh: () => Promise<void>;
};
export type CardContext = {
  topic: Pick<Props['topic'], 'device' | 'timing' | 'usage' | 'git'>;
  tasks: ExecutionTask[];
};
type Output = Pick<ExtensionItem, 'text' | 'detail' | 'tone' | 'compact'>;
type Builtin = { icon: typeof Clock3; read: (ctx: CardContext) => Output | undefined };

export function agentDescription(task: ExecutionTask) {
  const { agent, model, reasoning_effort } = task.session.effective_config || task.session;
  const name = agentNames[agent] || agent;
  const effortName = reasoning_effort && effortLabel(reasoning_effort);
  return { agent, name, model, effortName, title: [name, model, effortName].filter(Boolean).join(' · ') };
}

export function raceAgentDescription(task: ExecutionTask) {
  const lead = agentDescription(task);
  const worker = task.worker_config;
  const second = worker && [agentNames[worker.agent] || worker.agent, worker.model,
    worker.reasoning_effort && effortLabel(worker.reasoning_effort)].filter(Boolean).join(' · ');
  return { ...lead, second, full: [lead.title, second].filter(Boolean).join(' → ') };
}

const builtins: Record<string, Builtin> = {
  git: {
    icon: ListChecks,
    read: ({ topic }) => {
      const git = gitPresentation(topic.git);
      if (git)
        return {
          text: git.text,
          detail: topic.git?.oid,
          tone: git.tone,
        };
    },
  },
  device: {
    icon: Monitor,
    read: ({ topic: { device } }) => {
      if (!device?.name) return;
      const state = device.state;
      const detail =
        state === 'unauthorized'
          ? t('pairAgain')
          : state === 'connecting'
            ? t('connectingLabel')
            : state === 'offline'
              ? t('offlineLabel')
              : device.stale
                ? t('cached')
                : '';
      return {
        text: device.name,
        detail,
        compact: detail ? device.name + ' · ' + detail : device.name,
        tone: detail ? 'warning' : undefined,
      };
    },
  },
  timing: {
    icon: Clock3,
    read: ({ topic: { timing } }) => {
      if (timing?.elapsed_ms != null)
        return {
          text: duration(timing.elapsed_ms),
          detail: [
            t('runningTime') + ' ' + duration(timing.running_ms),
            t('waiting') + ' ' + duration(timing.waiting_ms),
          ].join(' · '),
        };
    },
  },
  usage: {
    icon: Layers,
    read: ({ topic: { usage } }) => {
      if (usage?.total_tokens == null) return;
      const detail = ([
        ['inputTokens', usage.input_tokens],
        ['outputTokens', usage.output_tokens],
        ['cached', usage.cached_input_tokens],
      ] as const)
        .flatMap(([label, n]) => (n == null ? [] : [t(label) + ' ' + n.toLocaleString(currentLocale())]))
        .join(' · ');
      return { text: compactNumber(usage.total_tokens), detail };
    },
  },
  agent: {
    icon: Bot,
    read: ({ tasks }) => {
      const agents = new Set<string>(),
        models = new Set<string>();
      for (const task of tasks) {
        const { name, title } = agentDescription(task);
        agents.add(name);
        models.add(title);
      }
      if (agents.size)
        return {
          text: [...agents].join(' · '),
          compact: tasks.length === 1 ? [...models][0] : undefined,
          detail: [...models].join(' / '),
        };
    },
  },
};

// Only multi-task cards need per-task totals in addition to the Topic totals.
export function TaskMetadata({ task, order }: { task: ExecutionTask; order: string[] }) {
  const { agent, name, model, effortName, title } = agentDescription(task);
  return (
    <>
      {order.includes('agent') && (
        <span className="execution-agent" title={title}>
          <AgentIcon agent={agent} size={14} />
          <span>{name}</span>
          {model && (
            <span className="execution-model" title={model}>
              {model}
            </span>
          )}
          {effortName && (
            <span className="execution-effort" title={t('reasoningEffort')}>
              <Brain size={12} />
              {effortName}
            </span>
          )}
        </span>
      )}
      <span className="execution-metrics">
        {order.map((id) => {
          if (id !== 'timing' && id !== 'usage') return null;
          const { icon: Icon, read } = builtins[id],
            item = read({ topic: task, tasks: [task] });
          return (
            item && (
              <span key={id} title={item.detail}>
                <Icon size={12} />
                {item.text}
              </span>
            )
          );
        })}
      </span>
    </>
  );
}

export function nativeItems(ctx: CardContext, order: string[]) {
  return order.flatMap((extension) => {
    if (!Object.hasOwn(builtins, extension)) return [];
    const output = builtins[extension].read(ctx);
    return output ? [{ extension, id: extension, label: extensionName(extension), ...output }] : [];
  });
}
function ItemIcon({ item, topic }: { item: ExtensionItem; topic?: CardContext['topic'] }) {
  if (item.extension === 'sources') return <SourceIcon kind={item.platform || 'link'} />;
  const Icon =
    item.extension === 'git'
      ? (gitPresentation(topic?.git)?.Icon ?? GitMerge)
      : item.extension === 'device' && topic?.device?.device_type === 'laptop'
        ? Laptop
        : builtins[item.extension]?.icon;
  const Glyph = Icon ?? Puzzle;
  return <Glyph size={14} aria-hidden="true" />;
}
function status(item: ExtensionItem) {
  if (item.error === 'rate_limited') return t('cardRateLimited');
  return item.error === 'auth' ? t('cardLogin') : t('cardRetry');
}
export function ItemContent({ item, topic }: { item: ExtensionItem; topic?: CardContext['topic'] }) {
  const text =
    item.compact || (item.extension !== item.id ? [item.label, item.text].filter(Boolean).join(' · ') : item.text);
  return (
    <>
      <ItemIcon item={item} topic={topic} />
      <span>{text || status(item)}</span>
      {item.error && <Clock3 size={12} />}
      {(item.url || item.link) && <ArrowUpRight size={12} />}
    </>
  );
}
function ItemSummary({
  item,
  topic,
  expand,
  onGit,
}: {
  onGit?: Props['onGit'];
  item: ExtensionItem;
  topic?: CardContext['topic'];
  expand: (id: string) => void;
}) {
  const content = <ItemContent item={item} topic={topic} />;
  const title = [item.label, item.text, item.error && status(item)].filter(Boolean).join(' · ');
  const attrs = {
    'data-tone': item.error ? 'stale' : item.tone,
    'data-extension': item.extension,
    title,
    className: 'card-extension-item',
  };
  if (item.extension === 'git' && onGit)
    return <button type="button" {...attrs} aria-haspopup="menu" onClick={e => onGit(e.currentTarget)}>
      {content}
    </button>;
  return item.url ? (
    <a {...attrs} href={item.url} target="_blank" rel="noreferrer">
      {content}
    </a>
  ) : (
    <button type="button" {...attrs} onClick={() => expand(item.id)}>
      {content}
    </button>
  );
}

type Retry = { id: string; extension: string };

type Summary = ReturnType<typeof cardItems>;

function useCardDetails(topic: Props['topic'], api: WorkspaceApi, needed: boolean) {
  const { id, hostId } = workspaceRef(topic.id);
  const revision = needed ? topic.card_extensions?.revision : undefined;
  const [details, setDetails] = useState<{ revision: string; items: ExtensionItem[] }>();
  const [error, setError] = useState('');
  const [version, reload] = useState(0);
  const full = details?.revision === revision ? details?.items : undefined;
  const read = React.useEffectEvent(() =>
    api<{ items: ExtensionItem[] }>('cardExtensionItems', { id, executor: hostId }),
  );
  useEffect(() => {
    setError('');
    if (!revision || full) return;
    let active = true;
    read()
      .then(({ items }) => {
        if (active) setDetails({ revision, items });
      })
      .catch((e) => {
        if (active) setError(workspaceError(e));
      });
    return () => {
      active = false;
    };
  }, [revision, version, id, hostId, full]);
  return { full, error, loading: !!revision && !full && !error, reload: () => reload((v) => v + 1) };
}

function ExtensionList({
  topic,
  api,
  refresh,
  initial,
  group,
  request,
}: Pick<Props, 'topic' | 'api' | 'refresh'> & {
  initial: string;
  group: Summary[Zone];
  request: ReturnType<typeof useCardDetails>;
}) {
  const ref = workspaceRef(topic.id),
    canWrite = canEditTopicSources(ref.hostId);
  const { items, total, alerts, remote } = group;
  const loading = remote && request.loading;
  const readError = remote && request.error;
  const [failure, setFailure] = useState<{ error: string; action: Retry }>();
  const [busy, setBusy] = useState<Retry>();
  const [q, setQ] = useState(''),
    [alertsOnly, setAlertsOnly] = useState(false),
    [limit, setLimit] = useState(20);
  const query = q.trim().toLocaleLowerCase();
  const filtered =
    !query && !alertsOnly
      ? items
      : items.filter(
          (i) =>
            (!alertsOnly || alarming(i)) &&
            [i.label, i.text, i.detail, i.url, i.provider_name, extensionName(i.extension)]
              .join(' ')
              .toLocaleLowerCase()
              .includes(query),
        );
  // A summary can point past the first 20 rows. Reveal it once without
  // disturbing subsequent scrolling, filtering or background refreshes.
  const target = React.useRef<HTMLDivElement>(null);
  const revealed = React.useRef(false);
  React.useLayoutEffect(() => {
    if (!initial || revealed.current || loading || q || alertsOnly) return;
    if (!target.current) {
      const index = items.findIndex((item) => item.id === initial);
      if (index >= limit) setLimit(index + 1);
      return;
    }
    revealed.current = true;
    const list = target.current.parentElement!;
    const delta = target.current.getBoundingClientRect().bottom - list.getBoundingClientRect().bottom;
    if (delta > 0) list.scrollTop += delta;
  }, [initial, items, limit, loading, q, alertsOnly]);
  async function retry(action: Retry) {
    if (busy) return;
    setBusy(action);
    setFailure(undefined);
    try {
      await api('refreshCardExtension', { hostId: ref.hostId, id: ref.id, extension: action.extension });
      await refresh();
    } catch (e) {
      setFailure({ error: workspaceError(e), action });
    } finally {
      setBusy(undefined);
    }
  }
  return (
    <>
      {(total > 6 || q || alerts > 0 || alertsOnly) && (
        <div className="extension-search">
          <Search size={14} />
          <input
            type="search"
            value={q}
            placeholder={t('searchCardItems')}
            aria-label={t('searchCardItems')}
            onChange={(e) => {
              setQ(e.target.value);
              setLimit(20);
            }}
          />
          {(alerts > 0 || alertsOnly) && (
            <button
              type="button"
              aria-pressed={alertsOnly}
              onClick={() => {
                setAlertsOnly(!alertsOnly);
                setLimit(20);
              }}
            >
              <TriangleAlert size={14} />
              {t('cardAlerts')}
            </button>
          )}
        </div>
      )}
      <div
        className="extension-list"
        aria-busy={loading}
        key={q + alertsOnly}
        onScroll={(e) => {
          const el = e.currentTarget;
          if (el.scrollHeight - el.scrollTop - el.clientHeight < 90 && limit < filtered.length)
            setLimit(limit + 20);
        }}
      >
        {filtered.slice(0, limit).map((item) => {
          const label = item.url ? (
            <a href={item.url} target="_blank" rel="noreferrer">
              {item.label}
              <ArrowUpRight size={13} />
            </a>
          ) : (
            item.label
          );
          const retrying = busy?.id === item.id;
          return (
            <div
              key={item.id}
              ref={initial === item.id ? target : undefined}
              className="extension-entry"
              data-extension={item.extension}
              data-tone={item.error ? 'stale' : item.tone}
            >
              <ItemIcon item={item} topic={topic} />
              <div>
                <div className="extension-pair">
                  <strong>{label}</strong>
                  <span title={item.text}>{item.text}</span>
                </div>
                {item.detail && item.detail !== item.text && <small>{item.detail}</small>}
                {item.error && (
                  <small>
                    {status(item)}
                    {item.checked_at && ' · ' + new Date(item.checked_at).toLocaleString(currentLocale())}
                    {canWrite && item.error !== 'rate_limited' && (
                      <button
                        type="button"
                        disabled={!!busy}
                        aria-label={t('retry')}
                        onClick={() => retry({ id: item.id, extension: item.provider || item.extension })}
                      >
                        <RefreshCw size={14} className={retrying ? 'spin' : undefined} />
                      </button>
                    )}
                  </small>
                )}
              </div>
            </div>
          );
        })}
        {loading && (
          <div role="status" className="extension-loading">
            <RefreshCw size={13} className="spin" />
            {t('loading')}
          </div>
        )}
        {!loading && !readError && !filtered.length && <div className="topic-source-empty">{t('noResults')}</div>}
      </div>
      {(failure || readError) && (
        <div className="topic-source-error" role="alert">
          {failure?.error || readError}
          <button
            type="button"
            aria-label={t('retry')}
            onClick={() => (failure ? retry(failure.action) : request.reload())}
          >
            <RefreshCw size={14} />
          </button>
        </div>
      )}
    </>
  );
}

export function Sample({ item, topic }: { item?: ExtensionItem; topic?: CardContext['topic'] }) {
  if (!item) return null;
  return (
    <span
      className="card-extension-item"
      data-extension={item.extension}
      data-tone={item.error ? 'stale' : item.tone}
      title={item.compact || [item.label, item.text].filter(Boolean).join(' · ')}
    >
      <ItemContent item={item} topic={topic} />
    </span>
  );
}

function Counts({ group }: { group: Summary[Zone] }) {
  return (
    <>
      {(['wide', 'narrow'] as const).map((size) => {
        const { count, alert } = group[size];
        return (
          count > 0 && (
            <span className={'extension-count count-' + size} key={size}>
              {alert && <TriangleAlert size={13} />}+{count}
            </span>
          )
        );
      })}
      <ChevronDown size={14} />
    </>
  );
}

type RowProps = { zone: Zone; summary: Summary; topic?: CardContext['topic'] };

// Settings mirror the collapsed card without opening links or loading details.
export function ExtensionRow({ zone, summary, topic }: RowProps) {
  const group = summary[zone];
  if (!group.visible.length) return null;
  return (
    <div className="card-extension-row" data-zone={zone}>
      {group.visible.map((item) => (
        <Sample key={item.id} item={item} topic={topic} />
      ))}
      <span className="extension-expand">
        <Counts group={group} />
      </span>
    </div>
  );
}

function CardZone({
  zone,
  group,
  topic,
  initial,
  change,
  onGit,
  children,
}: {
  onGit?: Props['onGit'];
  topic: Props['topic'];
  zone: Zone;
  group: Summary[Zone];
  initial?: string;
  change: (id?: string) => void;
  children: React.ReactNode;
}) {
  const trigger = React.useRef<HTMLButtonElement>(null);
  const open = initial !== undefined;
  const label = t(zone === 'footer' ? 'extensionFooter' : 'extensionBelowTitle');
  function expand(id: string) {
    trigger.current?.focus({ preventScroll: true });
    change(open ? undefined : id);
  }
  const summary = (
    <>
      {(zone === 'below_title' || !open) &&
        group.visible.map((item) => <ItemSummary key={item.id} item={item} topic={topic} expand={expand} onGit={onGit} />)}
      <Collapsible.Trigger
        ref={trigger}
        className="extension-expand"
        aria-label={label + ' · ' + t(open ? 'collapse' : 'details')}
        title={t(open ? 'collapse' : 'details')}
      >
        <Counts group={group} />
      </Collapsible.Trigger>
    </>
  );
  return (
    <Collapsible.Root
      className="card-extension-row"
      data-zone={zone}
      open={open}
      onOpenChange={(next) => change(next ? '' : undefined)}
      onKeyDown={(event) => {
        if (event.key === 'Escape' && open) {
          event.preventDefault();
          event.stopPropagation();
          trigger.current?.focus({ preventScroll: true });
          change();
        }
      }}
    >
      {zone === 'below_title' ? <div className="extension-tags">{summary}</div> : summary}
      <Collapsible.Panel className="extension-panel">{children}</Collapsible.Panel>
    </Collapsible.Root>
  );
}

export function CardExtensions({ children, ...props }: Props & { children: React.ReactNode }) {
  const { topic, order, zones, api, refresh } = props;
  // An empty string opens from the chevron. An item ID reveals the clicked row.
  const [expanded, setExpanded] = useState<Partial<Record<Zone, string>>>({});
  const legacy = order === defaultExtensions ? topic.source_summary : undefined;
  const primary = legacy?.primary;
  const extra = primary
    ? {
        items: [
          {
            id: primary.id,
            extension: 'sources',
            label: primary.label,
            text: '',
            url: primary.open_url && /^https?:\/\//.test(primary.open_url) ? primary.open_url : undefined,
            platform: primary.platform,
          },
        ],
        total: legacy.target_count,
        alerts: 0,
      }
    : topic.card_extensions;
  const native = nativeItems(props, order);
  const summary = cardItems(order, native, extra, zones);
  const needed = cardZones.some((zone) => expanded[zone] !== undefined && summary[zone].remote);
  const request = useCardDetails(topic, api, needed);
  const details = request.full
    ? cardItems(order, native, { items: request.full, total: request.full.length, alerts: 0 }, zones)
    : summary;
  function row(zone: Zone) {
    const group = summary[zone];
    if (!group.visible.length) return null;
    const initial = expanded[zone];
    return (
      <CardZone
        onGit={props.onGit}
        zone={zone}
        topic={topic}
        group={group}
        initial={initial}
        change={(id) => setExpanded((prev) => ({ ...prev, [zone]: id }))}
      >
        {primary && zone === 'below_title' ? (
          <SourcePanel topic={topic.id} api={api} refresh={refresh} />
        ) : (
          <ExtensionList
            topic={topic}
            api={api}
            refresh={refresh}
            initial={initial ?? ''}
            group={details[zone]}
            request={request}
          />
        )}
      </CardZone>
    );
  }
  return (
    <>
      {row('below_title')}
      {children}
      {row('footer')}
    </>
  );
}
