import type { WorkspaceApi } from '../../api/workspace';
import { currentLocale, uiText } from '../../i18n';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Tooltip } from '@base-ui/react/tooltip';
import { ArrowLeft, CalendarDays, Check, Grid3X3, List, MessageSquare, Monitor, RefreshCw } from 'lucide-react';
import { ToggleGroup } from '@base-ui/react/toggle-group';
import { Toggle } from '@base-ui/react/toggle';
import { AgentIcon, agentNames } from '../topics/AgentPicker';
import {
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
  projects: StatisticsProject[];
  back: () => void;
};
type ReportProps = StatisticsProps & {
  breakdown?: React.ComponentType<React.PropsWithChildren>;
  filters: React.ComponentType<FilterProps>;
  monthLabel: (date: Date, locale: string) => string;
  tableDate: Intl.DateTimeFormatOptions;
  weekday: 'short' | 'narrow';
};
export function UsageReport({
  api,
  space,
  initialScope,
  projects,
  back,
  breakdown: Breakdown = React.Fragment,
  filters: Filters,
  monthLabel,
  weekday,
  tableDate,
}: ReportProps) {
  const today = shiftDay(Date.now(), 0);
  const [chosen, setScope] = useState(initialScope);
  const scope = projects.some((project) => project.id === chosen) ? chosen : 'ALL';
  const [range, setPeriod] = useState(() => presetPeriod('thisYear', today)),
    [revision, setRevision] = useState(0);
  const period = range.preset === 'customRange' ? range : presetPeriod(range.preset, today);
  const [result, setResult] = useState<{ key: string; groupBy: GroupBy; report: ActivityReport }>();
  const [groupBy, setGroupBy] = useState<GroupBy>('none');
  const [error, setError] = useState(''),
    [refreshing, setLoading] = useState(true),
    [table, setTable] = useState(false);
  const boundaries = useMemo(() => dayBoundaries(period.from, period.to), [period.from, period.to]);
  const [picked, setSelected] = useState(today),
    [focused, setFocused] = useState(today);
  const selected = picked < period.from || picked > period.to ? period.to : picked;
  const heading = useRef<HTMLHeadingElement>(null);
  const key = JSON.stringify([space, scope, period.from, period.to]);
  const report = result?.key === key ? result.report : undefined;
  const loading = refreshing && !report;
  const devices = report?.devices;
  const days =
    report?.days ||
    boundaries
      .slice(0, -1)
      .map((from_ms, i) => ({ from_ms, to_ms: boundaries[i + 1], total_tokens: null, complete: false, turns: 0 }));

  const locale = currentLocale(),
    unit = uiText('tokenUnit');

  const compact = new Intl.NumberFormat(locale, { notation: 'compact', maximumFractionDigits: 2 });
  const formatNumber = new Intl.NumberFormat(locale).format;
  const number = (n: number | null) => (n == null ? '—' : formatNumber(n));
  const tableLabel = new Intl.DateTimeFormat(locale, tableDate).format;
  const dateLabel = new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long', day: 'numeric' }).format;
  const shortDate = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).format;
  const status = (complete: boolean) => (complete ? uiText('complete') : uiText('partial'));
  useEffect(() => {
    heading.current?.focus();
  }, []);
  useEffect(() => {
    let active = true;
    setLoading(true);
    setError('');
    void readTokenActivity(api, space, scope, boundaries, groupBy)
      .then((report) => {
        if (active) setResult({ key, report, groupBy });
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
  }, [api, space, scope, boundaries, revision, groupBy]);
  const day = days.find((day) => day.from_ms === selected);
  const known = days.filter((day) => day.total_tokens != null);
  const complete = Boolean(devices?.length) && days.every((day) => day.complete);
  const total = known.length ? known.reduce((n, day) => n + day.total_tokens!, 0) : null;
  const peak = known.length ? Math.max(...known.map((day) => day.total_tokens!)) : null;
  const activeDays = known.length ? known.filter((day) => day.total_tokens! > 0).length : null;
  const unavailable = devices?.filter((device) => !device.report).length || 0;
  const firstWeekday = (new Date(period.from).getDay() + 6) % 7;
  const weeks = Math.ceil((days.length + firstWeekday) / 7);
  const short = days.length <= 42;
  const months = short
    ? []
    : days.flatMap(({ from_ms }, index) => {
        const date = new Date(from_ms);
        if (index !== 0 && date.getDate() !== 1) return [];
        if (index === 0 && date.getDate() > 14) return [];
        const column = Math.floor((index + firstWeekday) / 7) + 1;
        if (column > weeks - 1) return [];
        const label = monthLabel(date, locale);
        return [{ label, column }];
      });
  const weekdays = Array.from({ length: 7 }, (_, day) =>
    new Date(2024, 0, 1 + day).toLocaleDateString(locale, { weekday }),
  );
  const groups =
    result?.groupBy === groupBy
      ? report?.groups
          .map((group) => {
            const known = group.days.filter((d) => d.total_tokens !== null);
            return { ...group, total: known.length ? known.reduce((n, d) => n + d.total_tokens!, 0) : null };
          })
          .sort((a, b) => (b.total ?? -1) - (a.total ?? -1))
      : undefined;
  function level(tokens: number | null) {
    return tokens == null ? -1 : tokens === 0 ? 0 : Math.max(1, Math.ceil((tokens / (peak || 1)) * 4));
  }
  function navigate(event: React.KeyboardEvent<HTMLDivElement>) {
    if (
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      !['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)
    )
      return;
    const origin = event.target as HTMLElement;
    if (!origin.matches('button[data-day]')) return;
    const horizontal = event.key === 'ArrowLeft' || event.key === 'ArrowRight';
    const offset = horizontal === short ? 1 : 7;
    const delta = event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -offset : offset;
    const at = shiftDay(Number(origin.dataset.day), delta);
    const next = event.currentTarget.querySelector<HTMLButtonElement>('button[data-day="' + at + '"]:enabled');
    if (!next) return;
    event.preventDefault();
    setFocused(Number(next.dataset.day));
    next.focus();
    next.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  const noActivity = !loading && complete && total === 0;
  return (
    <main className="token-page">
      <header className="token-heading">
        <button className="settings-button token-back" onClick={back} aria-label={uiText('backToBoard')}>
          <ArrowLeft size={18} />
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
        {...{ projects, scope, today, period }}
        onScope={setScope}
        onPeriod={(value) => {
          setPeriod(value);
          setFocused(value.to);
          setSelected(value.to);
        }}
      />
      <div className="token-content" aria-busy={refreshing}>
        <dl className="token-summary">
          {[
            [uiText('totalTokens'), total],
            [uiText('activeDays'), activeDays],
            [uiText('peakDay'), peak],
          ].map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd title={number(value as number | null)}>
                {loading ? (
                  <span className="token-skeleton" />
                ) : value == null ? (
                  '—'
                ) : (
                  compact.format(value as number)
                )}
                {!loading && !complete && value != null && (
                  <span className="token-partial" title={uiText('partialStatistics')}>
                    *
                  </span>
                )}
              </dd>
            </div>
          ))}
        </dl>
        <section className="token-panel" aria-labelledby="token-activity-title">
          <div className="token-section-heading">
            <h2 id="token-activity-title">{uiText('tokenActivity')}</h2>
            <div className="token-panel-actions">
              {!loading && !complete && devices && <span className="token-badge">{uiText('partial')}</span>}
              <ToggleGroup
                className="token-segment"
                value={[table ? 'table' : 'grid']}
                onValueChange={(v) => {
                  if (v.length) setTable(v[0] === 'table');
                }}
                aria-label={uiText('tokenActivity')}
              >
                <Toggle value="grid">
                  <Grid3X3 size={15} />
                  {uiText('calendar')}
                </Toggle>
                <Toggle value="table">
                  <List size={15} />
                  {uiText('dailyData')}
                </Toggle>
              </ToggleGroup>
            </div>
          </div>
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
          {!table ? (
            <div className="token-calendar-scroll">
              <div
                className="token-calendar"
                data-short={short}
                style={{ '--weeks': weeks } as React.CSSProperties}
              >
                {short ? (
                  <>
                    <div className="token-period-title">
                      {new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).formatRange(
                        period.from,
                        period.to,
                      )}
                    </div>
                    <div className="token-week-head" aria-hidden="true">
                      {weekdays.map((name, i) => (
                        <span key={i}>{name}</span>
                      ))}
                    </div>
                  </>
                ) : (
                  <>
                    <div className="token-months">
                      {months.map((month) => (
                        <span key={month.column} style={{ gridColumnStart: month.column }}>
                          {month.label}
                        </span>
                      ))}
                    </div>
                    <div className="token-weekdays" aria-hidden="true">
                      {weekdays.map((name, i) => (
                        <span key={i}>{name}</span>
                      ))}
                    </div>
                  </>
                )}
                <Tooltip.Provider delay={180}>
                  <div
                    className="token-grid"
                    role="grid"
                    aria-label={uiText('dailyTokenActivity')}
                    onKeyDown={navigate}
                  >
                    {Array.from({ length: short ? weeks : 7 }, (_, row) => (
                      <div role="row" key={row} className="token-grid-row">
                        {Array.from({ length: short ? 7 : weeks }, (_, col) => {
                          const item = days[(short ? row * 7 + col : col * 7 + row) - firstWeekday];
                          if (!item) return <span role="gridcell" key={col} />;
                          const selected = item.from_ms === day?.from_ms;
                          const label =
                            dateLabel(item.from_ms) +
                            ' · ' +
                            number(item.total_tokens) +
                            ' ' +
                            unit +
                            ' · ' +
                            status(item.complete);
                          return (
                            <div role="gridcell" aria-selected={selected} key={col}>
                              <Tooltip.Root>
                                <Tooltip.Trigger
                                  render={<button type="button" />}
                                  className="token-day"
                                  data-day={item.from_ms}
                                  data-level={loading ? 'loading' : level(item.total_tokens)}
                                  data-partial={!loading && !item.complete}
                                  data-selected={selected}
                                  disabled={loading || (!report && !!error)}
                                  tabIndex={item.from_ms === focused ? 0 : -1}
                                  aria-label={label}
                                  onFocus={() => setFocused(item.from_ms)}
                                  onClick={() => setSelected(item.from_ms)}
                                >
                                  {short && new Date(item.from_ms).getDate()}
                                </Tooltip.Trigger>
                                <Tooltip.Portal container={document.querySelector('.workspace-app')}>
                                  <Tooltip.Positioner sideOffset={8} data-slot="token-tooltip-positioner">
                                    <Tooltip.Popup className="token-tooltip">
                                      {dateLabel(item.from_ms)}
                                      <strong>
                                        {number(item.total_tokens)} {unit}
                                      </strong>
                                      {!item.complete && <span>{uiText('partial')}</span>}
                                    </Tooltip.Popup>
                                  </Tooltip.Positioner>
                                </Tooltip.Portal>
                              </Tooltip.Root>
                            </div>
                          );
                        })}
                      </div>
                    ))}
                  </div>
                </Tooltip.Provider>
              </div>
            </div>
          ) : (
            <div className="token-table-scroll">
              <table className="token-table">
                <thead>
                  <tr>
                    <th>{uiText('date')}</th>
                    <th>{unit}</th>
                    <th>{uiText('turns')}</th>
                    <th>{uiText('coverage')}</th>
                  </tr>
                </thead>
                <tbody>
                  {[...days].reverse().map((item) => (
                    <tr key={item.from_ms}>
                      <th scope="row">
                        <button
                          aria-label={dateLabel(item.from_ms)}
                          onClick={() => {
                            setSelected(item.from_ms);
                            setFocused(item.from_ms);
                            setTable(false);
                          }}
                        >
                          {tableLabel(item.from_ms)}
                        </button>
                      </th>
                      <td>{loading ? '—' : number(item.total_tokens)}</td>
                      <td>{loading || !devices?.some((d) => d.report) ? '—' : item.turns}</td>
                      <td>{loading ? '—' : status(item.complete)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {!table && (
            <div className="token-legend">
              <span>{uiText('less')}</span>
              {[0, 1, 2, 3, 4].map((level) => (
                <i data-level={level} key={level} />
              ))}
              <span>{uiText('more')}</span>
              <i className="token-unknown" />
              <span>{uiText('partialLabel')}</span>
            </div>
          )}
          <section className="token-day-detail" aria-label={uiText('selectedDay')}>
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
                {devices?.some((d) => d.report) ? day?.turns : '—'} {uiText('turnsUnit')}
              </span>
              <span className={day?.complete ? 'token-complete' : 'token-incomplete'}>
                {day?.complete && <Check size={14} />} {loading ? '—' : status(Boolean(day?.complete))}
              </span>
            </div>
            <Breakdown>
              <ToggleGroup
                className="token-segment token-grouping"
                value={[groupBy]}
                aria-label={uiText('groupBy')}
                onValueChange={(v) => {
                  if (v.length) setGroupBy(v[0] as GroupBy);
                }}
              >
                <Toggle value="none">{uiText('overview')}</Toggle>
                <Toggle value="agent">{uiText('agentLabel')}</Toggle>
                <Toggle value="model">{uiText('modelLabel')}</Toggle>
              </ToggleGroup>
              {groupBy !== 'none' ? (
                <div
                  className="token-group-table token-table-scroll"
                  tabIndex={0}
                  role="region"
                  aria-label={uiText('tokenBreakdown')}
                >
                  <table className="token-table">
                    <thead>
                      <tr>
                        <th scope="col">{groupBy === 'agent' ? uiText('agentLabel') : uiText('modelLabel')}</th>
                        <th scope="col">{uiText('totalTokens')}</th>
                        <th scope="col">{shortDate(selected)}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {groups?.map((group) => {
                        const day = group.days.find((d) => d.from_ms === selected);
                        const agent = groupBy === 'agent' && group.label;
                        return (
                          <tr key={group.id}>
                            <th scope="row">
                              <div className="token-attribution">
                                {agent && <AgentIcon agent={agent} size={16} />}
                                <span>{(agent && agentNames[agent]) || group.label || uiText('unknown')}</span>
                                <i>
                                  <span
                                    style={{ width: ((group.total || 0) / (groups[0]?.total || 1)) * 100 + '%' }}
                                  />
                                </i>
                              </div>
                            </th>
                            <td>
                              {number(group.total)}
                              {!group.days.every((d) => d.complete) && ' *'}
                            </td>
                            <td>
                              {number(day?.total_tokens ?? null)}
                              {day && !day.complete && ' *'}
                            </td>
                          </tr>
                        );
                      })}
                      {!groups?.length && (
                        <tr>
                          <td colSpan={3}>{refreshing ? uiText('loading') : error ? '—' : uiText('noActivity')}</td>
                        </tr>
                      )}
                    </tbody>
                  </table>
                </div>
              ) : (
                <>
                  {noActivity && <p className="token-empty">{uiText('noActivity')}</p>}
                  {devices && (
                    <div className="token-devices">
                      {devices.map((device) => {
                        const reading = device.report?.days.find((d) => d.from_ms === selected);
                        return (
                          <div className="token-device" key={device.id}>
                            <Monitor size={14} />
                            <span>{device.name || uiText('thisDevice')}</span>
                            <strong>{number(reading?.total_tokens ?? null)}</strong>
                            <small>
                              {device.error ? uiText('unavailable') : status(Boolean(reading?.complete))}
                            </small>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </Breakdown>
          </section>
        </section>
        {unavailable > 0 && (
          <div className="token-unavailable" role="status">
            <span>
              {unavailable} {uiText('unavailableDevices')}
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
