import { newId } from '../../ui/newId';
import { ToggleGroup } from '@base-ui/react/toggle-group';
import { Toggle } from '@base-ui/react/toggle';
import { AgentPicker, useInstalledAgents, type AgentSelection } from '../../shared/topics/AgentPicker';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { Modal } from '../../ui/Modal';
import { SubmitButton } from '../../ui/SubmitButton';
import React, { useRef, useState } from 'react';
import { FolderOpen, X } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import { EmojiPicker } from '../../shared/projects/EmojiPicker';
import type { NewProject } from '../../shared/projects/project';

export function ProjectSetup({
  appearance,
  onCreate,
  close,
}: {
  appearance: Appearance;
  onCreate: (project: NewProject) => void | Promise<void>;
  close: () => void;
}) {
  const { t, locale } = appearance;
  const directoryInput = useRef<HTMLInputElement>(null);
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const [name, setName] = useState('');
  const [selection, setSelection] = useState<AgentSelection>({ agent: 'codex' });
  const installed = useInstalledAgents(workspaceApi, '');
  React.useEffect(() => {
    const ids = installed.ids;
    if (ids?.length && !ids.includes(selection.agent)) setSelection({ agent: ids[0] });
  }, [installed.ids, selection.agent]);
  const [icon, setIcon] = useState('📁');
  const [directory, setDirectory] = useState('');
  const [clone, setClone] = useState(false);
  const [cloneName, setCloneName] = useState<string>();
  const [url, setUrl] = useState('');
  const [cloneParent, setCloneParent] = useState('');
  const repository =
    url
      .trim()
      .replace(/\/+$/, '')
      .split(/[/:]/)
      .at(-1)
      ?.replace(/\.git$/, '') || '';
  const projectName = clone ? (cloneName ?? repository.slice(0, 48)) : name;
  const directoryName = directory.split(/[/\\]/).filter(Boolean).at(-1);
  const title = projectName.trim() || (clone ? '' : directoryName || '');
  const folder = clone ? cloneParent : directory;
  const separator = folder.includes('\\') ? '\\' : '/';
  const workdir = clone && folder
    ? folder.replace(/[/\\]+$/, '') + separator + repository
    : folder || null;
  const location = t(clone ? 'parentFolder' : 'workspaceLocation');
  const canCreate = title && (!clone || (repository && !['.', '..'].includes(repository)));

  const pathError = error.includes('Clone destination already exists')
    ? t('cloneExists')
    : folder && error.includes('workdir must be absolute')
      ? t('enterAnAbsolutePath')
      : folder && /workdir must be a directory|No such file or directory/.test(error)
        ? t('useExistingDirectory')
        : '';
  function changeDirectory(path: string) {
    if (clone) setCloneParent(path);
    else setDirectory(path);
    setError('');
  }
  React.useLayoutEffect(() => {
    if (pathError) directoryInput.current?.focus();
  }, [pathError]);
  return (
    <Modal
      className="project-editor project-setup project-sheet"
      aria-labelledby="project-title"
      onClose={() => {
        if (!saving) close();
      }}
      onClick={(e) => e.stopPropagation()}
    >
      <form
        aria-labelledby="project-title"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!canCreate || saving) return;
          setSaving(true);
          setError('');
          try {
            await onCreate({
              id: newId(),
              name: title,
              icon,
              workdir,
              clone_url: clone ? url.trim() : undefined,
              default_agent: selection.agent,
              default_provider_id: selection.provider_id,
              default_model: selection.model,
              default_reasoning_effort: selection.reasoning_effort,
              default_service_tier: selection.service_tier,
            });
            close();
          } catch (e) {
            const message = workspaceError(e);
            setError(
              message.includes('Invalid Git repository URL')
                ? t('invalidRepository')
                : message.includes('Git is not installed')
                  ? t('missingGit')
                  : message.includes('Git clone stalled')
                    ? t('cloneTimedOut')
                    : message,
            );
          } finally {
            setSaving(false);
          }
        }}
      >
        <header className="project-sheet-heading">
          <h1 id="project-title">{t('newProject')}</h1>
          <button
            type="button"
            className="sheet-dismiss"
            aria-label={t('dismissProject')}
            disabled={saving}
            onClick={() => close()}
          >
            <X size={16} />
          </button>
        </header>
        <section className="project-fields" inert={saving}>
          <ToggleGroup
            className="project-source"
            value={[clone ? 'clone' : 'local']}
            aria-label={t('newProject')}
            onValueChange={(values) => {
              if (!values.length) return;
              setClone(values[0] === 'clone');
              setError('');
            }}
          >
            <Toggle value="local">{t('extensionDirectory')}</Toggle>
            <Toggle value="clone">{t('cloneFromUrl')}</Toggle>
          </ToggleGroup>
          {clone && (
            <>
              <label htmlFor="project-url">{t('repoUrl')}</label>
              <div className="editor-row project-url">
                <input
                  id="project-url"
                  autoFocus
                  required
                  autoComplete="off"
                  spellCheck={false}
                  placeholder="https://github.com/owner/repo.git"
                  value={url}
                  onChange={(e) => {
                    setUrl(e.target.value);
                    if (cloneName === '') setCloneName(undefined);
                    setError('');
                  }}
                />
              </div>
            </>
          )}
          <label htmlFor="new-project-name">{t('projectName')}</label>
          <div className="editor-row">
            <EmojiPicker
              value={icon}
              onChange={setIcon}
              locale={locale}
              t={t}
              label={t('chooseIcon', { name: title || t('newProject') })}
            />
            <input
              id="new-project-name"
              maxLength={48}
              placeholder={clone ? undefined : directoryName}
              value={projectName}
              onChange={(e) => (clone ? setCloneName(e.target.value) : setName(e.target.value))}
            />
          </div>
          <div className="directory-label">
            {location}
            {pathError && (
              <span role="alert" id="project-path-error">
                {pathError}
              </span>
            )}
          </div>
          <div className="directory-row">
            <FolderOpen size={17} aria-hidden="true" />
            <input
              ref={directoryInput}
              aria-label={location}
              placeholder={t('managedFolder')}
              value={folder}
              aria-invalid={!!pathError}
              aria-describedby={pathError ? 'project-path-error' : undefined}
              onChange={(e) => changeDirectory(e.target.value)}
            />
            {folder && (
              <button
                type="button"
                className="directory-reset"
                title={t('useDefaultFolder')}
                aria-label={t('useDefaultFolder')}
                onClick={() => {
                  changeDirectory('');
                  directoryInput.current?.focus();
                }}
              >
                <X size={14} />
              </button>
            )}
          </div>
          <div className="topic-execution">
            <AgentPicker
              value={selection}
              onChange={setSelection}
              api={workspaceApi}
              installed={installed}
              label={t('defaultAgent')}
              disabled={saving}
            />
          </div>
          {error && !pathError && <p role="alert">{error}</p>}
        </section>
        <footer>
          <button type="button" disabled={saving} onClick={() => close()}>
            {t('cancelEdit')}
          </button>
          <SubmitButton
            busy={saving}
            progress={clone ? t('cloning') : undefined}
            disabled={!canCreate}
          >
            {t(clone ? 'cloneProject' : 'createProject')}
          </SubmitButton>
        </footer>
      </form>
    </Modal>
  );
}
