import {AgentPicker,type AgentSelection} from '../topics/AgentPicker';
import {workspaceApi} from '../../api/workspace';
import {Modal} from '../../ui/Modal';
import React, {useRef, useState} from 'react';
import {FolderOpen, X, History} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {OpenAIIcon, ClaudeIcon} from '../../ui/AgentBrandIcons';
import {ChoicePicker} from '../../ui/ChoicePicker';
import {EmojiPicker} from './EmojiPicker';
import type {NamedProject} from './project';

type DirectoryChoice = {name:string; path?:string};
declare global {
  interface Window {
    calaWorkspace?: {pickDirectory:() => Promise<DirectoryChoice | null>};
    showDirectoryPicker?: () => Promise<FileSystemDirectoryHandle>;
  }
}

export const agents = ['Codex', 'Claude Code'] as const;
export type Agent = typeof agents[number];

export function AgentChoices<T extends string>({value, onChange, disabled = false, t, options, labels}: {
  value:T; onChange:(value:T) => void; disabled?:boolean; t:Appearance['t'];
  options?:readonly T[]; labels?:Record<string,string>;
}) {
  return <ChoicePicker value={value} onChange={onChange} disabled={disabled} label={t('defaultAgent')}
    items={(options || ['', ...agents] as T[]).map(agent => {
      const Icon = (agent === 'Codex' || agent === 'codex') ? OpenAIIcon : (agent === 'Claude Code' || agent === 'claude') ? ClaudeIcon : History;
      return {value:agent,label:labels?.[agent] || agent || t('lastAgent'),icon:<Icon className={agent ? 'agent-brand-icon' : undefined} size={18}/>};
    })}/>;
}

export function ProjectSetup({appearance, onCreate, close}: {
  appearance: Appearance; onCreate: (project: NamedProject, defaultAgent: Agent | '') => void | Promise<void>; close: () => void;
}) {
  const {t, locale} = appearance;
  const nameInput = useRef<HTMLInputElement>(null);
  const [error,setError]=useState('');
  const [saving,setSaving]=useState(false);
  const [name, setName] = useState('');
  const [selection,setSelection]=useState<AgentSelection>({agent:'codex'});
  const api=<T,>(op:string,args?:unknown)=>workspaceApi<T>(op,args);
  const [icon, setIcon] = useState('📁');
  const [directory, setDirectory] = useState<DirectoryChoice | null>(null);
  const title = name.trim() || directory?.name || '';
  async function chooseDirectory() {
    if (window.calaWorkspace) {
      const choice = await window.calaWorkspace.pickDirectory();
      if (choice) setDirectory(choice);
      return;
    }
  }
  return <Modal className="project-editor project-setup project-sheet" aria-labelledby="project-title"
    onClose={close} onClick={e => e.stopPropagation()} >
    <form aria-labelledby="project-title" onSubmit={async e => {
      e.preventDefault();
      if (!title || saving) return;
      setSaving(true);
      try { await onCreate({id:crypto.randomUUID(), name:title, icon, workdir:directory?.path ?? null,
         default_agent:selection.agent,default_provider_id:selection.provider_id,default_model:selection.model}, selection.agent==='claude'?'Claude Code':'Codex');
      close();
      } catch(e){setError(String(e));} finally {setSaving(false);}
    }}>
      {error && <p role="alert">{error}</p>}
      <header className="project-sheet-heading">
        <h1 id="project-title">{t('newProject')}</h1>
        <button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} onClick={() => close()}><X size={16}/></button>
      </header>
      <section className="project-fields">
        <label htmlFor="new-project-name">{t('projectName')}</label>
        <div className="editor-row">
        <EmojiPicker value={icon} onChange={setIcon} locale={locale} t={t} label={t('chooseIcon',{name:title || t('newProject')})}/>
        <input id="new-project-name" ref={nameInput} maxLength={48} placeholder={directory?.name} value={name} onChange={e => setName(e.target.value)}/></div>
        <div className="directory-label">{t('workspaceLocation')}</div>
        <div className="directory-row">
          <FolderOpen size={17} aria-hidden="true"/>
          <span className="truncate" title={directory?.path ?? directory?.name}>{directory?.path ?? directory?.name ?? t('managedFolder')}</span>
          {window.calaWorkspace?<button type="button" onClick={chooseDirectory}>{t('changeFolder')}</button>:<input aria-label={t('workspaceLocation')} value={directory?.path||''} onChange={e=>setDirectory(e.target.value?{name:e.target.value.split('/').filter(Boolean).at(-1)||'',path:e.target.value}:null)}/>}
          {directory && <button type="button" className="directory-reset" title={t('useDefaultFolder')} aria-label={t('useDefaultFolder')}
            onClick={() => setDirectory(null)}><X size={14}/></button>}
        </div>
        <div className="topic-execution"><AgentPicker value={selection} onChange={setSelection} api={api} locale={locale} label={t('defaultAgent')} hideAccess disabled={saving}/></div>
      </section>
      <footer><button type="button" onClick={() => close()}>{t('cancelEdit')}</button>
        <button className="settings-primary" disabled={!title || saving}>{t('createProject')}</button></footer>
    </form>
  </Modal>;
}

export function ProjectAgentSettings({name, initial, appearance, save, close}: {
  name:string; initial:Agent | ''; appearance:Appearance; save:(value:Agent | '') => void; close:() => void;
}) {
  const {t} = appearance;
  const [value, setValue] = useState(initial);
  return <Modal className="project-editor project-setup" aria-labelledby="settings-title" onClose={close}
    onClick={e => e.stopPropagation()} >
    <form onSubmit={e => {e.preventDefault(); save(value); close();}}>
      <h1 id="settings-title">{name}</h1>
      <AgentChoices value={value} onChange={setValue} t={t}/>
      <footer><button type="button" onClick={() => close()}>{t('cancelEdit')}</button><button className="settings-primary">{t('saveAgent')}</button></footer>
    </form>
  </Modal>;
}
