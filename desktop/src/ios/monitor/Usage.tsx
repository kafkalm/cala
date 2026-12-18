import { Drawer } from '@base-ui/react/drawer';
import { Popover } from '@base-ui/react/popover';
import { ChartNoAxesColumn, ChevronDown, ChevronRight, Monitor, RefreshCw, X } from 'lucide-react';
import { useState, type RefObject } from 'react';
import { meshDevices } from '../../api/mesh';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { currentLocale, uiText as t } from '../../i18n';
import type { StatisticsProps } from '../../shared/monitor/UsageReport';
import { useTokenBrief } from '../../shared/monitor/useTokenBrief';
import {
  PlanBadge,
  quotaAccounts,
  resetLabel,
  useProviderUsage,
  windowLabel,
} from '../../shared/settings/ProviderUsage';
import { AgentIcon } from '../../shared/topics/AgentPicker';

type Props = Pick<StatisticsProps, 'api' | 'space' | 'initialScope'> & { openStatistics: () => void };
type Account = ReturnType<typeof quotaAccounts>[number];

function QuotaRow({ account }: { account: Account }) {
  const { agent, name, q, periods } = account;
  return (
    <details className="usage-account">
      <summary>
        <AgentIcon agent={agent} size={22} />
        <strong>{name}</strong>
        <PlanBadge plan={q.plan} />
        <span className="usage-periods">
          {periods.map((w) => {
            const left = w.remaining_percent!;
            return (
              <span className="usage-period" key={w.id} data-low={left <= 20 || undefined}>
                <span>{w.window_minutes === 300 ? '5h' : w.window_minutes === 10080 ? '7d' : ''}</span>
                <span className="usage-track">
                  <i style={{ width: left + '%' }} />
                </span>
                <span>{left}%</span>
              </span>
            );
          })}
          {!periods.length && '—'}
        </span>
      </summary>
      <div className="usage-detail">
        {q.email && <span>{q.email}</span>}
        {q.windows.map((w) => (
          <div key={w.id}>
            <span>{windowLabel(w)}</span>
            <span>{w.remaining_percent == null ? '—' : t('quotaRemaining', { value: w.remaining_percent })}</span>
            {w.resets_at_ms != null && <time>{resetLabel(new Date(w.resets_at_ms))}</time>}
          </div>
        ))}
        {!q.windows.length && t(q.status === 'unavailable' ? 'couldNotLoadQuota' : 'quotaUnavailable')}
      </div>
    </details>
  );
}

function TokenSummary({ api, space, initialScope, openStatistics, revision }: Props & { revision: number }) {
  const { days, peak, today, total } = useTokenBrief(api, space, initialScope, revision);
  const number = new Intl.NumberFormat(currentLocale(), { notation: 'compact', maximumFractionDigits: 2 });
  const weekday = new Intl.DateTimeFormat(currentLocale(), { weekday: 'narrow' });
  return (
    <button type="button" className="usage-tokens" aria-label={t('tokenStatistics')} onClick={openStatistics}>
      <span className="usage-heading">
        {t('tokenStatistics')}
        <ChevronRight size={18} />
      </span>
      {!today ? (
        <span role="status">{t(days ? 'statisticsUnavailable' : 'loading')}</span>
      ) : (
        <>
          <span className="usage-totals">
            <span>
              {t('today')}
              <b>{today.total_tokens == null ? '—' : number.format(today.total_tokens)}</b>
            </span>
            <span>
              {t('lastSevenDays')}
              <b>{total == null ? '—' : number.format(total)}</b>
            </span>
          </span>
          {peak > 0 && (
            <span className="usage-week" aria-hidden>
              {days?.map((d) => (
                <span key={d.from_ms}>
                  {d.total_tokens == null ? (
                    '—'
                  ) : (
                    <i
                      data-empty={d.total_tokens === 0 || undefined}
                      style={{ height: (100 * d.total_tokens) / peak + '%' }}
                    />
                  )}
                  {weekday.format(d.from_ms)}
                </span>
              ))}
            </span>
          )}
          {days?.some((day) => !day.complete) && <small>{t('partialUsage')}</small>}
        </>
      )}
    </button>
  );
}

