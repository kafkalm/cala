import {uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {SubmitButton} from '../../ui/SubmitButton';
import React,{useEffect,useState} from 'react';
import {Switch} from '@base-ui/react/switch';
import type {WorkspaceApi} from '../topics/AgentPicker';

type Settings={root:string|null;default_root:string;fetch_before_create:boolean};
export function WorktreeSettings({api,hostId}:{api:WorkspaceApi;hostId:string;}){
  const [settings,setSettings]=useState<Settings>();
  const [root,setRoot]=useState('');
  const [rootError,setRootError]=useState('');
  const [error,setError]=useState('');
  const [saving,setSaving]=useState<'root'|'fetch'>();
  const [saved,setSaved]=useState(false);
  const [retry,setRetry]=useState(0);
  useEffect(()=>{
    let active=true;
    setError('');
    api<Settings>('worktreeSettings',{hostId}).then(value=>{
      if(active){setSettings(value);setRoot(value.root??'')}
    }).catch(e=>{if(active)setError(workspaceError(e))});
    return ()=>{active=false};
  },[api,hostId,retry]);

  async function save(change:{root:string}|{fetch_before_create:boolean}){
    setSaving('root' in change?'root':'fetch');
    if('root' in change)setRootError('');else setError('');
    try{
      const value=await api<Settings>('saveWorktreeSettings',{hostId,...change});
      setSettings(value);
      if('root' in change){setRoot(value.root??'');setSaved(true)}
    }catch(e){
      const message=workspaceError(e);
      if('root' in change)setRootError(message.includes('Expected an absolute path')?uiText('enterAnAbsolutePath'):message);
      else setError(message);
    }finally{setSaving(undefined)}
  }
  const original=settings?.root??'';
  const label=uiText('fetchBeforeCreatingWorktrees');
  return <section className="settings-section worktree-settings">
    <h2>{uiText('worktreeLabel')}</h2>
    {settings?<div className="settings-list">
      <form className="settings-row" onSubmit={e=>{e.preventDefault();if(!saving&&root!==original)void save({root})}}
        onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))setSaved(false)}}>
        <label htmlFor="worktree-root">{uiText('worktreeRoot')}</label>
        <div className="settings-field">
          <input id="worktree-root" value={root} placeholder={settings.default_root} title={root||settings.default_root}
            aria-invalid={!!rootError} aria-describedby={rootError?'worktree-root-error':undefined}
            spellCheck={false} readOnly={!!saving} onChange={e=>{setRoot(e.target.value);setSaved(false);setRootError('')}}
            onKeyDown={e=>{if(e.key==='Escape'&&!saving&&root!==original){e.stopPropagation();setRoot(original);setRootError('')}}}/>
        </div>
        {(root!==original||saved)&&<SubmitButton busy={saving==='root'} saved={saved} disabled={saving==='fetch'}>{uiText('save')}</SubmitButton>}
        {rootError&&<p id="worktree-root-error" className="settings-error" role="alert">{rootError}</p>}
      </form>
      <label className="settings-row"><span>{label}</span>
        <Switch.Root className="topic-switch" aria-label={label} disabled={saving==='root'}
          readOnly={saving==='fetch'} aria-busy={saving==='fetch'} checked={settings.fetch_before_create}
          onCheckedChange={fetch_before_create=>void save({fetch_before_create})}><Switch.Thumb/></Switch.Root>
      </label>
    </div>:error?<button className="settings-button" onClick={()=>setRetry(n=>n+1)}>{uiText('retry')}</button>:<span role="status">{uiText('loading')}</span>}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </section>;
}
