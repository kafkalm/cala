import { newId } from '../../ui/newId';
import {X} from 'lucide-react';
import {Modal} from '../../ui/Modal';
import { useState } from 'react';
import type { Appearance } from '../../useAppearance';

import {EmojiPicker} from '../../shared/projects/EmojiPicker';

export interface Group { id: string; name: string; icon: string }
interface ProjectStyle { group: string; icon: string }
interface Organization { groups: Group[]; styles: Record<string, ProjectStyle> }
const baseKey = 'cala.project-organization.v1';
const empty: Organization = { groups: [], styles: {} };


export function useProjectOrganization(spaceId?:string) {
  const key = spaceId && spaceId!=='personal' ? baseKey+'.'+spaceId : baseKey;
  const [organization, setOrganization] = useState<Organization>(() => {
    try {
      const stored = JSON.parse(localStorage.getItem(key) ?? 'null');
      if (Array.isArray(stored?.groups) && stored.styles && typeof stored.styles === 'object') return stored;
    } catch { /* Storage may be unavailable. */ }
    return empty;
  });
  function save(next: Organization) {
    setOrganization(next);
    try { localStorage.setItem(key, JSON.stringify(next)); } catch { /* Use session state. */ }
  }
  return {organization, save};
}

export function CreateNavigationDialog({kind = 'group', appearance, onCreate, close}: {
  kind?: 'group' | 'project'; appearance: Appearance; onCreate: (group: Group) => void; close: () => void;
}) {
  const {t, locale} = appearance;
  const title = t(kind === 'project' ? 'newProject' : 'newProjectGroup');
  const nameLabel = t(kind === 'project' ? 'projectName' : 'groupName');
  const [name, setName] = useState('');
  const [icon, setIcon] = useState('📁');
  return <Modal className="project-editor project-sheet" aria-labelledby="group-editor-title" onClose={close}
    onClick={e => e.stopPropagation()} >
    <form onSubmit={e => {
      e.preventDefault();
      if (!name.trim()) return;
      onCreate({id:newId(), name:name.trim(), icon});
      close();
    }}>
      <header className="project-sheet-heading"><h1 id="group-editor-title">{title}</h1><button type="button" className="sheet-dismiss" aria-label={t('dismissProject')} onClick={close}><X size={16}/></button></header><div className="project-fields">
      <div className="editor-row">
        <EmojiPicker value={icon} label={t('chooseIcon', {name:name || title})}
          onChange={setIcon} locale={locale} t={t} />
        <input name="group-name" required maxLength={48} aria-label={nameLabel} placeholder={nameLabel}
          value={name} onChange={e => setName(e.target.value)} />
      </div>
      </div><footer><button type="button" onClick={() => close()}>{t('cancelEdit')}</button>
        <button className="settings-primary" type="submit" disabled={!name.trim()}>{t(kind === 'project' ? 'createProject' : 'createGroup')}</button></footer>
    </form>
  </Modal>;
}
