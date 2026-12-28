import type { WorkspaceApi } from '../../api/workspace';
import { currentLocale, uiText } from '../../i18n';
import { formatCostEstimate } from '../../i18n/format';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ActivityCalendar } from './ActivityCalendar';
import { workspaceRef } from '../../api/workspaceSnapshot';
import {
  X,
  Layers,
  Repeat2,
  Database,
  CircleDollarSign,
  CalendarDays,
  MessageSquare,
  Monitor,
  RefreshCw,
} from 'lucide-react';
import { Trend, Distribution } from './TokenCharts';
import {
  activityMetrics,
  activityDistributions,
  tokenTotal,
  readTokenActivity,
  dayBoundaries,
  presetPeriod,
  shiftDay,
  type ActivityReport,
  type GroupBy,
} from './tokenActivity';
import { type FilterProps, type StatisticsProject } from './TokenFilters';

export type StatisticsProps = {
  api: WorkspaceApi;
  space: string;
  initialScope: string;
  usageRevision?: number;
  projects: StatisticsProject[];
  back: () => void;
};
type ReportProps = StatisticsProps & {
  filters: React.ComponentType<FilterProps>;
  monthLabel: (date: Date, locale: string) => string;
  weekday: 'short' | 'narrow';
};
export function UsageReport({
  api,
  space,
  initialScope,
  usageRevision,
  projects,
  back,
  filters: Filters,
  monthLabel,
  weekday,
}: ReportProps) {
  const today = shiftDay(Date.now(), 0);
  // Retain the chosen project while its host is unreachable. Never replace
  // a project report with totals for the entire workspace.
  const projectFor = (id: string) =>
    id === 'ALL'
      ? undefined
      : (projects.find((project) => project.id === id) ?? { id, name: workspaceRef(id).id });
  const [chosen, setChosen] = useState(() => projectFor(initialScope));
  const scope = chosen?.id ?? 'ALL';
  const missing = !!chosen && !projects.some((project) => project.id === scope);
  const choices = missing ? [...projects, chosen] : projects;
  const [range, setPeriod] = useState(() => presetPeriod('thisYear', today)),
    [revision, setRevision] = useState(0);
  const period = range.preset === 'customRange' ? range : presetPeriod(range.preset, today);
  const [result, setResult] = useState<{ key: string; report: ActivityReport; usageRevision?: number }>();
  const [groupBy, setGroupBy] = useState<GroupBy>('agent');
  const [error, setError] = useState(''),
    [refreshing, setLoading] = useState(true);
  const boundaries = useMemo(() => dayBoundaries(period.from, period.to), [period.from, period.to]);
  const [picked, setSelected] = useState(today);
  const selected = picked < period.from || picked > period.to ? period.to : picked;
  const heading = useRef<HTMLHeadingElement>(null);
  const key = JSON.stringify([space, scope, period.from, period.to, missing]);
  const report = result?.key === key ? result.report : undefined;
  const loading = refreshing && !report;
  const devices = report?.devices;
  const days = useMemo(
    () =>
      report?.days ||
      boundaries.slice(0, -1).map((from_ms, i) => ({
        from_ms,
        to_ms: boundaries[i + 1],
        total_tokens: null,
        turns: 0,
      })),
    [report, boundaries],
  );

  const locale = currentLocale(),
    unit = uiText('tokenUnit');

  const compact = new Intl.NumberFormat(locale, { notation: 'compact', maximumFractionDigits: 2 });
  const formatNumber = new Intl.NumberFormat(locale).format;
  const number = (n: number | null) => (n == null ? '—' : formatNumber(n));
  const shortDate = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).format;
  useEffect(() => {
    heading.current?.focus();
  }, []);
  useEffect(() => {
    let active = true;
    setLoading(true);
    setError('');
    void readTokenActivity(api, space, scope, boundaries)
      .then((report) => {
        if (active) setResult({ key, report, usageRevision });
      })
      .catch((error) => {
        if (active) setError(String(error));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [api, space, scope, boundaries, revision, key]);
  // Coalesce board updates while a report is open. A busy stream must not
  // continually cancel a slower report or reset the refresh timer.
  const stale = report && result?.usageRevision !== usageRevision && period.to === today;
  useEffect(() => {
    if (!stale || refreshing || error) return;
    const timer = setTimeout(() => setRevision((value) => value + 1), 4000);
    return () => clearTimeout(timer);
  }, [stale, refreshing, error]);
  const day = days.find((day) => day.from_ms === selected);
  const total = tokenTotal(days);
  const peak = total == null ? null : Math.max(...days.map((d) => d.total_tokens ?? 0));
  const activeDays = total == null ? null : days.filter((d) => (d.total_tokens ?? 0) > 0).length;
  const unavailable = devices?.filter((device) => !device.report).length || 0;
  const distributions = useMemo(() => devices && activityDistributions(devices), [devices]);
  const groups = distributions?.[groupBy];
  const metrics = useMemo(() => activityMetrics(days), [days]);
  const daily = activityMetrics(day ? [day] : []);
  const percent = new Intl.NumberFormat(locale, { style: 'percent', maximumFractionDigits: 1 });
  const hasReading = devices?.some((d) => d.report);
  const summary = [
    {
      Icon: Layers,
      label: uiText('totalTokens'),
      display: total == null ? null : compact.format(total),
      title: number(total),
    },
    {
      Icon: Repeat2,
      label: uiText('turns'),
      display: hasReading ? compact.format(metrics.turns) : null,
      title: number(metrics.turns),
    },
    {
      Icon: Database,
      label: uiText('cacheHit'),
      display: metrics.cache == null ? null : percent.format(metrics.cache),
    },
    {
      Icon: CircleDollarSign,
      label: uiText('costEstimate'),
      display: formatCostEstimate(metrics.cost, true),
      title: formatCostEstimate(metrics.cost),
    },
  ];
  return (
    <main className="token-page">
      <header className="token-heading">
        <button className="settings-button token-back" onClick={back} aria-label={uiText('dismissProject')}>
          <X size={18} />
        </button>
        <h1 ref={heading} tabIndex={-1}>
          {uiText('tokenStatistics')}
        </h1>
        <button
          className="settings-button token-refresh"
          disabled={refreshing}
          onClick={() => setRevision((value) => value + 1)}
          aria-label={uiText('refreshStatistics')}
        >
          <RefreshCw className={refreshing ? 'spin' : ''} size={16} />
        </button>
      </header>
      <Filters
        projects={choices}
        {...{ scope, today, period }}
        onScope={(id) => setChosen(projectFor(id))}
        onPeriod={(value) => {
          setPeriod(value);
          setSelected(value.to);
        }}
      />
      <div className="token-content" aria-busy={refreshing}>
        {error && (
          <div className="token-error" role="alert">
            <span>{uiText('statisticsUnavailable')}</span>
            <button className="settings-button" onClick={() => setRevision((value) => value + 1)}>
              {uiText('retry')}
            </button>
            <details>
              <summary>{uiText('details')}</summary>
              {error}
            </details>
          </div>
        )}

        <dl className="token-summary">
          {summary.map(({ Icon, label, display, title }) => (
            <div key={label}>
              <dt>
                <Icon aria-hidden size={18} />
                {label}
              </dt>
              <dd title={display ? title : undefined}>
                {loading ? <span className="token-skeleton" /> : (display ?? '—')}
              </dd>
            </div>
          ))}
        </dl>
        <div className="token-charts">
          <Trend days={days} loading={loading} compact={compact} />
          <Distribution
            groups={groups}
            groupBy={groupBy}
            onChange={setGroupBy}
            total={total}
            loading={refreshing && !groups}
            compact={compact}
          />
        </div>
        <section className="token-panel" aria-labelledby="token-activity-title">
          <div className="token-section-heading">
            <h2 id="token-activity-title">{uiText('activityCalendar')}</h2>
            <div className="token-panel-actions">
              <span>
                {uiText('activeDays')} <b>{number(activeDays)}</b>
              </span>
              <span>
                {uiText('peakDay')} <b title={number(peak)}>{peak == null ? '—' : compact.format(peak)}</b>
              </span>
            </div>
          </div>
          <ActivityCalendar
            key={period.from + '/' + period.to}
            {...{ locale, monthLabel, weekday, days, selected, peak, loading }}
            disabled={loading || (!report && !!error)}
            onSelect={setSelected}
          />
          <div className="token-legend">
            <span>{uiText('less')}</span>
            {[0, 1, 2, 3, 4].map((level) => (
              <i data-level={level} key={level} />
            ))}
            <span>{uiText('more')}</span>
          </div>
        </section>
        <section className="token-panel token-day-detail" aria-label={uiText('selectedDay')}>
          <div className="token-day-line">
            <span>
              <CalendarDays size={15} />
              {shortDate(selected)}
            </span>
            <strong>
              {loading ? '—' : number(day?.total_tokens ?? null)} <small>{unit}</small>
            </strong>
            <span>
              <MessageSquare size={15} />
              {hasReading ? day?.turns : '—'} {uiText(hasReading && day?.turns === 1 ? 'turnUnit' : 'turnsUnit')}
            </span>
            {daily.cache != null && (
              <span>
                {uiText('cacheHit')} <b>{percent.format(daily.cache)}</b>
              </span>
            )}
            {daily.cost != null && (
              <span>
                {uiText('costEstimate')} <b>{formatCostEstimate(daily.cost, true)}</b>
              </span>
            )}
          </div>
          {devices && (
            <div className="token-devices">
              {devices.map((device) => {
                const reading = device.report?.days.find((d) => d.from_ms === selected);
                return (
                  <div className="token-device" key={device.id}>
                    <Monitor size={14} />
                    <span>{device.name || uiText('thisDevice')}</span>
                    <strong>
                      {device.error ? uiText('unavailable') : number(reading?.total_tokens ?? null)}
                    </strong>
                  </div>
                );
              })}
            </div>
          )}
        </section>
        {unavailable > 0 && (
          <div className="token-unavailable" role="status">
            <span>
              {unavailable} {uiText(unavailable === 1 ? 'unavailableDevice' : 'unavailableDevices')}
            </span>
            <button
              className="settings-button"
              disabled={refreshing}
              onClick={() => setRevision((value) => value + 1)}
            >
              {uiText('retry')}
            </button>
          </div>
        )}
      </div>
    </main>
  );
}
