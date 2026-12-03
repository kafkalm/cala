import {Popover} from '@base-ui/react/popover';
import React, {useEffect, useRef, useState} from 'react';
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
function MetricReading({kind, value, t, children}: {kind:Metric; value:number | null; t:Appearance['t']; children?:React.ReactNode}) {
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
      <strong ref={reading}>{value==null?'—':new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:1}).format(value)}</strong>
      {value === null && <span className="sr-only">{t('monitorNoTelemetry')}</span>}{children}
    </dd>
  </div>;
}

export type PendingTask = {id:string;topicId:string;title:string;topicTitle:string;kind:'pendingApproval'|'pendingInput'|'pendingIssue'};

export function WorkspaceMonitor({cards, appearance, pending=[], openPending,telemetry}: {cards:Topic[]; appearance:Appearance; pending?:PendingTask[]; openPending?:(item:PendingTask)=>void;telemetry?:{total_tokens:number|null;complete:boolean;output_tokens_per_second:number|null}}) {
  const {t} = appearance;
  const [pendingOpen,setPendingOpen]=useState(false);
  const pendingNavigation=useRef(false);
  const {visible, toggle} = useMonitorPreferences();
  const values: Record<Metric,number | null> = {
    monitorUsage:telemetry?.total_tokens??null, monitorRate:telemetry?.output_tokens_per_second??null, monitorAttention:pending.length,
    monitorRunning:cards.filter(c => c.column === 'EXECUTING').length,
    monitorDelivered:cards.filter(c => c.column === 'SHIPPED').length
  };
  return <div className="monitor-strip" role="group" aria-label={t('monitor')}>
    <dl className="monitor-metrics">
      {metrics.filter(key => visible.includes(key)).map(key =>
        key==='monitorAttention'?<Popover.Root key={key} open={pendingOpen} onOpenChange={open=>{if(open)pendingNavigation.current=false;setPendingOpen(open)}}>
          <MetricReading kind={key} value={values[key]} t={t}><Popover.Trigger className="pending-trigger" aria-label={t('monitorAttention')+' '+pending.length}/></MetricReading>
          <Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={8}>
            <Popover.Popup className="monitor-settings pending-list base-popup" aria-label={t('monitorAttention')} finalFocus={()=>!pendingNavigation.current}>
              <div className="metric-form-heading"><h2>{t('monitorAttention')}</h2><span>{pending.length}</span></div>
              {pending.length?pending.map(item=><button key={item.id} className="pending-row" onClick={()=>{pendingNavigation.current=true;setPendingOpen(false);openPending?.(item)}}>
                <Inbox size={16}/><span><b>{item.title}</b><small>{item.topicTitle}</small></span><em>{t(item.kind)}</em>
              </button>):<div className="pending-empty">{t('pendingEmpty')}</div>}
            </Popover.Popup>
          </Popover.Positioner></Popover.Portal>
        </Popover.Root>:<MetricReading key={key} kind={key} value={values[key]} t={t}>{key==='monitorUsage'&&values[key]!=null&&!telemetry?.complete&&<span title={appearance.locale==='zh-CN'?'部分统计':'Partial usage'}>*</span>}</MetricReading>)}
    </dl>
    <Popover.Root><Popover.Trigger className="monitor-config" title={t('monitorConfigure')} aria-label={t('monitorConfigure')}>
      <SlidersHorizontal size={16}/>
    </Popover.Trigger><Popover.Portal container={document.querySelector('.workspace-app')}><Popover.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={8}>
    <Popover.Popup className="monitor-settings base-popup" aria-label={t('monitorConfigure')}>
      <div className="metric-form-heading">
        <h2>{t('toolbarMetrics')}</h2>
        <Popover.Close aria-label={t('closeMetrics')}><X size={15}/></Popover.Close>
      </div>
      {([{label:'tokenMetrics', keys:metrics.slice(0,2)}, {label:'workMetrics', keys:metrics.slice(2)}] as const).map(section =>
        <fieldset key={section.label}>
          <legend>{t(section.label)}</legend>
          {section.keys.map(key => {
            const Icon = symbols[key];
            return <label className="metric-option" key={key}>
              <Icon size={17} strokeWidth={1.6} aria-hidden="true"/>
              <span><b>{t(key)}</b></span>
              <input type="checkbox" role="switch" aria-label={t(key)}
                checked={visible.includes(key)} onChange={() => toggle(key)}/>
            </label>;
          })}
        </fieldset>)}
    </Popover.Popup></Popover.Positioner></Popover.Portal></Popover.Root>
  </div>;
}
