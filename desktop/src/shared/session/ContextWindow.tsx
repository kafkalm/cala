import { rateNumber } from '../../i18n/format';
import { currentLocale, uiText } from '../../i18n';
import { newId } from '../../ui/newId';
import { TooltipButton } from '../../ui/TooltipButton';
import { useEffect, useRef, useState } from 'react';
import { Drawer } from '@base-ui/react/drawer';
import { Popover } from '@base-ui/react/popover';
import { ArrowRightToLine, Circle, ChevronRight, LoaderCircle, Search } from 'lucide-react';
import type { SessionTask } from './transcript';

type Usage = SessionTask['session']['context_usage'];

type CompactOperation = { id: string; status: 'running' | 'succeeded' | 'cancelled' | 'failed'; error: string | null };
type CompactStatus = {
  supported: boolean;
  can_compact: boolean;
  reason: string | null;
  operation: CompactOperation | null;
};

function compactReasons(): Record<string, string> {
  return {
    unsupported: uiText('thisAgentDoesNotSupportCompaction'),
    compacting: uiText('compacting'),
    waiting_for_user: uiText('resolveThePendingRequestFirst'),
    running: uiText('availableAfterThisTurn'),
    no_session: uiText('sessionHasNotStarted'),
    session_offline: uiText('sessionIsOffline'),
    switch_pending: uiText('agentSwitchPending'),
  };
}

export function compactError(message: string) {
  const reasons = compactReasons();
  return reasons[message.replace(/^HTTP 409[: ·]+/, '')] ?? message;
}

const categories = {
  conversation: ['contextConversation', '#4385f8'],
  skills: ['contextSkills', '#9568ec'],
  system: ['contextSystem', '#25b2a4'],
  tools: ['contextTools', '#f79639'],
  instructions: ['contextInstructions', '#6bac67'],
  other: ['contextOther', '#9da3af'],
} as const;
const subcategories = {
  messages: 'contextMessages',
  results: 'contextResults',
  calls: 'contextCalls',
  developer: 'contextDeveloper',
  memory: 'contextMemory',
  instructions: 'contextProject',
} as const;
type Detail = { name: string; tokens: number };
type Group = keyof typeof categories;
type Breakdown = NonNullable<Usage> & {
  parts: { kind: Exclude<Group, 'conversation'> | keyof typeof subcategories; tokens: number }[];
  catalogs: number;
  catalog_tokens: number;
  catalog_entries?: (Detail & { occurrences: number })[];
  skills: Detail[];
};
type Row = { kind: Group; tokens: number; details: Detail[] };
const groupOrder = Object.keys(categories) as Group[];

function contextRows(data: Breakdown | null | undefined) {
  // Reserve the same rows from the first frame. Only measured values fill the meter.
  const rows = new Map<Group, Row>(groupOrder.map((kind) => [kind, { kind, tokens: 0, details: [] }]));
  for (const { kind, tokens } of data?.parts ?? []) {
    if (kind === 'skills' || kind === 'system' || kind === 'tools' || kind === 'other') {
      rows.get(kind)!.tokens = tokens;
    } else {
      const group = rows.get(
        kind === 'messages' || kind === 'results' || kind === 'calls' ? 'conversation' : 'instructions',
      )!;
      group.tokens += tokens;
      group.details.push({ name: uiText(subcategories[kind]), tokens });
    }
  }
  return [...rows.values()];
}

const count = (n: number) => n.toLocaleString(currentLocale());

