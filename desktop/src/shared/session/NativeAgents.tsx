import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Drawer } from '@base-ui/react/drawer';
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  CircleCheck,
  CircleHelp,
  CircleMinus,
  CircleX,
  Copy,
  LoaderCircle,
  Maximize2,
  RotateCw,
  Search,
  X,
} from 'lucide-react';
import { uiText, type MessageKey } from '../../i18n';
import { duration } from '../../i18n/format';
import { AgentIcon } from '../topics/AgentPicker';
import { WorkingTime } from '../WorkingTime';
import { copyText } from './SessionFiles';
import type { NativeAgent, NativeAgentTurn } from './transcript';

const LARGE_THRESHOLD = 8;
const PINNED_ANOMALY_LIMIT = 2;

const statusLabels: Record<NativeAgent['status'], MessageKey> = {
  running: 'running',
  completed: 'boardDone',
  failed: 'taskFailed',
  interrupted: 'botInterrupted',
  unknown: 'unknown',
};

type FilterKey = 'all' | 'running' | 'failed' | 'interrupted' | 'completed';

export interface SubagentViewOptions {
  sheet?: boolean;
  sideBySide?: boolean;
  selected?: { entryId: string; agentId: string };
  onInspect?: (entryId: string, agentId: string, order?: string[]) => void;
  onLoadDetail?: (eventIds: number[]) => void;
}

export function hasAgentDetail(row: NativeAgent): boolean {
  return Boolean(row.prompt?.trim() || row.message?.trim() || row.previous?.length);
}

export function agentTitle(row: NativeAgent, index = 0): string {
  if (row.name?.trim()) return row.name.trim();
  if (row.role?.trim()) return row.role.trim();
  const promptLine = firstNonEmptyLine(row.prompt);
  if (promptLine) return promptLine;
  return String(index + 1);
}

function firstNonEmptyLine(text?: string): string {
  if (!text) return '';
  return text.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? '';
}

