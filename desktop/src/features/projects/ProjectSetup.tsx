import React, {useEffect, useRef, useState, useId} from 'react';
import {FolderOpen, Plus, X, History, ChevronsUpDown, Check} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {OpenAIIcon, ClaudeIcon} from '../../ui/AgentBrandIcons';
import {EmojiPicker} from './EmojiPicker';
import type {NamedProject} from './useProjects';

type DirectoryChoice = {name:string; path?:string};
declare global {
  interface Window {
    calaWorkspace?: {pickDirectory:() => Promise<DirectoryChoice | null>};
    showDirectoryPicker?: () => Promise<FileSystemDirectoryHandle>;
  }
}

export const agents = ['Codex', 'Claude Code'] as const;
export type Agent = typeof agents[number];

function AgentChoices({value, onChange, disabled = false, t}: {
  value:Agent | ''; onChange:(value:Agent | '') => void; disabled?:boolean; t:Appearance['t'];
}) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const Icon = value === 'Codex' ? OpenAIIcon : value === 'Claude Code' ? ClaudeIcon : History;
  return <div className="agent-picker">
    <span id={id + '-label'} className="agent-picker-label">{t('defaultAgent')}</span>
    <button ref={trigger} type="button" className="agent-picker-trigger" disabled={disabled}
      popoverTarget={id} aria-haspopup="menu" aria-expanded={open} aria-labelledby={id + '-label ' + id + '-value'}
      onKeyDown={e => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {e.preventDefault(); panel.current?.showPopover();}
      }}>
      <Icon className={value ? "agent-brand-icon" : undefined} size={18} aria-hidden="true"/><span id={id + '-value'}>{value || t('lastAgent')}</span><ChevronsUpDown size={14} aria-hidden="true"/>
    </button>
    <div ref={panel} id={id} popover="auto" role="menu" aria-labelledby={id + '-label'} className="agent-picker-menu"
      onToggle={e => {
        const expanded = e.newState === 'open';
        setOpen(expanded);
        if (!expanded) return;
        const box = trigger.current!.getBoundingClientRect();
        const menu = panel.current!;
        menu.style.width = box.width + 'px';
        menu.style.left = box.left + 'px';
        menu.style.top = (box.bottom + menu.offsetHeight + 8 > innerHeight ? box.top - menu.offsetHeight - 6 : box.bottom + 6) + 'px';
        menu.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
      }} onKeyDown={e => {
        if (!['ArrowDown','ArrowUp','Home','End'].includes(e.key)) return;
        e.preventDefault();
        const items = Array.from(e.currentTarget.querySelectorAll('button'));
        const index = items.indexOf(document.activeElement as HTMLButtonElement);
        const next = e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : (index + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
        items[next]?.focus();
      }}>
      {(['', ...agents] as const).map(agent => {
        const ItemIcon = agent === 'Codex' ? OpenAIIcon : agent === 'Claude Code' ? ClaudeIcon : History;
        return <button type="button" role="menuitemradio" aria-checked={agent === value} key={agent}
          onClick={() => {onChange(agent); panel.current?.hidePopover(); trigger.current?.focus();}}>
          <ItemIcon className={agent ? "agent-brand-icon" : undefined} size={18} aria-hidden="true"/><span>{agent || t('lastAgent')}</span>
          {agent === value && <Check size={15} aria-hidden="true"/>}
        </button>;
      })}
    </div>
  </div>;
}

