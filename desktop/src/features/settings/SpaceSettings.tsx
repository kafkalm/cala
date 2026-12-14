import {uiText} from '../../i18n';
import {connections} from '../../api/accounts';
import React,{useEffect,useState} from 'react';
import {ArrowUpRight} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {ConnectionIcon} from './ConnectionIcon';
import {EmojiPicker} from '../projects/EmojiPicker';

export type SettingsSpace={id:string;name:string;icon?:string;feishu_account:string;feishu_connections?:string[]|null;slack_connections?:string[]|null};
type Connection={id:string;name:string};
type Selection={feishu:string[]|null;slack:string[]|null};
export function SpaceSettings({space,appearance,api,reload,openConnections}:{space:SettingsSpace;appearance:Appearance;api:WorkspaceApi;reload:()=>Promise<void>;openConnections:()=>void}){

  const [name,setName]=useState(space.name),[icon,setIcon]=useState(space.icon||'🏝️');
  const [rows,setRows]=useState<{feishu:Connection[];slack:Connection[]}>({feishu:[],slack:[]});
  const [selection,setSelection]=useState<Selection>({feishu:space.feishu_connections??null,slack:space.slack_connections??null});
  const [error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(false),[loading,setLoading]=useState(true);
  useEffect(()=>{let current=true;connections().then(({feishu,slack})=>{if(current)setRows({feishu,slack})}).catch(e=>{if(current)setError(String(e))}).finally(()=>{if(current)setLoading(false)});return()=>{current=false}},[space.id]);
  async function saveConnections(next:Selection){setBusy(true);setError('');setNotice('');try{await api('updateSpace',{id:space.id,connections:next});setSelection(next);await reload();setNotice('connections')}catch(e){setError(String(e))}finally{setBusy(false)}}
  const all=selection.feishu===null&&selection.slack===null;
  return <><header className="settings-page-heading"><div><h1>{uiText('spaceSettings')}</h1><span>{space.name}</span></div></header>
    <form className="settings-form" onSubmit={async e=>{e.preventDefault();if(!name.trim())return;setBusy(true);setError('');try{await api('updateSpace',{id:space.id,name:name.trim(),icon});await reload();setNotice('details')}catch(e){setError(String(e))}finally{setBusy(false)}}} aria-label={uiText('spaceDetails')}>
      <div className="settings-space-name"><EmojiPicker value={icon} onChange={value=>{setIcon(value);setNotice('')}} locale={appearance.locale} t={appearance.t} label={uiText('chooseIconLabel')}/><label className="settings-field">{uiText('spaceName')}<input name="name" required value={name} onChange={e=>{setName(e.target.value);setNotice('')}}/></label></div><footer>{notice==='details'&&name.trim()===space.name&&icon===(space.icon||'🏝️')&&<span role="status">{uiText('saved')}</span>}<button className="settings-primary" disabled={busy}>{uiText('save')}</button></footer>
    </form><section className="space-connections"><h2>{uiText('connections')}</h2><div className="settings-section-heading"><div className="settings-segment" aria-label={uiText('inheritance')}><button aria-pressed={all} disabled={busy||loading} onClick={()=>void saveConnections({feishu:null,slack:null})}>{uiText('allFromUser')}</button><button aria-pressed={!all} disabled={busy||loading} onClick={()=>void saveConnections({feishu:selection.feishu??rows.feishu.map(r=>r.id),slack:selection.slack??rows.slack.map(r=>r.id)})}>{uiText('choose')}</button></div><button className="settings-link" onClick={openConnections}>{uiText('manageUserConnections')}<ArrowUpRight size={14}/></button></div>
      {loading?<p role="status">{uiText('loading')}</p>:(['feishu','slack'] as const).map(kind=><section className="settings-section" key={kind}><h2>{kind==='feishu'?uiText('feishu'):'Slack'}</h2><div className="settings-list">{rows[kind].map(row=><div className="settings-row" key={row.id}><ConnectionIcon kind={kind}/><div className="settings-identity"><strong>{row.name}</strong><small>{uiText('fromUser')}</small></div><button className="topic-switch" role="switch" aria-label={row.name} aria-checked={selection[kind]===null||selection[kind]!.includes(row.id)} disabled={busy||all} onClick={()=>{const ids=selection[kind]??rows[kind].map(r=>r.id);void saveConnections({...selection,[kind]:ids.includes(row.id)?ids.filter(id=>id!==row.id):[...ids,row.id]})}}><span/></button></div>)}{!rows[kind].length&&<div className="settings-empty"><button className="settings-link" onClick={openConnections}>{uiText('addConnection')}<ArrowUpRight size={14}/></button></div>}</div></section>)}
    {notice==='connections'&&<p className="settings-status" role="status">{uiText('connectionsUpdated')}</p>}</section>{error&&<p className="settings-error" role="alert">{error}</p>}</>;
}
