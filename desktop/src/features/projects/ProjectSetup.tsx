import {AgentPicker,useInstalledAgents,type AgentSelection} from '../topics/AgentPicker';
import {workspaceApi,workspaceError} from '../../api/workspace';
import {Modal} from '../../ui/Modal';
import {SubmitButton} from '../../ui/SubmitButton';
import React, {useRef, useState} from 'react';
import {FolderOpen, LoaderCircle, X} from 'lucide-react';
import type {Appearance} from '../../useAppearance';
import {EmojiPicker} from './EmojiPicker';
import type {NamedProject} from './project';

type DirectoryChoice = {name:string; path?:string};
declare global {
  interface Window {
    calaWorkspace?: {pickExtension:(kind:'zip'|'directory')=>Promise<string|null>;pickDirectory:() => Promise<DirectoryChoice | null>};
    showDirectoryPicker?: () => Promise<FileSystemDirectoryHandle>;
  }
}

export function ProjectSetup({appearance, onCreate, close}: {
  appearance: Appearance; onCreate: (project: NamedProject) => void | Promise<void>; close: () => void;
}) {
  const {t, locale} = appearance;
  const directoryRow = useRef<HTMLDivElement>(null);
  const [error,setError]=useState('');
  const [saving,setSaving]=useState(false);
  const [name, setName] = useState('');
  const [selection,setSelection]=useState<AgentSelection>({agent:'codex'});
  const installed=useInstalledAgents(workspaceApi,'');
  React.useEffect(()=>{
    const ids=installed.ids;
    if(ids?.length&&!ids.includes(selection.agent))setSelection({agent:ids[0]});
  },[installed.ids,selection.agent]);
  const [icon, setIcon] = useState('📁');
  const [choosing,setChoosing]=useState(false);
  const [directory, setDirectory] = useState<DirectoryChoice | null>(null);
  const title = name.trim() || directory?.name || '';
  const pathError=directory&&error.includes('workdir must be absolute')?t('enterAnAbsolutePath')
    :directory&&/workdir must be a directory|No such file or directory/.test(error)?t('useExistingDirectory'):'';
  function changeDirectory(choice:DirectoryChoice|null){
    setDirectory(choice);
    if(pathError)setError('');
  }
  function focusDirectory(){
    directoryRow.current?.querySelector<HTMLElement>('input,button')?.focus();
  }
  React.useLayoutEffect(()=>{if(pathError)focusDirectory()},[pathError]);
  async function chooseDirectory() {
    if (choosing || !window.calaWorkspace) return;
    setChoosing(true);
    setError('');
    try {
      const choice = await window.calaWorkspace.pickDirectory();
      if (choice) changeDirectory(choice);
    } catch (error) {
      setError(workspaceError(error));
    } finally {
      setChoosing(false);
    }
  }
  return <Modal className="project-editor project-setup project-sheet" aria-labelledby="project-title"
    onClose={()=>{if(!saving)close()}} onClick={e => e.stopPropagation()} >
    <form aria-labelledby="project-title" onSubmit={async e => {
      e.preventDefault();
      if (!title || saving || choosing) return;
      setSaving(true);setError('');
      try { await onCreate({id:crypto.randomUUID(), name:title, icon, workdir:directory?.path ?? null,
         default_agent:selection.agent,default_provider_id:selection.provider_id,default_model:selection.model});
      close();
      } catch(e){setError(workspaceError(e));} finally {setSaving(false);}
    }}>
      <header className="project-sheet-heading">
        <h1 id="project-title">{t('newProject')}</h1>
        <button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} disabled={saving} onClick={() => close()}><X size={16}/></button>
      </header>
      <section className="project-fields" inert={saving}>
        <label htmlFor="new-project-name">{t('projectName')}</label>
        <div className="editor-row">
        <EmojiPicker value={icon} onChange={setIcon} locale={locale} t={t} label={t('chooseIcon',{name:title || t('newProject')})}/>
        <input id="new-project-name" maxLength={48} placeholder={directory?.name} value={name} onChange={e => setName(e.target.value)}/></div>
        <div className="directory-label">{t('workspaceLocation')}
          {pathError&&<span role="alert" id="project-path-error">{pathError}</span>}
        </div>
        <div className="directory-row" ref={directoryRow}>
          <FolderOpen size={17} aria-hidden="true"/>
          {window.calaWorkspace?<><span className="truncate" title={directory?.path ?? directory?.name}>{directory?.path ?? directory?.name ?? t('managedFolder')}</span>
            <button type="button" className="directory-change" aria-busy={choosing} aria-disabled={choosing} onClick={chooseDirectory}>
              <span>{t('changeFolder')}</span>{choosing&&<LoaderCircle aria-hidden="true" size={16} className="spin"/>}
            </button></>
            :<input aria-label={t('workspaceLocation')} placeholder={t('managedFolder')} value={directory?.path||''}
              aria-invalid={!!pathError} aria-describedby={pathError?'project-path-error':undefined}
              onChange={e=>{
                const path=e.target.value;
                changeDirectory(path?{name:path.split(/[/\\]/).filter(Boolean).at(-1)||'',path}:null);
              }}/>}
          {directory && <button type="button" className="directory-reset" disabled={choosing} title={t('useDefaultFolder')} aria-label={t('useDefaultFolder')}
            onClick={()=>{changeDirectory(null);focusDirectory()}}><X size={14}/></button>}
        </div>
        <div className="topic-execution"><AgentPicker value={selection} onChange={setSelection} api={workspaceApi} installed={installed} label={t('defaultAgent')} disabled={saving}/></div>
        {error&&!pathError&&<p role="alert">{error}</p>}
      </section>
      <footer><button type="button" disabled={saving} onClick={() => close()}>{t('cancelEdit')}</button>
        <SubmitButton busy={saving} disabled={!title||choosing}>{t('createProject')}</SubmitButton></footer>
    </form>
  </Modal>;
}