function SkillDetails({ data }: { data: Breakdown }) {
  const [query, setQuery] = useState('');
  const entries = new Map<string, { name: string; catalog: number; body: number; occurrences: number }>();
  let shared = data.catalog_tokens;
  for (const { name, tokens, occurrences } of data.catalog_entries ?? []) {
    shared -= tokens;
    entries.set(name, { name, catalog: tokens, body: 0, occurrences });
  }
  for (const { name, tokens } of data.skills) {
    const entry = entries.get(name);
    if (entry) entry.body = tokens;
    else entries.set(name, { name, catalog: 0, body: tokens, occurrences: 0 });
  }
  const needle = query.trim().toLowerCase();
  const matches = [...entries.values()]
    .filter((entry) => entry.name.toLowerCase().includes(needle))
    .sort((a, b) => b.catalog + b.body - a.catalog - a.body || a.name.localeCompare(b.name));
  const search = uiText('contextSkillSearch', { count: entries.size });
  const searchable = entries.size > 6;
  return (
    <div className="context-skills">
      {data.catalogs > 0 && (
        <div className="context-skill-meta">
          <span>{uiText('contextCatalogCount', { count: data.catalogs })}</span>
          {shared > 0 && (
            <span>
              {data.catalog_entries?.length
                ? uiText('contextCatalogShared', { tokens: count(shared) })
                : uiText('contextCatalog') + ' ' + count(shared)}
            </span>
          )}
        </div>
      )}
      {!!entries.size && (
        <>
          <div className="context-skill-line context-skill-head">
            {searchable ? (
              <label>
                <Search size={13} aria-hidden="true" />
                <input
                  type="search"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={search}
                  aria-label={search}
                />
              </label>
            ) : (
              <span>{uiText('contextSkills')}</span>
            )}
            <span>{uiText('contextSkillListings')}</span>
            <span>{uiText('tokenUnit')}</span>
          </div>
          <div className="context-skill-list" data-searchable={searchable} key={needle}>
            {matches.map(({ name, catalog, occurrences, body }) => (
              <div className="context-skill-line" key={name}>
                <span>
                  {name}
                  {body > 0 && (
                    <small>{uiText('contextSkillSources', { catalog: count(catalog), body: count(body) })}</small>
                  )}
                </span>
                <span>{occurrences || '—'}</span>
                <span>{count(catalog + body)}</span>
              </div>
            ))}
            {!matches.length && <div className="context-skills-empty">{uiText('noMatches')}</div>}
          </div>
        </>
      )}
    </div>
  );
}

function ContextParts({ rows, data, loading }: { rows: Row[]; data: Breakdown | null | undefined; loading: boolean }) {
  const [skillsOpen, setSkillsOpen] = useState(false);
  const share = (n: number, total: number) => (n / total < 0.001 ? '<0.1%' : rateNumber((n * 100) / total) + '%');
  const placeholder = loading ? null : '—';
  return (
    <div className="context-parts" aria-busy={loading}>
      <div className="context-row context-columns">
        <span>{uiText('contextEstimate')}</span>
        <span>{uiText('tokenUnit')}</span>
        <span>{uiText('contextShare')}</span>
      </div>
      {rows.map(({ kind, tokens, details }) => {
        const [label, color] = categories[kind];
        const row = (
          <>
            <span>
              <i style={{ background: color }} />
              {uiText(label)}
            </span>
            <span>{tokens ? count(tokens) : placeholder}</span>
            <span>{data && tokens ? share(tokens, data.used_tokens) : placeholder}</span>
          </>
        );
        const skills = kind === 'skills' && data && (data.catalogs > 0 || data.skills.length > 0);
        if (!details.length && !skills)
          return (
            <div className="context-row" key={kind} data-kind={kind}>
              {row}
            </div>
          );
        return (
          <details
            key={kind}
            data-kind={kind}
            onToggle={skills ? (e) => setSkillsOpen(e.currentTarget.open) : undefined}
          >
            <summary className="context-row">
              {row}
              <ChevronRight size={14} aria-hidden="true" />
            </summary>
            <div className="context-details" style={{ background: 'color-mix(in srgb,' + color + ' 9%,transparent)' }}>
              {skills && skillsOpen && <SkillDetails data={data} />}
              {details.map(({ name, tokens }) => (
                <div className="context-row" key={name}>
                  <span>{name}</span>
                  <span>{count(tokens)}</span>
                </div>
              ))}
            </div>
          </details>
        );
      })}
    </div>
  );
}

