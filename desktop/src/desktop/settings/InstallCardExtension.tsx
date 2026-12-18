import { filePicker } from '../../api/host';
import { useState, useId, useRef } from 'react';
import { Tabs } from '@base-ui/react/tabs';
import { FileArchive, FolderOpen, LoaderCircle, Monitor, Plus, Puzzle, X } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceError } from '../../api/workspace';
import { Modal } from '../../ui/Modal';

import type { ExtensionSetting } from '../../shared/topics/cardExtensionModel';
import { ExtensionPreview } from '../../shared/projects/ExtensionPreview';
import type { ExtensionInstallProps } from '../../shared/projects/CardExtensionSettings';

type Source = 'github' | 'zip' | 'directory';
type Candidate = ExtensionSetting & { ticket: string };
function installError(e: unknown) {
  const message = workspaceError(e);
  switch (message) {
    case 'Expected owner/repository':
      return t('extensionRepo');
    case 'Extension already installed':
      return t('extensionDuplicate');
    case 'Missing extension.json':
    case 'Invalid extension.json':
    case 'Invalid card extension':
    case 'Invalid extension ID':
      return t('extensionBadManifest');
    case 'Preview expired':
    case 'Extension changed since preview':
      return t('extensionRecheck');
    default:
      return message;
  }
}
export function InstallCardExtension({ disabled, installed, ...props }: ExtensionInstallProps) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="extension-add" disabled={disabled} onClick={() => setOpen(true)}>
        <Plus size={15} />
        {t('extensionInstall')}
      </button>
      {open && (
        <InstallDialog
          {...props}
          close={() => setOpen(false)}
          installed={(entry) => {
            installed(entry);
            setOpen(false);
          }}
        />
      )}
    </>
  );
}

function InstallDialog({
  project,
  api,
  close,
  installed,
}: Omit<ExtensionInstallProps, 'disabled'> & { close: () => void }) {
  const id = useId();
  const [source, setSource] = useState<Source>('github');
  const [repo, setRepo] = useState(''),
    [path, setPath] = useState('');
  const [info, setInfo] = useState<Candidate>();
  const [busy, setBusy] = useState<'inspect' | 'install'>();
  const [error, setError] = useState('');
  const revision = useRef(0);
  function reset() {
    revision.current++;
    setInfo(undefined);
    setBusy(undefined);
    setError('');
  }
  async function inspect(value: string) {
    const request = ++revision.current;
    setBusy('inspect');
    setError('');
    setInfo(undefined);
    try {
      const result = await api<Candidate>('inspectCardExtension', { kind: source, value });
      if (request === revision.current) setInfo(result);
    } catch (e) {
      if (request === revision.current) setError(installError(e));
    } finally {
      if (request === revision.current) setBusy(undefined);
    }
  }
  async function choose() {
    if (source === 'github') return;
    try {
      const selected = await filePicker!.pickExtension(source);
      if (selected) {
        setPath(selected);
        await inspect(selected);
      }
    } catch (e) {
      setError(installError(e));
    }
  }
  async function submit() {
    if (busy) return;
    if (!info) return inspect(source === 'github' ? repo.trim() : path);
    setBusy('install');
    setError('');
    try {
      installed(await api<ExtensionSetting>('installCardExtension', { ticket: info.ticket }));
    } catch (e) {
      setError(installError(e));
      setInfo(undefined);
      setBusy(undefined);
    }
  }
  const installing = busy === 'install';
  const preview = source === 'github' ? repo.trim() : path;
  const Picker = source === 'zip' ? FileArchive : FolderOpen;
  const labels = { github: 'GitHub', zip: t('extensionZip'), directory: t('extensionDirectory') };
  const fields: Record<string, string> = {
    git: 'Git',
    timing: t('cardElapsed'),
    usage: t('tokenUsage'),
    status: t('extensionStatus'),
    topic_id: 'Topic ID',
  };
  return (
    <Modal
      className="extension-install"
      aria-labelledby={id}
      onClose={() => {
        if (!installing) close();
      }}
    >
      <header>
        <h2 id={id}>{t('extensionInstall')}</h2>
        <button type="button" disabled={installing} onClick={close} aria-label={t('dismiss')}>
          <X size={18} />
        </button>
      </header>
      <Tabs.Root
        value={source}
        onValueChange={(kind) => {
          reset();
          setPath('');
          setSource(kind as Source);
        }}
      >
        <Tabs.List aria-label={t('extensionInstall')}>
          {Object.entries(labels).map(([key, name]) => (
            <Tabs.Tab key={key} value={key} disabled={installing}>
              {name}
            </Tabs.Tab>
          ))}
        </Tabs.List>
      </Tabs.Root>
      {source === 'github' ? (
        <input
          type="text"
          value={repo}
          aria-label={labels.github}
          placeholder={t('extensionRepo')}
          autoCapitalize="off"
          spellCheck={false}
          disabled={installing}
          onChange={(e) => {
            reset();
            setRepo(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              if (!info && preview) void submit();
            }
          }}
        />
      ) : (
        <button type="button" className="extension-file" onClick={choose} disabled={!!busy} title={path}>
          <Picker size={17} />
          <span>{path.split(/[\\/]/).pop() || labels[source]}</span>
        </button>
      )}
      {info && (
        <>
          <div className="extension-package">
            <Puzzle size={22} />
            <div>
              <strong>{info.name}</strong>
              <small>{info.author || info.id}</small>
            </div>
            {info.version && <span>{info.version}</span>}
          </div>
          <ExtensionPreview project={project} rows={[info]} single />
          <dl>
            <dt>{t('extensionFields')}</dt>
            <dd>
              {info.input === 'source'
                ? info.origins?.join(', ')
                : info.fields?.map((f) => fields[f]).join(', ') || '—'}
            </dd>
            <dt>{t('extensionRuns')}</dt>
            <dd>
              <Monitor size={15} />
              {t('thisMac')}
            </dd>
          </dl>
        </>
      )}
      {error && <div role="alert">{error}</div>}
      <footer>
        <button type="button" disabled={installing} onClick={close}>
          {t('cancelEdit')}
        </button>
        <button type="button" disabled={!preview || !!busy} onClick={submit}>
          {busy && <LoaderCircle size={15} className="spin" />}
          {installing ? t('installing') : info ? t('install') : t('preview')}
        </button>
      </footer>
    </Modal>
  );
}
