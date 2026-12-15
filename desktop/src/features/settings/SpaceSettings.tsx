import {uiText} from '../../i18n';
import {defaultSpaceIcon,workspaceError,type Space} from '../../api/workspace';
import {connections} from '../../api/accounts';
import React,{useEffect,useState} from 'react';
import {ArrowUpRight,LoaderCircle} from 'lucide-react';
import {Switch} from '@base-ui/react/switch';
import {useSelectionMotion} from '../../ui/useSelectionMotion';
import type {Appearance} from '../../useAppearance';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';
import {SubmitButton} from '../../ui/SubmitButton';
import {EmojiPicker} from '../projects/EmojiPicker';

type Connection={id:string;name:string};
type Selection={feishu:string[]|null;slack:string[]|null};
const inheritanceModes=['allFromUser','choose'] as const;
export function SpaceSettings({space,appearance,api,applySpace,openConnections}:{space:Space;appearance:Appearance;api:WorkspaceApi;applySpace:(value:Space)=>void;openConnections:()=>void}){

  const [name,setName]=useState(space.name),[icon,setIcon]=useState(space.icon||defaultSpaceIcon);
  const [rows,setRows]=useState<{feishu:Connection[];slack:Connection[]}>({feishu:[],slack:[]});
  const selection:Selection={feishu:space.feishu_connections??null,slack:space.slack_connections??null};
  const [detailsError,setDetailsError]=useState('');
  const [error,setError]=useState(''),[notice,setNotice]=useState(''),[saving,setSaving]=useState<string>(),[loading,setLoading]=useState(true);
  useEffect(()=>{let current=true;connections().then(({feishu,slack})=>{if(current)setRows({feishu,slack})}).catch(e=>{if(current)setError(workspaceError(e))}).finally(()=>{if(current)setLoading(false)});return()=>{current=false}},[space.id]);
  const busy=!!saving;
  async function saveConnections(next:Selection,control:string){
    if(busy)return;
    setSaving(control);setError('');setNotice('');
    try{
      await api('updateSpace',{id:space.id,connections:next});
      applySpace({...space,feishu_connections:next.feishu,slack_connections:next.slack});
      setNotice('connections');
    }catch(e){setError(workspaceError(e))}
    finally{setSaving(undefined)}
  }
  async function saveDetails(event:React.FormEvent){
    event.preventDefault();
    if(busy||!name.trim())return;
    setSaving('details');setDetailsError('');setNotice('');
    const details={id:space.id,name:name.trim(),icon};
    try{
      await api('updateSpace',details);
      applySpace({...space,...details});
      setNotice('details');
    }catch(e){setDetailsError(workspaceError(e))}
    finally{setSaving(undefined)}
  }
  const all=selection.feishu===null&&selection.slack===null;
  const current=all?'allFromUser':'choose';
  const modes=useSelectionMotion<HTMLDivElement>(current,'[aria-pressed=true]');
  return <><header className="settings-page-heading"><h1>{uiText('spaceSettings')}</h1></header>
    <form className="settings-form space-details" onSubmit={saveDetails} aria-label={uiText('spaceDetails')}>
      <div className="settings-space-name">
        <EmojiPicker value={icon} onChange={value=>{setIcon(value);setDetailsError('');setNotice('')}} locale={appearance.locale} t={appearance.t} label={uiText('chooseIconLabel')}/>
        <div className="settings-field"><input name="name" aria-label={uiText('spaceName')} placeholder={uiText('spaceName')} required value={name} onChange={e=>{setName(e.target.value);setDetailsError('');setNotice('')}}/></div>
        <SubmitButton busy={saving==='details'} disabled={busy||!name.trim()}
          saved={notice==='details'&&name.trim()===space.name&&icon===(space.icon||defaultSpaceIcon)}>{uiText('save')}</SubmitButton>
      </div>
      {detailsError&&<p className="settings-error" role="alert">{detailsError}</p>}
    </form>
    <section className="space-connections">
      <h2>{uiText('connections')}</h2>
      <div className="settings-section-heading">
        <div ref={modes} className="settings-segment" role="group" aria-label={uiText('inheritance')}>
          {inheritanceModes.map(mode=><button key={mode} aria-pressed={mode===current}
            disabled={loading} aria-disabled={busy||undefined} aria-busy={saving===mode}
            onClick={()=>void saveConnections(mode==='allFromUser'?{feishu:null,slack:null}:{
              feishu:selection.feishu??rows.feishu.map(r=>r.id),slack:selection.slack??rows.slack.map(r=>r.id)
            },mode)}>
            <span>{uiText(mode)}</span>
            {saving===mode&&<LoaderCircle className="spin" aria-hidden="true" size={15}/>}
          </button>)}
        </div>
        <button className="settings-link" onClick={openConnections}>{uiText('manageUserConnections')}<ArrowUpRight size={14}/></button>
      </div>
      {loading?<p role="status">{uiText('loading')}</p>:(['feishu','slack'] as const).map(kind=>
        <section className="settings-section" key={kind}>
          <h2>{kind==='feishu'?uiText('feishu'):'Slack'}</h2>
          <div className="settings-list">
            {rows[kind].map(row=>{
              const key=kind+'-'+row.id;
              const ids=selection[kind]??rows[kind].map(r=>r.id);
              return <div className="settings-row" key={row.id}>
                <ConnectionIcon kind={kind}/>
                <div className="settings-identity"><strong>{row.name}</strong><small>{uiText('fromUser')}</small></div>
                <Switch.Root className="topic-switch" aria-label={row.name} checked={ids.includes(row.id)}
                  disabled={all} readOnly={busy} aria-busy={saving===key}
                  onCheckedChange={checked=>void saveConnections({...selection,
                    [kind]:checked?[...ids,row.id]:ids.filter(id=>id!==row.id)
                  },key)}><Switch.Thumb/></Switch.Root>
              </div>
            })}
            {!rows[kind].length&&<div className="settings-empty">
              <button className="settings-link" onClick={openConnections}>{uiText('addConnection')}<ArrowUpRight size={14}/></button>
            </div>}
          </div>
        </section>
      )}
      {notice==='connections'&&<p className="settings-status" role="status">{uiText('connectionsUpdated')}</p>}
      {error&&<p className="settings-error" role="alert">{error}</p>}
    </section>
  </>;
}