export function ContextWindow({
  usage: meter,
  id,
  api,
  onCompacted,
  onOperation,
  sheet = false,
  emptyMeter: EmptyMeter = Circle,
}: {
  sheet?: boolean;
  usage: Usage;
  emptyMeter?: typeof Circle;
  id: string;
  api: <T>(op: string, args?: unknown) => Promise<T>;
  onCompacted: () => void;
  onOperation: (operation?: string) => void;
}) {
  const [open, setOpen] = useState(false),
    [status, setStatus] = useState<CompactStatus | null>(null),
    [error, setError] = useState(''),
    [sending, setSending] = useState(false);
  const key = useRef<string | null>(null),
    seen = useRef<string | null>(null),
    previous = useRef<string | null>(null);
  const latest = useRef({ api, onCompacted });
  latest.current = { api, onCompacted };
  const activeId = status?.operation?.status === 'running' ? status.operation.id : undefined;
  useEffect(() => {
    if (!activeId) return;
    onOperation(activeId);
    return () => onOperation();
  }, [activeId, onOperation]);
  const running = sending || !!activeId;
  const [breakdown, setBreakdown] = useState<Breakdown | null | undefined>();
  const measured = meter?.used_tokens;
  useEffect(() => {
    if (running || !measured) {
      setBreakdown(undefined);
      return;
    }
    if (!open) {
      setBreakdown((last) =>
        last?.used_tokens === measured && last.limit_tokens === meter?.limit_tokens ? last : undefined,
      );
      return;
    }
    let active = true;
    void latest.current
      .api<Breakdown | null>('contextBreakdown', { id })
      .then((data) => {
        if (active) setBreakdown(data);
      })
      .catch(() => {
        if (active) setBreakdown(null);
      });
    return () => {
      active = false;
    };
  }, [id, open, running, measured, meter?.limit_tokens]);
  useEffect(() => {
    if (!open && !running) return;
    let active = true,
      timer: ReturnType<typeof setTimeout>;
    async function read() {
      try {
        const next = await latest.current.api<CompactStatus>('compactStatus', { id });
        if (!active) return;
        setStatus(next);
        setError('');
        const op = next.operation;
        if (op && op.status !== 'running') {
          if (op.id !== previous.current) key.current = null;
          if (op.status === 'succeeded' && seen.current !== op.id) {
            seen.current = op.id;
            latest.current.onCompacted();
          }
        }
      } catch (e) {
        if (active) setError(String(e));
      }
      if (active) timer = setTimeout(read, 2000);
    }
    void read();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [id, open, running]);
  async function compact() {
    if (sending || !status) return;
    if (activeId) {
      setSending(true);
      try {
        await latest.current.api('stop', { id, compactId: activeId });
        setStatus(await latest.current.api<CompactStatus>('compactStatus', { id }));
      } catch (e) {
        setError(String(e));
      } finally {
        setSending(false);
      }
      return;
    }
    if (!status.can_compact) return;
    setSending(true);
    setError('');
    if (!key.current) {
      key.current = newId();
      previous.current = status.operation?.id ?? null;
    }
    try {
      const operation = await latest.current.api<CompactOperation>('compactSession', {
        id,
        idempotencyKey: key.current,
      });
      key.current = null;
      setStatus({
        ...status,
        can_compact: false,
        reason: 'compacting',
        operation: operation.status ? operation : null,
      });
    } catch (e) {
      setError(String(e));
      try {
        setStatus(await latest.current.api<CompactStatus>('compactStatus', { id }));
      } catch {}
      if (String(e).includes('409')) key.current = null;
    } finally {
      setSending(false);
    }
  }
  const usage = breakdown ?? meter;
  const used = usage?.remaining_percent == null ? null : 100 - usage.remaining_percent;
  const level = used == null ? 'unknown' : used >= 90 ? 'critical' : used >= 60 ? 'warning' : 'normal';
  const label = uiText('contextWindow');
  const format = (n: number | null | undefined) => (n == null ? '—' : n.toLocaleString(currentLocale()));
  const reasons = compactReasons();
  const disabled = sending || (!activeId && !status?.can_compact);
  const hint = disabled && status?.reason ? reasons[status.reason] || status.reason : undefined;
  const notice =
    error ||
    (status?.operation?.status === 'failed'
      ? status.operation.error || uiText('compactionFailed')
      : !disabled && status?.operation?.status === 'succeeded'
        ? uiText('compacted')
        : '');
  const compactButton = (
    <button type="button" disabled={disabled} aria-description={hint} onClick={() => void compact()}>
      {running ? (
        <LoaderCircle size={14} className="spin" aria-hidden="true" />
      ) : (
        <ArrowRightToLine size={14} aria-hidden="true" />
      )}
      {activeId && !sending ? uiText('chatStop') : running ? reasons.compacting : uiText('compact')}
    </button>
  );
  const loading = !!measured && !running && breakdown === undefined;
  const rows = contextRows(breakdown);
  const container = document.querySelector<HTMLElement>('.workspace-app');
  const Title = sheet ? Drawer.Title : Popover.Title;
  const trigger = (
    <button type="button" className="session-context-meter" data-context-level={level} aria-label={label} title={label}>
      {used != null ? (
        <svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20">
          <circle cx="10" cy="10" r="8" fill="none" stroke="currentColor" strokeWidth="2" opacity=".18" />
          <circle
            cx="10"
            cy="10"
            r="8"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            pathLength="100"
            strokeDasharray={`${used} 100`}
            transform="rotate(-90 10 10)"
          />
        </svg>
      ) : (
        <EmptyMeter size={20} aria-hidden="true" />
      )}
      <span>{used == null ? '—' : `${used}%`}</span>
    </button>
  );
  const content = (
    <>
      <div className="context-window-heading">
        <Title>{label}</Title>
        <span>{uiText('contextUsedPercent', { value: used == null ? '—' : `${used}%` })}</span>
      </div>
      <div className="context-total">
        <span>
          {format(usage?.used_tokens)} / {format(usage?.limit_tokens)} <small>{uiText('tokenUnit')}</small>
        </span>
        {loading && <LoaderCircle size={13} className="spin" aria-hidden="true" />}
      </div>
      <div
        className="context-window-track"
        role="meter"
        aria-label={uiText('contextUsed')}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={used == null ? undefined : used}
        aria-valuetext={used == null ? uiText('noMeasurement') : `${used}%`}
      >
        {used != null && (
          <span style={{ width: `${used}%` }}>
            {breakdown &&
              rows.map(({ kind, tokens }) => (
                <i key={kind} style={{ flex: tokens, background: categories[kind][1] }} />
              ))}
          </span>
        )}
      </div>
      <ContextParts rows={rows} data={breakdown} loading={loading} />
      <div className="context-window-footer">
        {hint && !sheet ? (
          <TooltipButton render={<span />} label={hint} side="left">
            {compactButton}
          </TooltipButton>
        ) : (
          compactButton
        )}
        {notice && (
          <p className="context-window-notice" role={error ? 'alert' : 'status'}>
            {notice}
          </p>
        )}
      </div>
    </>
  );
  if (sheet)
    return (
      <Drawer.Root open={open} onOpenChange={setOpen} swipeDirection="down">
        <Drawer.Trigger render={trigger} />
        <Drawer.Portal container={container}>
          <Drawer.Backdrop className="ios-bot-shade" />
          <Drawer.Viewport className="ios-bot-viewport usage-viewport">
            <Drawer.Popup className="context-window usage-sheet" data-context-level={level} initialFocus={false}>
              <div className="usage-grabber" />
              {content}
            </Drawer.Popup>
          </Drawer.Viewport>
        </Drawer.Portal>
      </Drawer.Root>
    );
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger render={trigger} />
      <Popover.Portal container={container}>
        <Popover.Positioner className="base-positioner" side="top" align="end" sideOffset={10} collisionPadding={12}>
          <Popover.Popup className="context-window base-popup" data-context-level={level}>
            {content}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
