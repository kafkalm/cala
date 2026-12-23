import { rateNumber } from '../../i18n/format';
import { currentLocale, uiText } from '../../i18n';
import { newId } from '../../ui/newId';
import { TooltipButton } from '../../ui/TooltipButton';
import { useEffect, useRef, useState } from 'react';
import { Drawer } from '@base-ui/react/drawer';
import { Popover } from '@base-ui/react/popover';
import { ArrowRightToLine, Circle, ChevronRight, LoaderCircle } from 'lucide-react';
import type { SessionTask } from './transcript';

type Usage = SessionTask['session']['context_usage'];

type CompactOperation = { id: string; status: 'running' | 'succeeded' | 'failed'; error: string | null };
type CompactStatus = {
  supported: boolean;
  can_compact: boolean;
  reason: string | null;
  operation: CompactOperation | null;
};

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
  skills: Detail[];
};
type Row = { kind: Group; tokens: number; details: Detail[] };

function contextRows(data: Breakdown) {
  const rows: Row[] = [];
  const conversation: Row = { kind: 'conversation', tokens: 0, details: [] };
  const instructions: Row = { kind: 'instructions', tokens: 0, details: [] };
  for (const { kind, tokens } of data.parts) {
    if (kind === 'skills') {
      const details = [...data.skills];
      if (data.catalogs)
        details.unshift({
          name: uiText('contextCatalog') + (data.catalogs > 1 ? ' ×' + data.catalogs : ''),
          tokens: data.catalog_tokens,
        });
      rows.push({ kind, tokens, details });
    } else if (kind === 'system' || kind === 'tools' || kind === 'other') {
      rows.push({ kind, tokens, details: [] });
    } else {
      const group = kind === 'messages' || kind === 'results' || kind === 'calls' ? conversation : instructions;
      group.tokens += tokens;
      group.details.push({ name: uiText(subcategories[kind]), tokens });
    }
  }
  if (conversation.tokens) rows.push(conversation);
  if (instructions.tokens) rows.push(instructions);
  // Keep the rows and disclosure targets in place as a live turn grows.
  const order = Object.keys(categories);
  return rows.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind));
}

function ContextParts({ rows, total }: { rows: Row[]; total: number }) {
  const count = (n: number) => n.toLocaleString(currentLocale());
  const share = (n: number) => (n / total < 0.001 ? '<0.1%' : rateNumber((n * 100) / total) + '%');
  return (
    <div className="context-parts">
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
            <span>{count(tokens)}</span>
            <span>{share(tokens)}</span>
          </>
        );
        if (!details.length)
          return (
            <div className="context-row" key={kind}>
              {row}
            </div>
          );
        return (
          <details key={kind} data-kind={kind}>
            <summary className="context-row">
              {row}
              <ChevronRight size={14} aria-hidden="true" />
            </summary>
            <div className="context-details" style={{ background: 'color-mix(in srgb,' + color + ' 9%,transparent)' }}>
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
  sheet = false,
  emptyMeter: EmptyMeter = Circle,
}: {
  sheet?: boolean;
  usage: Usage;
  emptyMeter?: typeof Circle;
  id: string;
  api: <T>(op: string, args?: unknown) => Promise<T>;
  onCompacted: () => void;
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
  const running = sending || status?.operation?.status === 'running';
  const [breakdown, setBreakdown] = useState<Breakdown | null | undefined>();
  const measured = meter?.used_tokens;
  useEffect(() => {
    if (!open || running || !measured) {
      setBreakdown(undefined);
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
  }, [id, open, running, measured]);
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
    if (sending || !status?.can_compact) return;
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
  const reasons: Record<string, string> = {
    unsupported: uiText('thisAgentDoesNotSupportCompaction'),
    compacting: uiText('compacting'),
    waiting_for_user: uiText('resolveThePendingRequestFirst'),
    running: uiText('availableAfterThisTurn'),
    no_session: uiText('sessionHasNotStarted'),
    session_offline: uiText('sessionIsOffline'),
    switch_pending: uiText('agentSwitchPending'),
  };
  const disabled = running || !status?.can_compact;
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
      {running ? reasons.compacting : uiText('compact')}
    </button>
  );
  const rows = breakdown ? contextRows(breakdown) : [];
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
        {open && !!measured && !running && breakdown === undefined && (
          <LoaderCircle size={13} className="spin" aria-hidden="true" />
        )}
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
            {rows.map(({ kind, tokens }) => (
              <i key={kind} style={{ flex: tokens, background: categories[kind][1] }} />
            ))}
          </span>
        )}
      </div>
      {breakdown && <ContextParts rows={rows} total={breakdown.used_tokens} />}
      <div className="context-window-footer">
        {hint && !sheet ? (
          <TooltipButton render={<span />} label={hint} side="left">
            {compactButton}
          </TooltipButton>
        ) : compactButton}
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
