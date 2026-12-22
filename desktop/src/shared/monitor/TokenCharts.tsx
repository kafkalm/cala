import { ToggleGroup } from '@base-ui/react/toggle-group';
import { Toggle } from '@base-ui/react/toggle';
import { useState } from 'react';
import { currentLocale, uiText as t } from '../../i18n';
import { agentNames } from '../topics/AgentPicker';
import { activityTrend, type ActivityDay, type GroupBy } from './tokenActivity';

export function Trend({
  days,
  loading,
  compact,
}: {
  days: ActivityDay[];
  loading: boolean;
  compact: Intl.NumberFormat;
}) {
  const bars = activityTrend(days);
  const peak = Math.max(...bars.map((b) => b.total ?? 0));
  const [active, setActive] = useState<number>();
  const hovered = bars.find((bar) => bar.from === active);
  const locale = currentLocale();
  const date = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' });
  const month = new Intl.DateTimeFormat(locale, { month: 'short' });
  const label = (bar: (typeof bars)[number]) =>
    date.formatRange(bar.from, bar.to) + ' · ' + (bar.total?.toLocaleString(locale) ?? '—');
  const step = Math.ceil(bars.length / 7);
  return (
    <section className="token-panel token-trend">
      <div className="token-section-heading">
        <h2>{t('tokenActivity')}</h2>
        <span>{hovered && label(hovered)}</span>
      </div>
      {loading ? (
        <div className="token-skeleton" />
      ) : peak === 0 ? (
        <p className="token-empty">{days.every((d) => d.total_tokens === 0) ? t('noActivity') : '—'}</p>
      ) : (
        <div className="trend-plot">
          <div className="trend-scale" aria-hidden>
            {[1, 0.5, 0].map((n) => (
              <span key={n}>{compact.format(Math.round(n * peak))}</span>
            ))}
          </div>
          <div className="trend-bars" onPointerLeave={() => setActive(undefined)}>
            {bars.map((bar, i) => (
              <button
                key={bar.from}
                type="button"
                data-active={bar === hovered}
                aria-label={label(bar)}
                onPointerEnter={() => setActive(bar.from)}
                onClick={() => setActive(bar.from)}
                onFocus={() => setActive(bar.from)}
                onBlur={() => setActive(undefined)}
              >
                <i style={{ height: bar.total ? Math.max(2, (bar.total / peak) * 100) + '%' : '0' }} />
                {(i === bars.length - 1 || (i % step === 0 && bars.length - i > step)) && (
                  <span>{days.length > 42 ? month.format(bar.from) : new Date(bar.from).getDate()}</span>
                )}
              </button>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}

type Group = { id: string; label: string | null; total: number | null };
const colors = ['var(--token-4)', '#29b5a4', '#76c9e2', '#f1ae61', '#c681c7', '#8b99b2'];
export function Distribution({
  groups,
  groupBy,
  onChange,
  total,
  loading,
  compact,
}: {
  groups?: Group[];
  groupBy: GroupBy;
  onChange: (group: GroupBy) => void;
  total: number | null;
  loading: boolean;
  compact: Intl.NumberFormat;
}) {
  const locale = currentLocale();
  const percent = new Intl.NumberFormat(locale, { style: 'percent', maximumFractionDigits: 1 });
  const color = (index: number) => colors[index] ?? `hsl(${index * 137.5} 54% 57%)`;
  let offset = 0;
  const slices = groups?.flatMap((group, i) => {
    if (!group.total || !total) return [];
    const start = offset;
    offset += (group.total / total) * 100;
    return [`${color(i)} ${start}% ${offset}%`];
  });
  return (
    <section className="token-panel token-distribution">
      <div className="token-section-heading">
        <h2>{t('tokenDistribution')}</h2>
        <ToggleGroup
          className="token-segment"
          aria-label={t('groupBy')}
          value={[groupBy]}
          onValueChange={(v) => {
            if (v.length) onChange(v[0] as GroupBy);
          }}
        >
          <Toggle value="agent">{t('agentLabel')}</Toggle>
          <Toggle value="model">{t('modelLabel')}</Toggle>
        </ToggleGroup>
      </div>
      {loading ? (
        <div className="token-skeleton" />
      ) : !groups?.length ? (
        <p className="token-empty">{total === 0 ? t('noActivity') : '—'}</p>
      ) : (
        <div className="distribution-body">
          <div className="token-ring" aria-hidden>
            <i style={{ background: slices?.length ? `conic-gradient(${slices.join(',')})` : undefined }} />
            <strong>{total == null ? '—' : compact.format(total)}</strong>
            <span>{t('tokenUnit')}</span>
          </div>
          <ul tabIndex={0} aria-label={t('tokenDistribution')}>
            {groups.map((g, i) => {
              const name = (groupBy === 'agent' && g.label && agentNames[g.label]) || g.label || t('unknown');
              return (
                <li key={g.id}>
                  <i style={{ background: color(i) }} />
                  <span title={name}>{name}</span>
                  <small title={g.total?.toLocaleString(locale)}>
                    {g.total == null ? '—' : compact.format(g.total)}
                  </small>
                  <b>{total && g.total != null ? percent.format(g.total / total) : '—'}</b>
                </li>
              );
            })}
          </ul>
        </div>
      )}
    </section>
  );
}
