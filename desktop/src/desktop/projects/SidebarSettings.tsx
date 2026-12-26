import {Popover} from '@base-ui/react/popover';
import {Tooltip} from '@base-ui/react/tooltip';
import {ChartNoAxesColumn, ChevronRight, RefreshCw, Settings} from 'lucide-react';
import {workspaceApi} from '../../api/workspace';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {currentLocale, uiText} from '../../i18n';
import {useTokenBrief} from '../../shared/monitor/useTokenBrief';
import {AccountQuota, PlanBadge, quotaAccounts, useProviderUsage, windowLabel} from '../../shared/settings/ProviderUsage';
import {AgentIcon} from '../../shared/topics/AgentPicker';
import {TooltipButton} from '../../ui/TooltipButton';

function Quotas({hostId,manage}:{hostId:string;manage:()=>void}){
  const {rows,loading,error,reload}=useProviderUsage(workspaceApi,hostId,'',true,true);
  const accounts=quotaAccounts(rows);
  const visible=accounts.slice(0,3);
  const showPeriods=visible.some(item=>item.periods.length>1);
  const failed=!!error||rows.some(row=>row.quota?.status==='unavailable');
  if(!accounts.length&&!failed&&!loading)return null;
  return <Popover.Root>
    <Popover.Trigger className="quota-summary" aria-label={uiText('accountQuota')}>
      <span>{uiText('remainingQuota')}
        {accounts.length>3?<span>+{accounts.length-3}</span>:<ChevronRight size={13}/>}
      </span>
      {visible.map(({id,agent,name,q,periods})=>
        <span key={id} className="quota-meter" title={[[name,q.plan,q.email].filter(Boolean).join(' · '),
          ...periods.map(w=>windowLabel(w)+' · '+w.remaining_percent+'%')].join('\n')}>
          <AgentIcon agent={agent} size={15}/>
          <span className="quota-identity"><span>{name}</span><PlanBadge plan={q.plan}/></span>
          {!periods.length&&<span className="quota-period"><span>—</span></span>}
          {periods.map(w=>{
            const left=w.remaining_percent!;
            return <span key={w.id} className="quota-period">
              {showPeriods&&<small>{w.window_minutes===300?'5h':w.window_minutes===10080?'7d':''}</small>}
              <i data-level={left===0?'empty':left<=20?'low':undefined}><b style={{width:left+'%'}}/></i>
              <span>{left}%</span>
            </span>;
          })}
        </span>)}
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector<HTMLElement>('.workspace-app')}>
      <Popover.Positioner className="base-positioner" side="top" align="start" sideOffset={8} collisionPadding={12}>
        <Popover.Popup className="base-popup sidebar-usage sidebar-quota" aria-label={uiText('accountQuota')}>
          <header>
            <strong>{uiText('accountQuota')}</strong>
            <button type="button" aria-label={uiText('refreshQuota')} disabled={loading} onClick={reload}>
              <RefreshCw size={15} className={loading?'spin':undefined}/>
            </button>
          </header>
          <div className="sidebar-accounts" aria-busy={loading}>
            {accounts.map(({id,agent,name,q})=>
              <section key={id}>
                <strong><AgentIcon agent={agent} size={16}/>{name}<PlanBadge plan={q.plan}/></strong>
                {q.email&&<small>{q.email}</small>}
                <AccountQuota quota={q} loading={loading} failed={q.status==='unavailable'}/>
              </section>)}
            {!accounts.length&&<p role="status">{uiText(loading?'loadingQuota':failed?'couldNotLoadQuota':'noQuotaData')}</p>}
          </div>
          <Popover.Close className="quota-manage" onClick={manage}>
            {uiText('manageSubscriptions')}<ChevronRight size={15}/>
          </Popover.Close>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

function TokenBrief({space,scope,name}:{space:string;scope:string;name:string}){
  const {days,peak,total,today}=useTokenBrief(workspaceApi,space,scope);
  const weekday=new Intl.DateTimeFormat(currentLocale(),{weekday:'narrow'});
  return <>
    <header><strong>{name}</strong><span>{uiText('tokenUnit')}</span></header>
    {!today?<p role="status">{uiText(days?'statisticsUnavailable':'loading')}</p>:<>
      <div className="sidebar-totals">
        <span>{uiText('today')}<b>{today.total_tokens?.toLocaleString(currentLocale())??'—'}</b></span>
        <span>{uiText('lastSevenDays')}<b>{total?.toLocaleString(currentLocale())??'—'}</b></span>
      </div>
      <div className="sidebar-week" hidden={!peak}>{days?.map(day=><div key={day.from_ms}>
        {day.total_tokens===null?'—':<i style={{height:day.total_tokens?Math.max(2,day.total_tokens/peak*46):0}}/>}
        <span>{weekday.format(day.from_ms)}</span>
      </div>)}</div>
    </>}
  </>;
}

type Props={resources?:React.ReactNode;manage:()=>void;space:string;scope:string;name:string;openStatistics:()=>void;openSettings?:()=>void;closePage:()=>void;view:string;settingsSelected:boolean};
export function SidebarSettings({resources,manage,space,scope,name,openStatistics,openSettings,closePage,view,settingsSelected}:Props){
  const hostId=scope==='ALL'?'':workspaceRef(scope).hostId;
  const container=document.querySelector<HTMLElement>('.workspace-app');
  return <div className="sidebar-controls">
    <Quotas key={hostId} hostId={hostId} manage={manage}/>
    <Tooltip.Root>
      <Tooltip.Trigger type="button" className="project-row statistics-nav" aria-current={view==='TOKEN_STATISTICS'?'page':undefined}
        aria-label={uiText('tokenStatistics')} onClick={view==='TOKEN_STATISTICS'?closePage:openStatistics} delay={220}><ChartNoAxesColumn size={18}/></Tooltip.Trigger>
      <Tooltip.Portal container={container}>
        <Tooltip.Positioner className="base-positioner" side="top" sideOffset={8} collisionPadding={12}>
          <Tooltip.Popup className="base-popup sidebar-usage" role="tooltip">
            <TokenBrief key={JSON.stringify([space,scope])} {...{space,scope,name}}/>
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
    {resources}
    {openSettings&&<TooltipButton className="sidebar-user-settings project-row" label={uiText('userSettings')}
      aria-current={settingsSelected?'page':undefined} onClick={settingsSelected?closePage:openSettings} side="top"><Settings size={17}/></TooltipButton>}
  </div>;
}
