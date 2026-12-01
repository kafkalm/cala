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
  const zh=appearance.locale==='zh-CN';
  const [tab,setTab]=useState('connections'),[name,setName]=useState(space.name),[icon,setIcon]=useState(space.icon||'🏝️');
  const [rows,setRows]=useState<{feishu:Connection[];slack:Connection[]}>({feishu:[],slack:[]});
  const [selection,setSelection]=useState<Selection>({feishu:space.feishu_connections??null,slack:space.slack_connections??null});
  const [error,setError]=useState(''),[notice,setNotice]=useState(''),[busy,setBusy]=useState(false),[loading,setLoading]=useState(true);
  useEffect(()=>{let current=true;connections().then(({feishu,slack})=>{if(current)setRows({feishu,slack})}).catch(e=>{if(current)setError(String(e))}).finally(()=>{if(current)setLoading(false)});return()=>{current=false}},[space.id]);
  async function saveConnections(next:Selection){setBusy(true);setError('');setNotice('');try{await api('updateSpace',{id:space.id,connections:next});setSelection(next);await reload();setNotice(zh?'已更新':'Updated')}catch(e){setError(String(e))}finally{setBusy(false)}}
  const all=selection.feishu===null&&selection.slack===null;
  return <><header className="settings-page-heading"><div><h1>{zh?'Space 设置':'Space Settings'}</h1><span>{space.name}</span></div></header>
    <nav className="settings-tabs" aria-label={zh?'Space 设置分类':'Space settings sections'}>{['general','connections'].map(value=><button key={value} aria-current={tab===value?'page':undefined} onClick={()=>setTab(value)}>{value==='general'?(zh?'通用':'General'):(zh?'连接':'Connections')}</button>)}</nav>
    {tab==='general'?<form className="settings-form" onSubmit={async e=>{e.preventDefault();if(!name.trim())return;setBusy(true);setError('');try{await api('updateSpace',{id:space.id,name:name.trim(),icon});await reload();setNotice(zh?'已保存':'Saved')}catch(e){setError(String(e))}finally{setBusy(false)}}} aria-label={zh?'Space 基本信息':'Space details'}>
      <div className="settings-space-name"><EmojiPicker value={icon} onChange={setIcon} locale={appearance.locale} t={appearance.t} label={zh?'选择图标':'Choose icon'}/><label className="settings-field">{zh?'名称':'Name'}<input name="name" required value={name} onChange={e=>setName(e.target.value)}/></label></div><footer><button className="settings-primary" disabled={busy}>{zh?'保存':'Save'}</button></footer>
    </form>:<><div className="settings-section-heading"><div className="settings-segment" aria-label={zh?'继承方式':'Inheritance'}><button aria-pressed={all} disabled={busy||loading} onClick={()=>void saveConnections({feishu:null,slack:null})}>{zh?'全部继承':'All from User'}</button><button aria-pressed={!all} disabled={busy||loading} onClick={()=>void saveConnections({feishu:selection.feishu??rows.feishu.map(r=>r.id),slack:selection.slack??rows.slack.map(r=>r.id)})}>{zh?'选择继承':'Choose'}</button></div><button className="settings-link" onClick={openConnections}>{zh?'管理 User 连接':'Manage User connections'}<ArrowUpRight size={14}/></button></div>
      {loading?<p role="status">{zh?'加载中…':'Loading…'}</p>:(['feishu','slack'] as const).map(kind=><section className="settings-section" key={kind}><h2>{kind==='feishu'?'Feishu':'Slack'}</h2><div className="settings-list">{rows[kind].map(row=><div className="settings-row" key={row.id}><ConnectionIcon kind={kind}/><div className="settings-identity"><strong>{row.name}</strong><small>{zh?'来自 User':'From User'}</small></div><button className="topic-switch" role="switch" aria-label={row.name} aria-checked={selection[kind]===null||selection[kind]!.includes(row.id)} disabled={busy||all} onClick={()=>{const ids=selection[kind]??rows[kind].map(r=>r.id);void saveConnections({...selection,[kind]:ids.includes(row.id)?ids.filter(id=>id!==row.id):[...ids,row.id]})}}><span/></button></div>)}{!rows[kind].length&&<div className="settings-empty"><button className="settings-link" onClick={openConnections}>{zh?'添加连接':'Connect account'}<ArrowUpRight size={14}/></button></div>}</div></section>)}
    </>}{error&&<p className="settings-error" role="alert">{error}</p>}{notice&&<p className="settings-status" role="status">{notice}</p>}</>;
}