export function ProjectSetup({appearance, onCreate, close}: {
  appearance: Appearance; onCreate: (project: NamedProject, defaultAgent: Agent | '') => void | Promise<void>; close: () => void;
}) {
  const {t, locale} = appearance;
  const ref = useRef<HTMLDialogElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const [error,setError]=useState('');
  const [saving,setSaving]=useState(false);
  const [name, setName] = useState('');
  const [defaultAgent, setDefaultAgent] = useState<Agent | ''>('');
  const [icon, setIcon] = useState('📁');
  const [directory, setDirectory] = useState<DirectoryChoice | null>(null);
  const browserInput = useRef<HTMLInputElement>(null);
  const title = name.trim() || directory?.name || '';
  async function chooseDirectory() {
    if (window.calaWorkspace) {
      const choice = await window.calaWorkspace.pickDirectory();
      if (choice) setDirectory(choice);
      return;
    }
    if (window.showDirectoryPicker) {
      try {
        const folder = await window.showDirectoryPicker();
        setDirectory({name:folder.name});
        return;
      } catch (error) {
        if (error instanceof DOMException && error.name === 'AbortError') return;
      }
    }
    browserInput.current?.click();
  }
  useEffect(() => {ref.current?.showModal(); nameInput.current?.focus();}, []);
  return <dialog ref={ref} className="project-editor project-setup project-sheet" aria-labelledby="project-title"
    onClose={close} onClick={e => e.stopPropagation()} onKeyDown={e => e.stopPropagation()}>
    <form aria-labelledby="project-title" onSubmit={async e => {
      e.preventDefault();
      if (!title || saving) return;
      setSaving(true);
      try { await onCreate({id:crypto.randomUUID(), name:title, icon, workdir:directory?.path ?? null,
        previewFolderName:directory && !directory.path ? directory.name : undefined}, defaultAgent);
      ref.current?.close();
      } catch(e){setError(String(e));} finally {setSaving(false);}
    }}>
      {error && <p role="alert">{error}</p>}
      <header className="project-sheet-heading">
        <EmojiPicker value={icon} onChange={setIcon} locale={locale} t={t} label={t('chooseIcon',{name:title || t('newProject')})}/>
        <h1 id="project-title">{t('newProject')}</h1>
        <button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} onClick={() => ref.current?.close()}><X size={16}/></button>
      </header>
      <section className="project-fields">
        <label htmlFor="new-project-name">{t('projectName')}</label>
        <input id="new-project-name" ref={nameInput} maxLength={48} placeholder={directory?.name} value={name} onChange={e => setName(e.target.value)}/>
        <div className="directory-label">{t('workspaceLocation')}</div>
        <div className="directory-row">
          <FolderOpen size={17} aria-hidden="true"/>
          <span className="truncate" title={directory?.path ?? directory?.name}>{directory?.path ?? directory?.name ?? t('managedFolder')}</span>
          <button type="button" onClick={chooseDirectory}>{t('changeFolder')}</button>
          {directory && <button type="button" className="directory-reset" title={t('useDefaultFolder')} aria-label={t('useDefaultFolder')}
            onClick={() => setDirectory(null)}><X size={14}/></button>}
        </div>
        <input hidden type="file" ref={browserInput} {...{webkitdirectory:''}} onChange={e => {
          const folder = e.target.files?.[0]?.webkitRelativePath.split('/')[0];
          if (folder) setDirectory({name:folder});
          e.target.value = '';
        }}/>
        <AgentChoices value={defaultAgent} onChange={setDefaultAgent} disabled={saving} t={t}/>
      </section>
      <footer><button type="button" onClick={() => ref.current?.close()}>{t('cancelEdit')}</button>
        <button disabled={!title || saving}><Plus size={14} aria-hidden="true"/>{t('createProject')}</button></footer>
    </form>
  </dialog>;
}

export function ProjectAgentSettings({name, initial, appearance, save, close}: {
  name:string; initial:Agent | ''; appearance:Appearance; save:(value:Agent | '') => void; close:() => void;
}) {
  const {t} = appearance;
  const ref = useRef<HTMLDialogElement>(null);
  const [value, setValue] = useState(initial);
  useEffect(() => {ref.current?.showModal();}, []);
  return <dialog ref={ref} className="project-editor project-setup" aria-labelledby="settings-title" onClose={close}
    onClick={e => e.stopPropagation()} onKeyDown={e => e.stopPropagation()}>
    <form onSubmit={e => {e.preventDefault(); save(value); ref.current?.close();}}>
      <h1 id="settings-title">{name}</h1>
      <AgentChoices value={value} onChange={setValue} t={t}/>
      <footer><button type="button" onClick={() => ref.current?.close()}>{t('cancelEdit')}</button><button>{t('saveAgent')}</button></footer>
    </form>
  </dialog>;
}
