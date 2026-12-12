import {Popover} from '@base-ui/react/popover';
import React, {useEffect, useRef, useState} from 'react';
import type {Appearance} from '../../useAppearance';
import {
  AlertTriangle,
  ArrowUpRight,
  CheckCircle2,
  ChevronDown,
  MessageSquare,
  ShieldAlert,
  SlidersHorizontal,
  X
} from 'lucide-react';
import type {Topic} from '../topics/topic';
import {useWorkspaceTelemetry} from './useWorkspaceTelemetry';

const metrics = ['monitorUsage', 'monitorRate', 'monitorAttention', 'monitorRunning', 'monitorDelivered'] as const;
type Metric = typeof metrics[number];
const storageKey = 'cala.workspace.monitor.metrics';

function initialMetrics(): Metric[] {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? 'null');
    if (Array.isArray(saved)) return metrics.filter(key => saved.includes(key));
  } catch { /* Storage may be unavailable. */ }
  return metrics.slice(0, 3);
}

function useMonitorPreferences() {
  const [visible, setVisible] = useState(initialMetrics);
  function toggle(metric: Metric) {
    const next = visible.includes(metric)
      ? visible.filter(key => key !== metric)
      : metrics.filter(key => key === metric || visible.includes(key));
    setVisible(next);
    try { localStorage.setItem(storageKey, JSON.stringify(next)); } catch { /* Keep the in-memory choice. */ }
  }
  return {visible, toggle};
}

const compactLabel = {
  monitorUsage: 'metricTokens',
  monitorRate: 'metricRate',
  monitorAttention: 'monitorAttention',
  monitorRunning: 'metricRunning',
  monitorDelivered: 'metricDone'
} as const;

const compactNumber = new Intl.NumberFormat('en', {notation: 'compact', maximumFractionDigits: 1});
const rateNumber = new Intl.NumberFormat('en', {maximumFractionDigits: 1});

function formatMetric(kind: Metric, value: number | null): string {
  if (value === null) return '—';
  if (kind === 'monitorRate' && value < 1000) return rateNumber.format(value);
  return compactNumber.format(value);
}

function TokenStackGlyph() {
  return (
    <svg className="wm-token-svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.25" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">
      <path d="M2 5 8 2l6 3-6 3Z" fill="currentColor" fillOpacity=".08" />
      <path d="m2 8 6 3 6-3M2 11l6 3 6-3" />
    </svg>
  );
}

function RateDialGlyph({value}: {value: number | null}) {
  const active = value !== null && value > 0;
  const clampedRatio = active ? Math.max(0.08, Math.min(1, Math.sqrt(value / 120))) : 0;
  const dashOffset = 100 - Math.round(clampedRatio * 100);
  const angle = Math.PI * (1 - (active ? clampedRatio : 0.08));
  const hx = 9 + 4.8 * Math.cos(angle);
  const hy = 11 - 4.8 * Math.sin(angle);
  return (
    <svg className="wm-dial-svg" viewBox="0 0 18 13" aria-hidden="true">
      <path className="wm-dial-track" d="M 2.2 11 A 6.8 6.8 0 0 1 15.8 11" pathLength={100} />
      <path
        className="wm-dial-arc"
        d="M 2.2 11 A 6.8 6.8 0 0 1 15.8 11"
        pathLength={100}
        strokeDasharray="100"
        strokeDashoffset={dashOffset}
        opacity={active ? 1 : 0}
      />
      <line
        className="wm-dial-hand"
        data-active={active}
        x1="9"
        y1="11"
        x2={hx.toFixed(2)}
        y2={hy.toFixed(2)}
      />
      <circle className="wm-dial-pivot" data-active={active} cx="9" cy="11" r="1.35" />
    </svg>
  );
}

function RunningWaveGlyph({active}: {active: boolean}) {
  return (
    <span className="wm-eq" data-active={active} aria-hidden="true">
      <i /><i /><i />
    </span>
  );
}

function DeliveredSealGlyph({active}: {active: boolean}) {
  return (
    <svg className="wm-seal-svg" viewBox="0 0 14 14" fill="none" aria-hidden="true">
      <circle
        cx="7"
        cy="7"
        r="5.25"
        stroke="currentColor"
        strokeWidth="1.4"
        opacity={active ? 0.95 : 0.45}
      />
      <path
        d="M4.6 7.15L6.25 8.8L9.5 5.45"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity={active ? 1 : 0.55}
      />
    </svg>
  );
}

function MetricGlyph({kind, value}: {kind: Metric; value: number | null}) {
  if (kind === 'monitorUsage') return <TokenStackGlyph />;
  if (kind === 'monitorRate') return <RateDialGlyph value={value} />;
  if (kind === 'monitorRunning') return <RunningWaveGlyph active={Boolean(value)} />;
  if (kind === 'monitorDelivered') return <DeliveredSealGlyph active={Boolean(value)} />;
  return (
    <span className="wm-beacon" data-active={Boolean(value)} aria-hidden="true">
      <span className="wm-beacon-core" />
    </span>
  );
}