export function Usage({ container, popover, ...props }: Props & { container: RefObject<HTMLDivElement | null>; popover: boolean }) {
  const [open, setOpen] = useState(false);
  const devices = meshDevices();
  const [selected, select] = useState(workspaceRef(props.initialScope).hostId);
  const device = devices.find((d) => d.host_id === selected) ?? devices[0];
  const usage = useProviderUsage(props.api, device.host_id, '', device.available, true);
  const current = device.available && usage.hostId === device.host_id;
  const accounts = current ? quotaAccounts(usage.rows) : [];
  const low = accounts.some((a) => a.left != null && a.left <= 20);
  const [revision, refresh] = useState(0);
  const label = low ? t('usage') + ' · ' + t('lowQuota') : t('usage');
  const trigger = (
    <button
      type="button"
      aria-label={label}
      className="mobile-icon mobile-usage-trigger statistics-nav"
      data-low={low || undefined}
    >
      <ChartNoAxesColumn size={21} strokeWidth={2.6} />
    </button>
  );
  const content = (
    <>
      <div className="usage-toolbar">
        <Monitor size={18} />
        <label>
          <span>{device.name}</span>
          {devices.length > 1 && (
            <>
              <ChevronDown size={16} />
              <select aria-label={t('executionDevice')} value={device.host_id} onChange={(e) => select(e.target.value)}>
                {devices.map((d) => (
                  <option key={d.host_id} value={d.host_id}>
                    {d.name}
                  </option>
                ))}
              </select>
            </>
          )}
        </label>
        <button
          type="button"
          disabled={device.available && usage.loading}
          aria-label={t('refreshQuota')}
          onClick={() => {
            usage.reload();
            refresh((n) => n + 1);
          }}
        >
          <RefreshCw size={18} className={device.available && usage.loading ? 'spin' : undefined} />
        </button>
      </div>
      <div className="usage-scroll">
        <section className="usage-quotas">
          <h3 className="usage-heading">{t('remainingQuota')}</h3>
          {accounts.map((account) => (
            <QuotaRow key={account.id} account={account} />
          ))}
          {!accounts.length && (
            <p role="status">
              {t(
                !device.available
                  ? 'deviceOffline'
                  : !current || usage.loading
                    ? 'loadingQuota'
                    : usage.error
                      ? 'couldNotLoadQuota'
                      : 'noQuotaData',
              )}
            </p>
          )}
        </section>
        <TokenSummary {...props} revision={revision} />
      </div>
    </>
  );
  return popover ? (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger render={trigger} />
      <Popover.Portal container={container}>
        <Popover.Positioner
          className="base-positioner"
          side="bottom"
          align="end"
          sideOffset={10}
          collisionPadding={12}
          collisionAvoidance={{ side: 'none', fallbackAxisSide: 'none' }}
        >
          <Popover.Popup className="base-popup mobile-usage-panel usage-popover" initialFocus={false}>
            <Popover.Arrow className="usage-arrow" />
            <Popover.Title>{t('usage')}</Popover.Title>
            {content}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  ) : (
    <Drawer.Root open={open} onOpenChange={setOpen} swipeDirection="down">
      <Drawer.Trigger render={trigger} />
      <Drawer.Portal container={container}>
        <Drawer.Backdrop className="ios-bot-shade" />
          <Drawer.Viewport className="ios-bot-viewport usage-viewport">
          <Drawer.Popup className="mobile-usage-panel usage-sheet" initialFocus={false}>
            <div className="usage-grabber" />
            <Drawer.Title>{t('usage')}</Drawer.Title>
            <Drawer.Close aria-label={t('chatClose')}>
              <X size={18} />
            </Drawer.Close>
            {content}
          </Drawer.Popup>
        </Drawer.Viewport>
      </Drawer.Portal>
    </Drawer.Root>
  );
}
