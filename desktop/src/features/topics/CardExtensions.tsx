import React, { useEffect, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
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
  Pin,
  Puzzle,
  RefreshCw,
  Search,
  TriangleAlert,
  X,
  Link2,
  Bot,
} from 'lucide-react';
import { uiText as t, currentLocale } from '../../i18n';
import { compactNumber, duration } from '../../i18n/format';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { workspaceError } from '../../api/workspace';
import { mobileHostPage } from '../../api/mobileHost';
import { gitPresentation } from '../monitor/MergeQueue';
import { SourceIcon } from '../projects/RadarSourceIcon';
import type { Snapshot } from '../spaces/boardModel';
import type { ExecutionTask } from './TopicExecutionCard';
import { AgentIcon, agentNames, effortLabel, type WorkspaceApi } from './AgentPicker';
import { TopicSources } from './TopicSources';
import { alarming, cardItems, defaultExtensions, extensionName, type ExtensionItem } from './cardExtensionModel';

type Props = {
  topic: Snapshot['topics'][number];
  tasks: ExecutionTask[];
  order: string[];
  api: WorkspaceApi;
  refresh: () => Promise<void>;
  onSources: () => void;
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

const builtins: Record<string, Builtin> = {
  git: {
    icon: ListChecks,
    read: ({ topic }) => {
      const git = gitPresentation(topic.git);
      if (git)
        return {
          text: git.text,
          detail: topic.git?.oid,
          tone: topic.git?.state === 'merged' ? 'positive' : undefined,
        };
    },
  },
  progress: {
    icon: ListChecks,
    read: ({ tasks }) => {
      if (tasks.length > 1)
        return {
          text:
            tasks.filter((t) => t.status === 'completed').length + ' / ' + tasks.length + ' ' + t('progressDone'),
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
      const detail = [
        usage.complete === false ? t('partialUsage') : '',
        ...(
          [
            ['inputTokens', usage.input_tokens],
            ['outputTokens', usage.output_tokens],
            ['cached', usage.cached_input_tokens],
          ] as const
        ).flatMap(([label, n]) => (n == null ? [] : [t(label) + ' ' + n.toLocaleString(currentLocale())])),
      ]
        .filter(Boolean)
        .join(' · ');
      return { text: compactNumber(usage.total_tokens) + (usage.complete === false ? '*' : ''), detail };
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
function ItemSummary({ item, topic, expand }: { item: ExtensionItem; topic: Props['topic']; expand: () => void }) {
  const content = <ItemContent item={item} topic={topic} />;
  const title = [item.label, item.text, item.error && status(item)].filter(Boolean).join(' · ');
  const attrs = {
    'data-tone': item.error ? 'stale' : item.tone,
    'data-extension': item.extension,
    title,
    className: 'card-extension-item',
  };
  return item.url ? (
    <a {...attrs} href={item.url} target="_blank" rel="noreferrer">
      {content}
    </a>
  ) : (
    <button type="button" {...attrs} onClick={expand}>
      {content}
    </button>
  );
}

function topicPins(topic: Props['topic']) {
  return topic.extension_pins ?? (topic.extension_pin ? [topic.extension_pin] : []);
}

type Write = { id: string } & ({ extension: string } | { item_ids: string[] });

function ExtensionPanel({
  topic,
  tasks,
  order,
  api,
  refresh,
  onSources,
  close,
  initial,
}: Props & { close: () => void; initial: string }) {
  const ref = workspaceRef(topic.id),
    canWrite = !mobileHostPage || !ref.hostId;
  const [details, setDetails] = useState<{ revision: string; items: ExtensionItem[] }>();
  const [readError, setReadError] = useState('');
  const [failure, setFailure] = useState<{ error: string; action: Write }>();
  const [busy, setBusy] = useState<Write>();
  const [q, setQ] = useState(''),
    [alertsOnly, setAlertsOnly] = useState(false),
    [limit, setLimit] = useState(20);
  const [version, reload] = useState(0);
  const revision = topic.card_extensions?.revision;
  const full = details?.revision === revision ? details?.items : undefined;
  const read = React.useEffectEvent(() =>
    api<{ items: ExtensionItem[] }>('cardExtensionItems', { id: ref.id, executor: ref.hostId }),
  );
  useEffect(() => {
    setReadError('');
    if (!revision) return;
    let active = true;
    read()
      .then(({ items }) => {
        if (active) setDetails({ revision, items });
      })
      .catch((e) => {
        if (active) setReadError(workspaceError(e));
      });
    return () => {
      active = false;
    };
  }, [revision, version, ref.id, ref.hostId]);
  const summary = full
    ? { items: full, total: full.length, alerts: full.filter(alarming).length }
    : topic.card_extensions;
  const { items, pinned, total, alerts } = cardItems(order, nativeItems({ topic, tasks }, order), summary, topicPins(topic));
  const pins = pinned.map((item) => item.id);
  const pinCount = t('cardPinCount', { value: pins.length });
  const pinSummary = [pinCount, ...pinned.map((item) => item.label)].join(' · ');
  const query = q.trim().toLocaleLowerCase();
  const filtered = items.filter(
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
    if (!initial || revealed.current || (topic.card_extensions && !full)) return;
    if (!target.current) {
      const index = items.findIndex((item) => item.id === initial);
      if (index >= limit) setLimit(index + 1);
      return;
    }
    revealed.current = true;
    target.current.scrollIntoView({ block: 'nearest' });
  }, [initial, items, limit, full, topic.card_extensions]);
  async function mutate(action: Write) {
    if (busy) return;
    setBusy(action);
    setFailure(undefined);
    try {
      const target = { hostId: ref.hostId, id: ref.id };
      if ('extension' in action) await api('refreshCardExtension', { ...target, extension: action.extension });
      else await api('pinCardItem', { ...target, item_ids: action.item_ids });
      await refresh();
    } catch (e) {
      setFailure({ error: workspaceError(e), action });
    } finally {
      setBusy(undefined);
    }
  }
  const sources = items.some((i) => i.extension === 'sources');
  return (
    <>
      <header className="topic-sources-heading">
        <h2 title={t('cardExtensions')}>
          {t(sources ? 'cardExtensionsShort' : 'cardExtensions')} <span>{total}</span>
        </h2>
        {canWrite && (
          <span className="extension-pin-count" role="status" title={pinSummary} data-full={pins.length === 2}>
            <Pin size={13} aria-hidden="true" />
            <span aria-hidden="true">{pins.length}/2</span>
            <span className="sr-only">{pinSummary}</span>
          </span>
        )}
        {sources && (
          <button
            type="button"
            className="extension-source-link"
            title={t('linkedSources')}
            aria-label={t('linkedSources')}
            onClick={() => {
              close();
              onSources();
            }}
          >
            <Link2 size={14} />
            <span>{t('linkedSources')}</span>
          </button>
        )}
        <button type="button" aria-label={t('dismissProject')} onClick={close}>
          <X size={16} />
        </button>
      </header>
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
        className="topic-sources-list"
        key={q + alertsOnly}
        onScroll={(e) => {
          const el = e.currentTarget;
          if (el.scrollHeight - el.scrollTop - el.clientHeight < 90 && limit < filtered.length)
            setLimit(limit + 20);
        }}
      >
        {filtered.slice(0, limit).map((item) => {
          const position = pins.indexOf(item.id) + 1;
          const atLimit = !position && pins.length === 2;
          const pinAction = t(position ? 'unpinCardItem' : 'pinCardItem', { value: item.label });
          const label = item.url ? (
            <a href={item.url} target="_blank" rel="noreferrer">
              {item.label}
              <ArrowUpRight size={13} />
            </a>
          ) : (
            item.label
          );
          const pinning = busy?.id === item.id && 'item_ids' in busy;
          const retrying = busy?.id === item.id && 'extension' in busy;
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
                {item.detail && <small>{item.detail}</small>}
                {item.error && (
                  <small>
                    {status(item)}
                    {item.checked_at && ' · ' + new Date(item.checked_at).toLocaleString(currentLocale())}
                    {canWrite && item.error !== 'rate_limited' && (
                      <button
                        type="button"
                        disabled={!!busy}
                        aria-label={t('retry')}
                        onClick={() => mutate({ id: item.id, extension: item.provider || item.extension })}
                      >
                        <RefreshCw size={14} className={retrying ? 'spin' : undefined} />
                      </button>
                    )}
                  </small>
                )}
              </div>
              {canWrite && (
                <button
                  className="extension-pin"
                  type="button"
                  aria-pressed={!!position}
                  aria-disabled={!!busy || atLimit}
                  aria-busy={pinning}
                  aria-label={pinAction}
                  aria-description={atLimit ? pinSummary : undefined}
                  title={atLimit ? pinSummary : pinAction}
                  onClick={() => {
                    if (atLimit) return;
                    const item_ids = position ? pins.filter((id) => id !== item.id) : [...pins, item.id];
                    void mutate({ id: item.id, item_ids });
                  }}
                >
                  {pinning ? <RefreshCw size={14} className="spin" /> : (
                    <span key={position} aria-hidden="true">
                      <Pin size={14} fill={position ? 'currentColor' : 'none'} />
                      {position || null}
                    </span>
                  )}
                </button>
              )}
            </div>
          );
        })}
        {!filtered.length && <div className="topic-source-empty">{t('noResults')}</div>}
      </div>
      {(failure || readError) && (
        <div className="topic-source-error" role="alert">
          {failure?.error || readError}
          <button
            type="button"
            aria-label={t('retry')}
            onClick={() => (failure ? mutate(failure.action) : reload((v) => v + 1))}
          >
            <RefreshCw size={14} />
          </button>
        </div>
      )}
    </>
  );
}

export function ExtensionCounts({ first, second, total, alerts }: ReturnType<typeof cardItems>) {
  if (!first) return null;
  function count(n: number, alert: boolean) {
    return (
      <span className={'extension-count count-' + n}>
        {alert && <TriangleAlert size={13} />}
        {total > n ? '+' + (total - n) : ''}
      </span>
    );
  }
  const hidden = alerts - Number(alarming(first));
  return (
    <>
      {count(1, hidden > 0)}
      {second && count(2, hidden > Number(alarming(second)))}
      <ChevronDown size={13} />
    </>
  );
}

export function CardExtensions(props: Props) {
  const { topic, order } = props;
  const [open, setOpen] = useState<string | null>(null);
  const summary = cardItems(order, nativeItems(props, order), topic.card_extensions, topicPins(topic));
  if (order === defaultExtensions && topic.source_summary?.primary)
    return (
      <TopicSources topic={topic.id} summary={topic.source_summary} api={props.api} refresh={props.refresh} />
    );
  const { first, second } = summary;
  if (!first) return null;
  return (
    <Popover.Root open={open !== null} onOpenChange={(value) => setOpen(value ? '' : null)}>
      <div className="card-extension-row" data-pair={!!second}>
        <ItemSummary item={first} topic={topic} expand={() => setOpen(first.id)} />
        {second && <ItemSummary item={second} topic={topic} expand={() => setOpen(second.id)} />}
        <Popover.Trigger className="extension-expand" aria-label={t('cardExtensions')} title={t('cardExtensions')}>
          <ExtensionCounts {...summary} />
        </Popover.Trigger>
      </div>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner
          className="base-positioner topic-sources-positioner"
          side="bottom"
          align="end"
          sideOffset={6}
          collisionPadding={12}
        >
          <Popover.Popup
            className="base-popup topic-sources-popup extension-panel"
            aria-label={t('cardExtensions')}
          >
            {open !== null && <ExtensionPanel {...props} initial={open} close={() => setOpen(null)} />}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
