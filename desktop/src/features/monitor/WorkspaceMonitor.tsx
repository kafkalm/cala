import React, {useEffect, useId, useRef, useState} from 'react';
import type {Appearance} from '../../useAppearance';
import {Layers, Gauge, Inbox, Check, Activity, X, SlidersHorizontal} from 'lucide-react';
import type {Topic} from '../topics/topic';

const metrics = ['monitorUsage','monitorRate','monitorAttention','monitorRunning','monitorDelivered'] as const;
type Metric = typeof metrics[number];
const storageKey = 'cala.workspace.monitor.metrics';
function initialMetrics(): Metric[] {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? 'null');
    if (Array.isArray(saved)) return metrics.filter(key => saved.includes(key));
  } catch { /* File previews may restrict storage. */ }
  return metrics.slice(0,3);
}

function useMonitorPreferences() {
  const [visible, setVisible] = useState(initialMetrics);
  function toggle(metric: Metric) {
    const next = visible.includes(metric) ? visible.filter(key => key !== metric) : [...visible, metric];
    setVisible(next);
    try {localStorage.setItem(storageKey, JSON.stringify(next));} catch { /* Keep the in-memory choice. */ }
  }
  return {visible, toggle};
}

const compactLabel = {
  monitorUsage:'metricTokens', monitorRate:'metricRate', monitorAttention:'monitorAttention',
  monitorRunning:'metricRunning', monitorDelivered:'metricDone'
} as const;

const symbols = {monitorUsage:Layers, monitorRate:Gauge, monitorAttention:Inbox, monitorRunning:Activity, monitorDelivered:Check};
const descriptions = {
  monitorUsage:'usageHint', monitorRate:'rateHint', monitorAttention:'attentionHint',
  monitorRunning:'runningHint', monitorDelivered:'deliveredHint'
} as const;

function MetricReading({kind, value, t}: {kind:Metric; value:number | null; t:Appearance['t']}) {
  const reading = useRef<HTMLElement>(null);
  const previous = useRef(value);
  useEffect(() => {
    const rose = value !== null && previous.current !== null && value > previous.current;
    previous.current = value;
    if (!rose || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    if (kind === 'monitorAttention' || kind === 'monitorDelivered') {
      const animation = reading.current?.animate(
        [{transform:'translateY(2px)',opacity:.5}, {transform:'translateY(-1px)'}, {transform:'translateY(0)',opacity:1}],
        {duration:320,easing:'ease-out'}
      );
      return () => animation?.cancel();
    }
  }, [kind, value]);
  const title = t(kind) + ' · ' + t(value === null ? 'monitorNoTelemetry' : 'monitorScope');
  const Icon = kind === 'monitorRunning' ? null : symbols[kind];
  return <div className="metric-reading" data-kind={kind} data-active={Boolean(value)} title={title}>
    <dt><span className="sr-only">{t(kind)}</span><span aria-hidden="true">{t(compactLabel[kind])}</span></dt>
    <dd>
      {Icon ? <Icon size={14} strokeWidth={1.7} aria-hidden="true"/> :
        <span className="execution-bars" aria-hidden="true"><i/><i/><i/></span>}
      <strong ref={reading}>{value ?? '—'}</strong>
      {value === null && <span className="sr-only">{t('monitorNoTelemetry')}</span>}
    </dd>
  </div>;
}

export function WorkspaceMonitor({cards, appearance}: {cards:Topic[]; appearance:Appearance}) {
  const {t} = appearance;
  const {visible, toggle} = useMonitorPreferences();
  const id = useId();
  const values: Record<Metric,number | null> = {
    monitorUsage:null, monitorRate:null, monitorAttention:cards.filter(c => c.column === 'HITL').length,
    monitorRunning:cards.filter(c => c.column === 'EXECUTING').length,
    monitorDelivered:cards.filter(c => c.column === 'SHIPPED').length
  };
  return <div className="monitor-strip" role="group" aria-label={t('monitor')}>
    <dl className="monitor-metrics">
      {metrics.filter(key => visible.includes(key)).map(key =>
        <MetricReading key={key} kind={key} value={values[key]} t={t} />)}
    </dl>
    <button type="button" className="monitor-config" popoverTarget={id} title={t('monitorConfigure')} aria-label={t('monitorConfigure')}>
      <SlidersHorizontal size={16}/>
    </button>
    <div id={id} popover="auto" className="monitor-settings" role="group" aria-label={t('monitorConfigure')}
      onKeyDown={e => e.stopPropagation()}>
      <div className="metric-form-heading">
        <h2>{t('toolbarMetrics')}</h2>
        <button type="button" popoverTarget={id} popoverTargetAction="hide" aria-label={t('closeMetrics')}><X size={15}/></button>
      </div>
      {([{label:'tokenMetrics', keys:metrics.slice(0,2)}, {label:'workMetrics', keys:metrics.slice(2)}] as const).map(section =>
        <fieldset key={section.label}>
          <legend>{t(section.label)}</legend>
          {section.keys.map(key => {
            const Icon = symbols[key];
            const hintId = id + '-' + key;
            return <label className="metric-option" key={key}>
              <Icon size={17} strokeWidth={1.6} aria-hidden="true"/>
              <span><b>{t(key)}</b><small id={hintId}>{t(descriptions[key])}</small></span>
              <input type="checkbox" role="switch" aria-label={t(key)} aria-describedby={hintId}
                checked={visible.includes(key)} onChange={() => toggle(key)}/>
            </label>;
          })}
        </fieldset>)}
    </div>
  </div>;
}