function plainPreview(text?: string): string {
  const line = firstNonEmptyLine(text);
  return line
    .replace(/^#{1,6}\s+/, '')
    .replace(/^[-*+]\s+/, '')
    .replace(/[*_`~]/g, '')
    .trim();
}

function isAnomaly(status: NativeAgent['status']): boolean {
  return status === 'failed' || status === 'interrupted';
}

function elapsedMs(row: Pick<NativeAgent, 'durationMs' | 'startedAt' | 'finishedAt'>): number | undefined {
  if (row.durationMs !== undefined && Number.isFinite(row.durationMs) && row.durationMs >= 0) return row.durationMs;
  if (!row.startedAt || !row.finishedAt) return undefined;
  const start = Date.parse(row.startedAt);
  const end = Date.parse(row.finishedAt);
  if (!Number.isFinite(start) || !Number.isFinite(end) || end < start) return undefined;
  return end - start;
}

function formatDuration(ms: number): string {
  return ms < 1000 ? '<' + duration(1000) : duration(ms);
}

function AgentDuration({ row, working }: { row: NativeAgent; working?: boolean }) {
  if (row.status === 'running' && working && row.startedAt) {
    const since = Date.parse(row.startedAt);
    if (Number.isFinite(since)) {
      return <span className="native-agent-time"><WorkingTime since={since} /></span>;
    }
  }
  const ms = elapsedMs(row);
  if (ms === undefined) return null;
  return <span className="native-agent-time">{formatDuration(ms)}</span>;
}

export function AgentStatusIcon({
  status,
  working = false,
  size = 15,
}: {
  status: NativeAgent['status'];
  working?: boolean;
  size?: number;
}) {
  if (status === 'running') {
    return <LoaderCircle size={size} className={working ? 'native-agent-status status-spin' : 'native-agent-status'} data-status="running" aria-hidden="true" />;
  }
  if (status === 'completed') {
    return <CircleCheck size={size} className="native-agent-status" data-status="completed" aria-hidden="true" />;
  }
  if (status === 'failed') {
    return <CircleX size={size} className="native-agent-status" data-status="failed" aria-hidden="true" />;
  }
  if (status === 'interrupted') {
    return <CircleMinus size={size} className="native-agent-status" data-status="interrupted" aria-hidden="true" />;
  }
  return <CircleHelp size={size} className="native-agent-status" data-status="unknown" aria-hidden="true" />;
}

function CopyAction({ text, fullWidth = false }: { text: string; fullWidth?: boolean }) {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle');
  useEffect(() => {
    if (state === 'idle') return;
    const timer = setTimeout(() => setState('idle'), 1800);
    return () => clearTimeout(timer);
  }, [state]);
  const label = uiText(state === 'copied' ? 'copied' : state === 'failed' ? 'copyFailed' : 'copy');
  async function copy(e: React.MouseEvent) {
    e.stopPropagation();
    try {
      await copyText(text);
      setState('copied');
    } catch {
      setState('failed');
    }
  }
  return (
    <button
      type="button"
      className={fullWidth ? 'native-agent-copy-full' : 'native-agent-icon-btn'}
      data-state={state}
      title={label}
      aria-label={label}
      onClick={(e) => void copy(e)}
    >
      {state === 'copied' ? <Check size={14} /> : state === 'failed' ? <X size={14} /> : <Copy size={14} />}
      {fullWidth && <span>{label}</span>}
    </button>
  );
}

function PreviousRoundItem({
  turn,
  renderMarkdown,
}: {
  turn: NativeAgentTurn;
  renderMarkdown: (text: string) => React.ReactNode;
}) {
  const ms = elapsedMs(turn);
  return (
    <div className="native-agent-prior-item">
      <div className="native-agent-prior-head">
        <AgentStatusIcon status={turn.status} size={13} />
        <strong>{uiText('subagentRound', { count: turn.round })}</strong>
        <small data-status={turn.status}>{uiText(statusLabels[turn.status])}</small>
        {ms !== undefined && <span className="native-agent-time">{formatDuration(ms)}</span>}
      </div>
      {turn.prompt && <p className="native-agent-prior-prompt">{turn.prompt}</p>}
      {turn.message && (
        <div className="native-agent-result" data-status={turn.status}>
          {renderMarkdown(turn.message)}
        </div>
      )}
    </div>
  );
}

export function NativeAgentDetailBody({
  row,
  working,
  inline = false,
  onOpenSide,
  renderMarkdown,
}: {
  row: NativeAgent;
  working?: boolean;
  inline?: boolean;
  onOpenSide?: () => void;
  renderMarkdown: (text: string) => React.ReactNode;
}) {
  const [promptExpanded, setPromptExpanded] = useState(false);
  const copyPayload = row.message?.trim() || row.prompt?.trim() || '';
  const longPrompt = Boolean(row.prompt && (row.prompt.length > 160 || row.prompt.includes('\n')));
  const ms = elapsedMs(row);

  if (inline) {
    return (
      <div className="native-agent-inline-detail" data-status={row.status}>
        <div className="native-agent-inline-top">
          {row.prompt ? (
            <div className="native-agent-inline-prompt" data-expanded={promptExpanded || undefined}>
              <span className="native-agent-section-label">{uiText('subagentPrompt')}</span>
              <p>{row.prompt}</p>
              {longPrompt && (
                <button
                  type="button"
                  className="native-agent-text-btn"
                  onClick={() => setPromptExpanded((v) => !v)}
                >
                  {uiText(promptExpanded ? 'collapse' : 'readMore')}
                </button>
              )}
            </div>
          ) : (
            <span className="native-agent-section-label">{uiText('results')}</span>
          )}
          <div className="native-agent-inline-actions">
            {copyPayload && <CopyAction text={copyPayload} />}
            {onOpenSide && (
              <button
                type="button"
                className="native-agent-icon-btn"
                title={uiText('subagentOpenSide')}
                aria-label={uiText('subagentOpenSide')}
                onClick={onOpenSide}
              >
                <Maximize2 size={14} />
              </button>
            )}
          </div>
        </div>
        {row.message ? (
          <div className="native-agent-result" data-status={row.status}>
            {renderMarkdown(row.message)}
          </div>
        ) : row.liveNote ? (
          <div className="native-agent-live-block">{row.liveNote}</div>
        ) : null}
        {row.previous && row.previous.length > 0 && (
          <details className="native-agent-disclosure">
            <summary>
              <ChevronRight size={14} aria-hidden="true" />
              <span>{uiText('subagentPreviousRounds', { count: row.previous.length })}</span>
            </summary>
            <div className="native-agent-prior-list">
              {row.previous.map((turn) => (
                <PreviousRoundItem key={turn.round} turn={turn} renderMarkdown={renderMarkdown} />
              ))}
            </div>
          </details>
        )}
      </div>
    );
  }

  const lastPrior = row.previous?.at(-1);
  const lastPriorMs = lastPrior ? elapsedMs(lastPrior) : undefined;

  return (
    <div className="native-agent-pane-body">
      <div className="native-agent-meta-strip">
        <span className="native-agent-status-pill" data-status={row.status}>
          {uiText(statusLabels[row.status])}
        </span>
        {row.model && <span className="native-agent-meta-text">{row.model}</span>}
        {row.role && row.role !== row.name && <span className="native-agent-meta-text">{row.role}</span>}
        {row.status === 'running' && working && row.startedAt ? (
          <AgentDuration row={row} working />
        ) : (
          ms !== undefined && <span className="native-agent-meta-text">{formatDuration(ms)}</span>
        )}
        {row.continued && (
          <span className="native-agent-followup-pill">
            <RotateCw size={11} aria-hidden="true" />
            {uiText('subagentFollowup')}
            {row.round && row.round > 1 ? ' · ' + uiText('subagentRound', { count: row.round }) : ''}
          </span>
        )}
      </div>

        {row.prompt && (
        <details className="native-agent-disclosure">
          <summary>
            <ChevronRight size={14} aria-hidden="true" />
            <strong>{uiText('subagentPrompt')}</strong>
            <span className="native-agent-disclosure-preview">{plainPreview(row.prompt)}</span>
          </summary>
          <p className="native-agent-prompt-full">{row.prompt}</p>
        </details>
      )}

      {row.previous && row.previous.length > 0 && (
        <details className="native-agent-disclosure">
          <summary>
            <ChevronRight size={14} aria-hidden="true" />
            <strong>{uiText('subagentPreviousRounds', { count: row.previous.length })}</strong>
            {lastPrior && (
              <span className="native-agent-disclosure-preview">
                {uiText(statusLabels[lastPrior.status])}
                {lastPriorMs !== undefined ? ' · ' + formatDuration(lastPriorMs) : ''}
              </span>
            )}
          </summary>
          <div className="native-agent-prior-list">
            {row.previous.map((turn) => (
              <PreviousRoundItem key={turn.round} turn={turn} renderMarkdown={renderMarkdown} />
            ))}
          </div>
        </details>
      )}

      {row.message ? (
        <div className="native-agent-pane-result">
          <div className="native-agent-pane-result-head">
            <span className="native-agent-section-label">{uiText('results')}</span>
            {copyPayload && <CopyAction text={copyPayload} />}
          </div>
          <div className="native-agent-result" data-status={row.status}>
            {renderMarkdown(row.message)}
          </div>
        </div>
      ) : row.liveNote ? (
        <div className="native-agent-live-block">{row.liveNote}</div>
      ) : null}
    </div>
  );
}

export function NativeAgentInspector({
  rows,
  order,
  agentId,
  working,
  onSelect,
  onClose,
  onLoadDetail,
  renderMarkdown,
}: {
  rows: NativeAgent[];
  order?: string[];
  agentId: string;
  working?: boolean;
  onSelect: (id: string) => void;
  onClose: () => void;
  onLoadDetail?: (eventIds: number[]) => void;
  renderMarkdown: (text: string) => React.ReactNode;
}) {
  const ordered = useMemo(() => {
    const detailed = rows.filter(hasAgentDetail);
    if (!order?.length) return detailed;
    const byId = new Map(detailed.map((r) => [r.id, r]));
    const list = order.map((id) => byId.get(id)).filter((r): r is NativeAgent => Boolean(r));
    return list.length ? list : detailed;
  }, [rows, order]);

  const index = ordered.findIndex((r) => r.id === agentId);
  const current = index >= 0 ? ordered[index] : rows.find((r) => r.id === agentId);
  const prevBtn = useRef<HTMLButtonElement>(null);
  const nextBtn = useRef<HTMLButtonElement>(null);
  const asideRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (current?.sourceEvents?.length) onLoadDetail?.(current.sourceEvents);
  }, [current?.id, current?.sourceEvents?.length, onLoadDetail]);

  if (!current) return null;
  const title = agentTitle(current, Math.max(0, rows.indexOf(current)));
  const canPrev = index > 0;
  const canNext = index >= 0 && index < ordered.length - 1;

  function step(delta: -1 | 1) {
    const nextIndex = index + delta;
    if (nextIndex < 0 || nextIndex >= ordered.length) return;
    onSelect(ordered[nextIndex].id);
    // Keep keyboard focus inside the inspector when the clicked boundary button becomes disabled.
    if (delta === -1 && nextIndex === 0) {
      requestAnimationFrame(() => (nextBtn.current ?? asideRef.current)?.focus({ preventScroll: true }));
    } else if (delta === 1 && nextIndex === ordered.length - 1) {
      requestAnimationFrame(() => (prevBtn.current ?? asideRef.current)?.focus({ preventScroll: true }));
    }
  }

  return (
    <aside
      ref={asideRef}
      tabIndex={-1}
      className="side-chat native-agent-inspector"
      aria-label={title}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !e.defaultPrevented) {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <header className="side-heading native-agent-inspector-head">
        <AgentStatusIcon status={current.status} working={working} size={16} />
        <strong title={title}>{title}</strong>
        {ordered.length > 1 && index >= 0 && (
          <div className="native-agent-nav">
            <span className="native-agent-nav-count">
              {index + 1}/{ordered.length}
            </span>
            <button
              ref={prevBtn}
              type="button"
              className="session-back"
              disabled={!canPrev}
              aria-label={uiText('subagentPrevious')}
              title={uiText('subagentPrevious')}
              onClick={() => step(-1)}
            >
              <ArrowUp size={15} />
            </button>
            <button
              ref={nextBtn}
              type="button"
              className="session-back"
              disabled={!canNext}
              aria-label={uiText('subagentNext')}
              title={uiText('subagentNext')}
              onClick={() => step(1)}
            >
              <ArrowDown size={15} />
            </button>
          </div>
        )}
        <button
          className="session-back"
          type="button"
          onClick={onClose}
          aria-label={uiText('closeDetail')}
          title={uiText('closeDetail')}
        >
          <X size={16} />
        </button>
      </header>
      <div className="native-agent-inspector-scroll">
        <NativeAgentDetailBody row={current} working={working} renderMarkdown={renderMarkdown} />
      </div>
    </aside>
  );
}

function NativeAgentSheet({
  rows,
  agentId,
  working,
  onSelect,
  onClose,
  onLoadDetail,
  renderMarkdown,
}: {
  rows: NativeAgent[];
  agentId: string | undefined;
  working?: boolean;
  onSelect: (id: string) => void;
  onClose: () => void;
  onLoadDetail?: (eventIds: number[]) => void;
  renderMarkdown: (text: string) => React.ReactNode;
}) {
  const detailed = useMemo(() => rows.filter(hasAgentDetail), [rows]);
  const index = agentId ? detailed.findIndex((r) => r.id === agentId) : -1;
  const current = index >= 0 ? detailed[index] : agentId ? rows.find((r) => r.id === agentId) : undefined;

  useEffect(() => {
    if (current?.sourceEvents?.length) onLoadDetail?.(current.sourceEvents);
  }, [current?.id, current?.sourceEvents?.length, onLoadDetail]);

  const title = current ? agentTitle(current, Math.max(0, rows.indexOf(current))) : uiText('subagent');
  const canPrev = index > 0;
  const canNext = index >= 0 && index < detailed.length - 1;
  const copyPayload = current?.message?.trim() || current?.prompt?.trim() || '';
  const container = typeof document === 'undefined' ? undefined : document.querySelector<HTMLElement>('.workspace-app') ?? undefined;

  return (
    <Drawer.Root
      open={Boolean(current)}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      swipeDirection="down"
    >
      <Drawer.Portal container={container}>
        <Drawer.Backdrop className="ios-bot-shade" />
        <Drawer.Viewport className="ios-bot-viewport usage-viewport">
          <Drawer.Popup className="usage-sheet native-agent-sheet" initialFocus={false}>
            <div className="usage-grabber" />
            {current && (
              <>
                <header className="native-agent-sheet-head">
                  <AgentStatusIcon status={current.status} working={working} size={18} />
                  <Drawer.Title className="native-agent-sheet-title">{title}</Drawer.Title>
                  <div className="native-agent-sheet-controls">
                    {detailed.length > 1 && index >= 0 && (
                      <>
                        <button
                          type="button"
                          disabled={!canPrev}
                          aria-label={uiText('subagentPrevious')}
                          onClick={() => canPrev && onSelect(detailed[index - 1].id)}
                        >
                          <ArrowUp size={17} />
                        </button>
                        <button
                          type="button"
                          disabled={!canNext}
                          aria-label={uiText('subagentNext')}
                          onClick={() => canNext && onSelect(detailed[index + 1].id)}
                        >
                          <ArrowDown size={17} />
                        </button>
                      </>
                    )}
                    <button type="button" aria-label={uiText('closeDetail')} onClick={onClose}>
                      <X size={17} />
                    </button>
                  </div>
                </header>
                <div className="native-agent-sheet-scroll">
                  <NativeAgentDetailBody row={current} working={working} renderMarkdown={renderMarkdown} />
                </div>
                {copyPayload && (
                  <footer className="native-agent-sheet-footer">
                    <CopyAction text={copyPayload} fullWidth />
                  </footer>
                )}
              </>
            )}
          </Drawer.Popup>
        </Drawer.Viewport>
      </Drawer.Portal>
    </Drawer.Root>
  );
}

export function NativeAgents({
  entryId,
  rows,
  settled = false,
  working = false,
  options,
  renderMarkdown,
}: {
  entryId: string;
  rows: NativeAgent[];
  settled?: boolean;
  working?: boolean;
  options?: SubagentViewOptions;
  renderMarkdown: (text: string) => React.ReactNode;
}) {
  const sheet = Boolean(options?.sheet);
  const sideBySide = Boolean(options?.sideBySide);
  const selectedAgentId = options?.selected?.entryId === entryId ? options.selected.agentId : undefined;
  const [manualOpen, setManualOpen] = useState<boolean>();
  const [expandedId, setExpandedId] = useState<string>();
  const [sheetAgentId, setSheetAgentId] = useState<string>();
  const [filter, setFilter] = useState<FilterKey>('all');
  const [query, setQuery] = useState('');
  const rowRefs = useRef<Map<string, HTMLElement>>(new Map());

  const counts = useMemo(() => {
    let running = 0;
    let completed = 0;
    let failed = 0;
    let interrupted = 0;
    for (const row of rows) {
      if (row.status === 'running') running++;
      else if (row.status === 'completed') completed++;
      else if (row.status === 'failed') failed++;
      else if (row.status === 'interrupted') interrupted++;
    }
    return { running, completed, failed, interrupted };
  }, [rows]);

  const anomalies = useMemo(() => rows.filter((r) => isAnomaly(r.status)), [rows]);
  const hasRunning = counts.running > 0;
  const defaultOpen = hasRunning || !settled;
  const open = manualOpen ?? defaultOpen;
  const large = rows.length >= LARGE_THRESHOLD;

  const filtered = useMemo(() => {
    if (!large) return rows;
    const q = query.trim().toLowerCase();
    return rows.filter((row, index) => {
      if (filter !== 'all' && row.status !== filter) return false;
      if (!q) return true;
      const hay = [agentTitle(row, index), row.role, row.model, row.prompt, row.liveNote, row.message]
        .filter(Boolean)
        .join(' ')
        .toLowerCase();
      return hay.includes(q);
    });
  }, [rows, large, filter, query]);

  // Reset an active status filter if that bucket empties out during live updates.
  useEffect(() => {
    if (filter === 'all') return;
    if (filter === 'running' && !counts.running) setFilter('all');
    if (filter === 'failed' && !counts.failed) setFilter('all');
    if (filter === 'interrupted' && !counts.interrupted) setFilter('all');
    if (filter === 'completed' && !counts.completed) setFilter('all');
  }, [filter, counts]);

  function openRow(row: NativeAgent, visibleList: NativeAgent[]) {
    if (!hasAgentDetail(row)) return;
    if (row.sourceEvents?.length) options?.onLoadDetail?.(row.sourceEvents);
    if (sheet) {
      setSheetAgentId(row.id);
      return;
    }
    if (large && sideBySide && options?.onInspect) {
      options.onInspect(
        entryId,
        row.id,
        visibleList.filter(hasAgentDetail).map((r) => r.id),
      );
      return;
    }
    setExpandedId((prev) => {
      const next = prev === row.id ? undefined : row.id;
      if (next && large) {
        requestAnimationFrame(() => {
          rowRefs.current.get(row.id)?.scrollIntoView({ block: 'nearest' });
        });
      }
      return next;
    });
  }

  function promoteToSide(row: NativeAgent, visibleList: NativeAgent[]) {
    if (!options?.onInspect) return;
    if (row.sourceEvents?.length) options.onLoadDetail?.(row.sourceEvents);
    setExpandedId(undefined);
    options.onInspect(
      entryId,
      row.id,
      visibleList.filter(hasAgentDetail).map((r) => r.id),
    );
  }

  if (!rows.length) return null;

  // Single subagent: compact 1-row card without a redundant group header.
  if (rows.length === 1) {
    const row = rows[0];
    const title = agentTitle(row, 0);
    const detail = hasAgentDetail(row);
    const isExpanded = !sheet && expandedId === row.id;
    const isSelected = selectedAgentId === row.id;
    const lineContent = (
      <>
        <AgentStatusIcon status={row.status} working={working} />
        <span className="native-agent-single-title" title={title}>
          <strong>{uiText('subagent')}</strong>
          <span className="native-agent-dot" aria-hidden="true">·</span>
          <span>{title}</span>
        </span>
        {row.continued && (
          <span className="native-agent-followup-tag">
            <RotateCw size={10} aria-hidden="true" />
            {uiText('subagentFollowup')}
          </span>
        )}
        {row.model && <span className="native-agent-model" title={row.model}>{row.model}</span>}
        <AgentDuration row={row} working={working} />
        {detail && (sheet ? <ChevronRight size={14} className="native-agent-chevron" aria-hidden="true" /> : <ChevronDown size={14} className="native-agent-chevron" aria-hidden="true" />)}
      </>
    );

    return (
      <div className="native-agents native-agents-single" data-status={row.status}>
        {detail ? (
          <button
            type="button"
            className="native-agent-row"
            aria-expanded={sheet ? undefined : isExpanded}
            aria-current={isSelected || undefined}
            onClick={() => openRow(row, rows)}
          >
            {lineContent}
          </button>
        ) : (
          <div className="native-agent-row native-agent-row-static">{lineContent}</div>
        )}
        {row.status === 'running' && row.liveNote && !isExpanded && (
          <div className="native-agent-live-note" title={row.liveNote}>{row.liveNote}</div>
        )}
        {detail && isExpanded && (
          <NativeAgentDetailBody
            row={row}
            working={working}
            inline
            onOpenSide={options?.onInspect ? () => promoteToSide(row, rows) : undefined}
            renderMarkdown={renderMarkdown}
          />
        )}
        {sheet && (
          <NativeAgentSheet
            rows={rows}
            agentId={sheetAgentId}
            working={working}
            onSelect={setSheetAgentId}
            onClose={() => setSheetAgentId(undefined)}
            onLoadDetail={options?.onLoadDetail}
            renderMarkdown={renderMarkdown}
          />
        )}
      </div>
    );
  }

  const allCompleted = counts.completed === rows.length;
  const pinnedAnomalies = !open ? anomalies.slice(0, PINNED_ANOMALY_LIMIT) : [];
  const hiddenAnomalyCount = !open ? Math.max(0, anomalies.length - pinnedAnomalies.length) : 0;

  const filterChips: { key: FilterKey; label: string; count: number; tone?: string }[] = [
    { key: 'all', label: uiText('all'), count: rows.length },
    ...(counts.running ? [{ key: 'running' as const, label: uiText('running'), count: counts.running, tone: 'running' }] : []),
    ...(counts.failed ? [{ key: 'failed' as const, label: uiText('taskFailed'), count: counts.failed, tone: 'failed' }] : []),
    ...(counts.interrupted ? [{ key: 'interrupted' as const, label: uiText('botInterrupted'), count: counts.interrupted, tone: 'interrupted' }] : []),
    ...(counts.completed ? [{ key: 'completed' as const, label: uiText('boardDone'), count: counts.completed, tone: 'completed' }] : []),
  ];

  function renderRow(row: NativeAgent, index: number, visibleList: NativeAgent[], pinned = false) {
    const title = agentTitle(row, index);
    const detail = hasAgentDetail(row);
    const isExpanded = !sheet && !(large && sideBySide) && expandedId === row.id;
    const isSelected = selectedAgentId === row.id;
    const preview = pinned ? plainPreview(row.message) : '';

    const inner = (
      <>
        <AgentStatusIcon status={row.status} working={working} />
        <div className="native-agent-main">
          <div className="native-agent-primary">
            <span className="native-agent-name" title={title}>{title}</span>
            {pinned && preview && (
              <>
                <span className="native-agent-dot" aria-hidden="true">·</span>
                <span className="native-agent-preview" title={preview}>{preview}</span>
              </>
            )}
            {row.continued && (
              <span className="native-agent-followup-tag">
                <RotateCw size={10} aria-hidden="true" />
                {uiText('subagentFollowup')}
              </span>
            )}
            {!pinned && row.model && (
              <span className="native-agent-model" title={row.model}>{row.model}</span>
            )}
          </div>
          {!pinned && row.status === 'running' && row.liveNote && !isExpanded && (
            <div className="native-agent-row-subline" title={row.liveNote}>{row.liveNote}</div>
          )}
        </div>
        <AgentDuration row={row} working={working} />
        {detail && (
          sheet ? (
            <ChevronRight size={14} className="native-agent-chevron" aria-hidden="true" />
          ) : !(large && sideBySide) ? (
            <ChevronDown size={14} className="native-agent-chevron" aria-hidden="true" />
          ) : null
        )}
      </>
    );

    return (
      <div
        key={row.id}
        className="native-agent-item"
        ref={(node) => {
          if (node) rowRefs.current.set(row.id, node);
          else rowRefs.current.delete(row.id);
        }}
      >
        {detail ? (
          <button
            type="button"
            className="native-agent-row"
            data-status={row.status}
            data-pinned={pinned || undefined}
            aria-expanded={sheet || (large && sideBySide) ? undefined : isExpanded}
            aria-current={isSelected || undefined}
            onClick={() => openRow(row, visibleList)}
          >
            {inner}
          </button>
        ) : (
          <div className="native-agent-row native-agent-row-static" data-status={row.status} data-pinned={pinned || undefined}>
            {inner}
          </div>
        )}
        {detail && isExpanded && (
          <NativeAgentDetailBody
            row={row}
            working={working}
            inline
            onOpenSide={options?.onInspect ? () => promoteToSide(row, visibleList) : undefined}
            renderMarkdown={renderMarkdown}
          />
        )}
      </div>
    );
  }

  return (
    <div className="native-agents" data-open={open || undefined} data-large={large || undefined}>
      <button
        type="button"
        className="native-agents-header"
        aria-expanded={open}
        onClick={() => setManualOpen(!open)}
      >
        <AgentIcon agent={rows[0].agent} size={15} />
        <strong>{uiText('subagent')}</strong>
        <span className="native-agents-summary">
          {counts.running > 0 ? (
            <>
              <span data-tone="running">{counts.running} {uiText('running')}</span>
              <span className="native-agent-dot" aria-hidden="true">·</span>
              <span>{counts.completed}/{rows.length}</span>
            </>
          ) : (
            <span data-tone={allCompleted ? 'completed' : undefined}>
              {counts.completed}/{rows.length} {uiText('boardDone')}
            </span>
          )}
          {counts.failed > 0 && (
            <>
              <span className="native-agent-dot" aria-hidden="true">·</span>
              <span data-tone="failed">{counts.failed} {uiText('taskFailed')}</span>
            </>
          )}
          {counts.interrupted > 0 && (
            <>
              <span className="native-agent-dot" aria-hidden="true">·</span>
              <span data-tone="interrupted">{counts.interrupted} {uiText('botInterrupted')}</span>
            </>
          )}
        </span>
        <ChevronDown size={15} className="native-agent-chevron" aria-hidden="true" />
      </button>

      {!open && pinnedAnomalies.length > 0 && (
        <div className="native-agents-pinned">
          {pinnedAnomalies.map((row) => renderRow(row, rows.indexOf(row), anomalies, true))}
          {hiddenAnomalyCount > 0 && (
            <button
              type="button"
              className="native-agents-more-anomalies"
              onClick={() => {
                setManualOpen(true);
                if (large && counts.failed > 0) setFilter('failed');
              }}
            >
              {uiText('subagentMoreAnomalies', { count: hiddenAnomalyCount })}
            </button>
          )}
        </div>
      )}

      {open && (
        <>
          {large && (
            <div className="native-agents-toolbar">
              <div className="native-agents-filters" role="group" aria-label={uiText('extensionFilter')}>
                {filterChips.map((chip) => (
                  <button
                    key={chip.key}
                    type="button"
                    data-tone={chip.tone}
                    aria-pressed={filter === chip.key}
                    onClick={() => setFilter((prev) => (prev === chip.key && chip.key !== 'all' ? 'all' : chip.key))}
                  >
                    <span>{chip.label}</span>
                    <small>{chip.count}</small>
                  </button>
                ))}
              </div>
              <label className="native-agents-search">
                <Search size={13} aria-hidden="true" />
                <input
                  type="search"
                  value={query}
                  placeholder={uiText('subagentFilterPlaceholder')}
                  aria-label={uiText('search')}
                  onChange={(e) => setQuery(e.target.value)}
                />
                {query && (
                  <button
                    type="button"
                    aria-label={uiText('clearSearch')}
                    onClick={() => setQuery('')}
                  >
                    <X size={12} />
                  </button>
                )}
              </label>
            </div>
          )}

          <div className="native-agents-list" data-large={large || undefined}>
            {filtered.length > 0 ? (
              filtered.map((row) => renderRow(row, rows.indexOf(row), filtered, false))
            ) : (
              <div className="native-agents-empty">
                <span>{uiText('noMatchingResults')}</span>
                <button
                  type="button"
                  onClick={() => {
                    setFilter('all');
                    setQuery('');
                  }}
                >
                  {uiText('extensionReset')}
                </button>
              </div>
            )}
          </div>
        </>
      )}

      {sheet && (
        <NativeAgentSheet
          rows={large ? filtered : rows}
          agentId={sheetAgentId}
          working={working}
          onSelect={setSheetAgentId}
          onClose={() => setSheetAgentId(undefined)}
          onLoadDetail={options?.onLoadDetail}
          renderMarkdown={renderMarkdown}
        />
      )}
    </div>
  );
}
