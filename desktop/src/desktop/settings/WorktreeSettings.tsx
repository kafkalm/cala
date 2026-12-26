import type {WorkspaceApi} from '../../api/workspace';
import {currentLocale, uiText} from '../../i18n';
import {workspaceError} from '../../api/workspace';
import {SubmitButton} from '../../ui/SubmitButton';
import {useEffect,useState} from 'react';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {WorktreeUsage} from './WorktreeUsage';
import {filePicker} from '../../api/host';
import {FolderOpen,LoaderCircle} from 'lucide-react';
import {Switch} from '@base-ui/react/switch';


type Settings={root:string|null;default_root:string;fetch_before_create:boolean;cleanup_minutes?:number};

function cleanupLabel(minutes:number) {
  if (!minutes) return uiText('cleanupArchiveOnly');
  const [unit,divisor]=minutes<60?['minute',1] as const:minutes<1440?['hour',60] as const:['day',1440] as const;
  const locale=currentLocale();
  const duration=new Intl.NumberFormat(locale,{style:'unit',unit,unitDisplay:'long'}).format(minutes/divisor);
  const time=locale.startsWith('zh')?duration.replace(/^(\d+)\s*/, '$1 '):duration;
  return uiText('cleanupAfter',{time});
}

export function WorktreeSettings({api,hostId}:{api:WorkspaceApi;hostId:string;}){
  const [settings,setSettings]=useState<Settings>();
  const [root,setRoot]=useState('');
  const [choosing,setChoosing]=useState(false);
  const [rootError,setRootError]=useState('');
  const [error,setError]=useState('');
  const [saving,setSaving]=useState<'root'|'fetch'|'cleanup'>();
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

  function editRoot(path:string){
    setRoot(path);
    setSaved(false);
    setRootError('');
  }
  async function chooseRoot(){
    if(!filePicker || !settings || choosing || saving)return;
    setChoosing(true);
    try{
      const choice=await filePicker.pickDirectory(settings.root || settings.default_root);
      if(choice?.path)editRoot(choice.path);
    }catch(e){setRootError(workspaceError(e))}
    finally{setChoosing(false)}
  }

  async function save(change:{root:string}|{fetch_before_create:boolean}|{cleanup_minutes:number}){
    if(saving)return;
    setSaving('root' in change?'root':'cleanup_minutes' in change?'cleanup':'fetch');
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
  const minutes=settings?.cleanup_minutes;
  const intervals=[30,120,1440,10080,0];
  if(minutes!==undefined&&!intervals.includes(minutes))intervals.unshift(minutes);
  const original=settings?.root??'';
  const label=uiText('fetchBeforeCreatingWorktrees');
  return <section className="settings-section worktree-settings">
    <h2>{uiText('worktreeLabel')}</h2>
    {settings?<div className="settings-list">
      <form className="settings-row" onSubmit={e=>{e.preventDefault();if(!saving&&root!==original)void save({root})}}
        onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))setSaved(false)}}>
        <label htmlFor="worktree-root">{uiText('worktreeRoot')}</label>
        <div className="directory-row">
          <FolderOpen size={17} aria-hidden="true"/>
          <input id="worktree-root" value={root} placeholder={settings.default_root} title={root||settings.default_root}
            aria-invalid={!!rootError} aria-describedby={rootError?'worktree-root-error':undefined}
            spellCheck={false} readOnly={!!saving} onChange={e=>editRoot(e.target.value)}
            onKeyDown={e=>{if(e.key==='Escape'&&!saving&&root!==original){e.stopPropagation();setRoot(original);setRootError('')}}}/>
          {!hostId&&filePicker&&<button type="button" className="directory-change" disabled={!!saving}
            aria-disabled={choosing} aria-busy={choosing} onClick={chooseRoot}>
            <span>{uiText('changeFolder')}</span>
            {choosing&&<LoaderCircle size={16} className="spin" aria-hidden="true"/>}
          </button>}
        </div>
        {(root!==original||saved)&&<SubmitButton busy={saving==='root'} saved={saved} disabled={!!saving}>{uiText('save')}</SubmitButton>}
        {rootError&&<p id="worktree-root-error" className="settings-error" role="alert">{rootError}</p>}
      </form>
      <label className="settings-row"><span>{label}</span>
        <Switch.Root className="topic-switch" aria-label={label} disabled={!!saving&&saving!=='fetch'}
          readOnly={saving==='fetch'} aria-busy={saving==='fetch'} checked={settings.fetch_before_create}
          onCheckedChange={fetch_before_create=>void save({fetch_before_create})}><Switch.Thumb/></Switch.Root>
      </label>
      {minutes!==undefined&&<>
        <div className="settings-row worktree-cleanup" aria-busy={saving==='cleanup'}>
          <div className="settings-identity">
            <span>{uiText('worktreeCleanup')}</span>
            <small>{uiText('cleanupSnapshot')}</small>
          </div>
          {saving==='cleanup'&&<LoaderCircle className="spin" size={15} aria-label={uiText('saving')}/>}
          <ChoicePicker hideLabel triggerStyle="capsule" label={uiText('worktreeCleanup')}
            disabled={!!saving} value={String(minutes)}
            items={intervals.map(n=>({value:String(n),label:cleanupLabel(n)}))}
            onChange={value=>{if(Number(value)!==minutes) void save({cleanup_minutes:Number(value)})}}/>
        </div>
        <WorktreeUsage api={api} hostId={hostId} minutes={minutes}/>
      </>}
    </div>:error?<button className="settings-button" onClick={()=>setRetry(n=>n+1)}>{uiText('retry')}</button>:<span role="status">{uiText('loading')}</span>}
    {error&&<p className="settings-error" role="alert">{error}</p>}
  </section>;
}