function useRiseTick(value: number | null) {
  const ref = useRef<HTMLElement>(null);
  const previous = useRef(value);
  useEffect(() => {
    const prev = previous.current;
    const changed = value !== null && prev !== null && value !== prev;
    const rose = changed && value > prev;
    previous.current = value;
    if (!changed || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const animation = ref.current?.animate(
      [
        {transform: rose ? 'translateY(3px)' : 'translateY(-2px)', opacity: 0.45},
        {transform: 'translateY(0)', opacity: 1}
      ],
      {duration: 240, easing: 'cubic-bezier(0.22, 1, 0.36, 1)'}
    );
    return () => animation?.cancel();
  }, [value]);
  return ref;
}

function TelemetryCell({
  kind,
  value,
  t,
  suffix,
  onClick
}: {
  kind: Exclude<Metric, 'monitorAttention'>;
  value: number | null;
  t: Appearance['t'];
  suffix?: React.ReactNode;
  onClick?:()=>void;
}) {
  const Tag=onClick?'button':'div';
  const reading = useRiseTick(value);
  const title = t(kind) + ' · ' + t(value === null ? 'monitorNoTelemetry' : 'monitorScope');
  return (
    <Tag
      onClick={onClick}
      className="wm-cell"
      data-kind={kind}
      data-active={Boolean(value)}
      data-empty={value === null}
      title={title}
    >
      <span className="wm-glyph">
        <MetricGlyph kind={kind} value={value} />
      </span>
      <span className="wm-cell-body">
        <strong className="wm-val" ref={reading}>
          {formatMetric(kind, value)}
          {suffix}
        </strong>
        {value === null && <span className="sr-only">{t('monitorNoTelemetry')}</span>}
      </span>
      <span className="wm-label">
        <span className="sr-only">{t(kind)}</span>
        <span aria-hidden="true">{t(compactLabel[kind])}</span>
      </span>
    </Tag>
  );
}

function PendingKindIcon({kind}: {kind: PendingTask['kind']}) {
  if (kind === 'pendingApproval') return <ShieldAlert size={15} strokeWidth={1.7} aria-hidden="true" />;
  if (kind === 'pendingInput') return <MessageSquare size={15} strokeWidth={1.7} aria-hidden="true" />;
  return <AlertTriangle size={15} strokeWidth={1.7} aria-hidden="true" />;
}

export type PendingTask = {
  id: string;
  topicId: string;
  title: string;
  topicTitle: string;
  kind: 'pendingApproval' | 'pendingInput' | 'pendingIssue';
};

export function WorkspaceMonitor({
  cards,
  appearance,
  pending = [],
  openPending,
  openStatistics,
  space,projectId
}: {
  cards: Topic[];
  appearance: Appearance;
  pending?: PendingTask[];
  openPending?: (item: PendingTask) => void;
  openStatistics?:()=>void;
  space:string;projectId:string;
}) {
  const {t} = appearance;
  const [pendingOpen, setPendingOpen] = useState(false);
  const pendingNavigation = useRef(false);
  const {visible, toggle} = useMonitorPreferences();
  const telemetry=useWorkspaceTelemetry(space,projectId,(visible.includes('monitorUsage')||visible.includes('monitorRate')));

  const values: Record<Metric, number | null> = {
    monitorUsage: telemetry?.total_tokens ?? null,
    monitorRate: telemetry?.output_tokens_per_second ?? null,
    monitorAttention: pending.length,
    monitorRunning: cards.filter(c => c.column === 'EXECUTING').length,
    monitorDelivered: cards.filter(c => c.column === 'SHIPPED').length
  };

  const activeMetrics = metrics.filter(key => visible.includes(key));
  const pendingReading = useRiseTick(pending.length);
  const portalContainer = typeof document !== 'undefined' ? document.querySelector<HTMLElement>('.workspace-app') : null;

  return (
    <div className="wm-monitor" role="group" aria-label={t('monitor')}>
      <div className="wm-rail">
        {activeMetrics.length > 0 && (
          <div className="wm-metrics">
            {activeMetrics.map((key, index) => {
              const prev = index > 0 ? activeMetrics[index - 1] : null;
              const adjacentToActivePending =
                pending.length > 0 && (key === 'monitorAttention' || prev === 'monitorAttention');
              const showDivider = index > 0 && !adjacentToActivePending;

              if (key === 'monitorAttention') {
                return (
                  <React.Fragment key={key}>
                    {showDivider && <span className="wm-divider" aria-hidden="true" />}
                    <Popover.Root
                      open={pendingOpen}
                      onOpenChange={open => {
                        if (open) pendingNavigation.current = false;
                        setPendingOpen(open);
                      }}
                    >
                      <Popover.Trigger
                        className="wm-pending-btn"
                        data-active={pending.length > 0}
                        title={t(key) + ' · ' + t('monitorScope')}
                        aria-label={t('monitorAttention') + ' ' + pending.length}
                      >
                        <span className="wm-beacon" data-active={pending.length > 0} aria-hidden="true">
                          <span className="wm-beacon-ring" />
                          <span className="wm-beacon-core" />
                        </span>
                        <strong className="wm-val" ref={pendingReading}>
                          {formatMetric('monitorAttention', pending.length)}
                        </strong>
                        <span className="wm-label">{t(compactLabel[key])}</span>
                        <ChevronDown size={12} strokeWidth={2} className="wm-chevron" aria-hidden="true" />
                      </Popover.Trigger>
                      <Popover.Portal container={portalContainer}>
                        <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
                          <Popover.Popup
                            className="wm-popover wm-pending-pop base-popup"
                            aria-label={t('monitorAttention')}
                            finalFocus={() => !pendingNavigation.current}
                          >
                            <div className="wm-pop-head">
                              <h2>{t('monitorAttention')}</h2>
                              <span className="wm-pop-count" data-active={pending.length > 0}>
                                {pending.length}
                              </span>
                            </div>
                            {pending.length > 0 ? (
                              <div className="wm-pending-items">
                                {pending.map(item => (
                                  <button
                                    key={item.id}
                                    type="button"
                                    className="wm-pending-item"
                                    onClick={() => {
                                      pendingNavigation.current = true;
                                      setPendingOpen(false);
                                      openPending?.(item);
                                    }}
                                  >
                                    <span className="wm-pending-icon">
                                      <PendingKindIcon kind={item.kind} />
                                    </span>
                                    <span className="wm-pending-copy">
                                      <b>{item.title}</b>
                                      <small>{item.topicTitle}</small>
                                    </span>
                                    <em className="wm-pending-tag">{t(item.kind)}</em>
                                    <ArrowUpRight size={13} strokeWidth={1.8} className="wm-pending-go" aria-hidden="true" />
                                  </button>
                                ))}
                              </div>
                            ) : (
                              <div className="wm-pending-empty">
                                <CheckCircle2 size={20} strokeWidth={1.6} aria-hidden="true" />
                                <span>{t('pendingEmpty')}</span>
                              </div>
                            )}
                          </Popover.Popup>
                        </Popover.Positioner>
                      </Popover.Portal>
                    </Popover.Root>
                  </React.Fragment>
                );
              }

              return (
                <React.Fragment key={key}>
                  {showDivider && <span className="wm-divider" aria-hidden="true" />}
                  <TelemetryCell
                    onClick={key==='monitorUsage'?openStatistics:undefined}
                    kind={key}
                    value={values[key]}
                    t={t}
                    suffix={
                      key === 'monitorUsage' && values[key] !== null && !telemetry?.complete ? (
                        <span
                          className="wm-partial"
                          title={appearance.locale === 'zh-CN' ? '部分统计' : 'Partial usage'}
                        >
                          *
                        </span>
                      ) : undefined
                    }
                  />
                </React.Fragment>
              );
            })}
          </div>
        )}

        {activeMetrics.length > 0 && <span className="wm-divider" aria-hidden="true" />}

        <Popover.Root>
          <Popover.Trigger
            className="wm-config-btn"
            title={t('monitorConfigure')}
            aria-label={t('monitorConfigure')}
          >
            <SlidersHorizontal size={14} strokeWidth={1.75} aria-hidden="true" />
          </Popover.Trigger>
          <Popover.Portal container={portalContainer}>
            <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
              <Popover.Popup className="wm-popover wm-config-pop base-popup" aria-label={t('monitorConfigure')}>
                <div className="wm-pop-head">
                  <h2>{t('toolbarMetrics')}</h2>
                  <Popover.Close className="wm-pop-close" aria-label={t('closeMetrics')}>
                    <X size={14} strokeWidth={1.8} aria-hidden="true" />
                  </Popover.Close>
                </div>
                {([
                  {label: 'tokenMetrics', keys: metrics.slice(0, 2)},
                  {label: 'workMetrics', keys: metrics.slice(2)}
                ] as const).map(section => (
                  <fieldset className="wm-config-group" key={section.label}>
                    <legend>{t(section.label)}</legend>
                    {section.keys.map(key => (
                      <label className="wm-option" key={key}>
                        <span className="wm-option-glyph" data-kind={key} data-active={Boolean(values[key])}>
                          <MetricGlyph kind={key} value={values[key]} />
                        </span>
                        <span className="wm-option-name">{t(key)}</span>
                        <span className="wm-option-reading" aria-hidden="true">
                          {formatMetric(key, values[key])}
                        </span>
                        <input
                          type="checkbox"
                          role="switch"
                          className="wm-switch"
                          aria-label={t(key)}
                          checked={visible.includes(key)}
                          onChange={() => toggle(key)}
                        />
                      </label>
                    ))}
                  </fieldset>
                ))}
              </Popover.Popup>
            </Popover.Positioner>
          </Popover.Portal>
        </Popover.Root>
      </div>
    </div>
  );
}
