import { readStatus } from '../../api/readStatus';
import { useEffect, useState } from 'react';
import { RefreshCw } from 'lucide-react';
import { uiText } from '../../i18n';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { AccountLabel } from './ConnectionIcon';
import { ConnectorInstall, type Service, useConnectorInstallations } from './ConnectorInstall';
import { FeishuConnections, type FeishuConnection } from './FeishuConnections';

type Connection=FeishuConnection & {status?:{running?:boolean;ready?:boolean;enabled?:boolean}};
type Catalog=Record<Service,Connection[]>;

function SlackAccount({row}: {row: Connection}) {
  const connected = row.status?.running && row.status.ready !== false;
  const status = connected ? 'connected' : row.status?.running ? 'connectingLabel'
    : row.status?.running === undefined ? 'unknown' : row.status.enabled ? 'connectionFailed' : 'notConnectedLabel';
  return <div className="settings-row">
    <div className="settings-identity">
      <strong>
        {row.avatar_url && <img className="connector-avatar" alt="" src={row.avatar_url} loading="lazy"
          referrerPolicy="no-referrer" onError={e => { e.currentTarget.hidden = true; }} />}
        <AccountLabel account={{name:row.name}} />
      </strong>
      <span className="settings-status" data-state={connected ? 'connected' : 'idle'}>{uiText(status)}</span>
    </div>
  </div>;
}

export function ConnectionsPage({api}: {api: WorkspaceApi}) {
  const [catalog,setCatalog]=useState<Catalog>();
  const [loading,setLoading]=useState(true),[error,setError]=useState('');
  const [revision,setRevision]=useState(0);
  const connectors=useConnectorInstallations(api);
  const {extensions,recheck}=connectors;
  useEffect(()=>{
    window.addEventListener('cala-connectors-changed',recheck);
    return ()=>window.removeEventListener('cala-connectors-changed',recheck);
  },[recheck]);
  const refresh=()=>setRevision(v=>v+1);
  useEffect(()=>{
    if(!extensions&&!connectors.failed)return;
    let active=true,timer:ReturnType<typeof setTimeout>;
    setLoading(true);setError('');
    async function read(attempt=0){
      try{
        const result=await readStatus(()=>api<Catalog>('connectionCatalog',{profiles:true}),()=>active);
        if(!active)return;
        setCatalog(result);
        if(attempt<5&&result.feishu.some(row=>row.profile_pending))
          timer=setTimeout(()=>void read(attempt+1),Math.min(1000*2**attempt,6000));
      }catch(e){if(active&&!attempt)setError(workspaceError(e))}
      finally{if(active&&!attempt)setLoading(false)}
    }
    void read();
    return ()=>{active=false;clearTimeout(timer)};
  },[api,revision,extensions,connectors.failed]);
  useEffect(()=>{
    if(!catalog||loading||error)return;
    const waiting=(extensions?.slack.ready&&catalog.slack.some(row=>row.status?.enabled&&!row.status.ready))||
      (extensions?.feishu.ready&&catalog.feishu.some(row=>row.enabled&&!['connected','external'].includes(row.phase||'')));
    if(!waiting)return;
    const timer=setTimeout(refresh,2000);
    return ()=>clearTimeout(timer);
  },[catalog,extensions,loading,error]);
  return <div className="settings-page-content connections-page agent-models-page">
    <header className="settings-page-heading"><h1>{uiText('connections')}</h1>
      <div className="settings-row-actions">
        <button type="button" className="settings-button settings-refresh" aria-label={uiText('refreshConnections')}
          disabled={loading} onClick={recheck}><RefreshCw size={16} className={loading?'status-spin':''}/></button>
      </div>
    </header>
    {(['feishu','slack'] as const).map(service => {
      const rows = catalog?.[service] ?? [];
      return <section className="settings-section settings-list connector-card" key={service}>
        <ConnectorInstall service={service} state={connectors} />
        {catalog && !rows.length && extensions?.[service].ready &&
          <div className="settings-row"><span className="settings-status">{uiText('notConnectedLabel')}</span></div>}
        {rows.length > 0 && <div className="connector-accounts">
          {service === 'feishu' ? <FeishuConnections api={api} rows={rows} />
            : rows.map(row => <SlackAccount key={row.id} row={row} />)}
        </div>}
      </section>;
    })}
    {error && <p className="settings-error" role="alert">{error}</p>}
  </div>;
}
