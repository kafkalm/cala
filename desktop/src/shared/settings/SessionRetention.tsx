import {useEffect, useState} from 'react';
import {ChevronRight, LoaderCircle, Search, Trash2} from 'lucide-react';
import {workspaceError} from '../../api/workspace';
import {currentLocale, uiText} from '../../i18n';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {ConfirmAction} from '../../ui/ConfirmAction';
import type {DeviceToolsProps} from './DeviceGit';

type Session = {id: string; title: string; topic: string; deleted_at: number};
type Policy = {trash_days: number; trashed: number; sessions: Session[]};

export function SessionRetention({api, hostId}: DeviceToolsProps) {
  const [policy, setPolicy] = useState<Policy>();
  const [expanded, expand] = useState(false);
  const [query, search] = useState('');
  const [revision, reload] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [pending, setPending] = useState<number>();
  useEffect(() => {
    let active = true;
    setError('');
    api<Policy>('sessionRetention', {hostId}).then(value => {
      if (active) setPolicy(value);
    }).catch(e => { if (active) setError(workspaceError(e)) });
    return () => { active = false };
  }, [api, hostId, revision]);

  async function save(days: number) {
    setBusy(true);
    setError('');
    setPending(days);
    try {
      setPolicy(await api<Policy>('saveSessionRetention', {hostId, trash_days: days}));
      setPending(undefined);
    } catch (e) { setError(workspaceError(e)) }
    finally { setBusy(false) }
  }

  async function remove(action: 'restoreDeletedSession' | 'purgeDeletedSession' | 'emptySessionTrash', id?: string) {
    setBusy(true);
    try {
      setError('');
      await api(action, {hostId, id});
      reload(n => n + 1);
    } finally { setBusy(false) }
  }

  const format = new Intl.NumberFormat(currentLocale(), {style:'unit', unit:'day', unitDisplay:'long'});
  const options = [1,7,14,30,60,90];
  if (policy && !options.includes(policy.trash_days)) options.push(policy.trash_days);
  const label = uiText('sessionRetention');
  const matches = expanded && policy ? policy.sessions.filter(s => (s.title+' '+s.topic).toLowerCase().includes(query.trim().toLowerCase())) : [];
  const affected = policy && pending ? policy.sessions.filter(s => s.deleted_at + pending*86400 <= Date.now()/1000).length : 0;
  return <section className="settings-section">
    <h2>{uiText('sessionTrash')}</h2>
    {policy ? <div className="settings-list">
      <div className="settings-row">
        <span className="settings-identity">{label}</span>
        {busy && <LoaderCircle className="status-spin" size={15} aria-label={uiText('loading')}/>}
        <ChoicePicker hideLabel triggerStyle="capsule" label={label} disabled={busy}
          value={String(pending ?? policy.trash_days)}
          items={options.sort((a,b) => a-b).map(n => ({value:String(n), label:format.format(n)}))}
          onChange={value => {
            const days = Number(value);
            if (days === policy.trash_days) { setPending(undefined); setError('') }
            else if (days < policy.trash_days && policy.trashed) setPending(days);
            else void save(days);
          }}/>
      </div>
      {pending !== undefined ? <div className="settings-row">
        {affected > 0 && <span className="settings-identity">{uiText('purgeSession')} · {affected}</span>}
        <button type="button" className="settings-button" disabled={busy} onClick={()=>{setPending(undefined);setError('')}}>{uiText('cancelEdit')}</button>
        <button type="button" className="settings-primary" disabled={busy} onClick={()=>save(pending)}>{uiText(error?'retry':'save')}</button>
      </div> : policy.trashed > 0 && <>
        <div className="settings-row" style={{flexWrap:'wrap'}}>
          <button type="button" className="settings-link" aria-expanded={expanded} onClick={()=>expand(!expanded)}>
            <ChevronRight size={15} style={{transform:expanded?'rotate(90deg)':undefined}}/>
            {uiText('trashedSessions')} · {policy.trashed}
          </button>
          <ConfirmAction name={String(policy.trashed)} label={uiText('emptySessionTrash')} busy={busy} confirm={()=>remove('emptySessionTrash')}/>
        </div>
        {expanded && <>
          {(policy.trashed>8 || query) && <div className="settings-row">
            <label className="am-search" style={{width:'100%',height:36}}>
              <Search size={15} aria-hidden="true"/>
              <input type="search" placeholder={uiText('searchSessions')} aria-label={uiText('searchSessions')}
                value={query} onChange={e=>search(e.target.value)}/>
            </label>
          </div>}
          {matches.length===0 && <div className="settings-row">{uiText('noHistory')}</div>}
          {matches.map(s=><div className="settings-row" key={s.id}>
            <div className="settings-identity">
              <strong>{s.title}</strong>
              <small>{s.title!==s.topic && s.topic+' · '}{new Date(s.deleted_at*1000).toLocaleDateString(currentLocale())}</small>
            </div>
            <button type="button" className="settings-button" disabled={busy}
              onClick={()=>remove('restoreDeletedSession',s.id).catch(e=>setError(workspaceError(e)))}>{uiText('restore')}</button>
            <ConfirmAction icon={<Trash2 size={15}/>} name={s.title} label={uiText('purgeSession')}
              busy={busy} confirm={()=>remove('purgeDeletedSession',s.id)}/>
          </div>)}
        </>}
      </>}
    </div> : !error && <span role="status">{uiText('loading')}</span>}
    {error && <p role="alert" className="settings-error">{error}
      {!policy && <button type="button" className="settings-button" onClick={()=>reload(n=>n+1)}>{uiText('retry')}</button>}
    </p>}
  </section>;
}
