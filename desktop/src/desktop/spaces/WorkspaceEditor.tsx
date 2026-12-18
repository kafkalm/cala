import React, { useState } from 'react';
import { X } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import { defaultSpaceIcon, workspaceApi as host, workspaceError, type Space } from '../../api/workspace';
import { Modal } from '../../ui/Modal';
import { SubmitButton } from '../../ui/SubmitButton';
import { EmojiPicker } from '../../shared/projects/EmojiPicker';

type Props = {
  appearance: Appearance;
  close: () => void;
  openSpace: (space: Space) => void;
};

export function WorkspaceEditor({ appearance, close, openSpace }: Props) {
  const { t } = appearance;
  const title = t('newSpace');
  const [input, setInput] = useState(''),
    [busy, setBusy] = useState(false),
    [error, setError] = useState('');
  const [icon, setIcon] = useState(defaultSpaceIcon);
  async function submit(e: React.FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const name = input.trim();
    if (busy || !name) return;
    setBusy(true);
    setError('');
    try {
      openSpace(await host<Space>('createSpace', { name, icon }));
      close();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <Modal
      className="project-editor project-sheet space-editor"
      onClose={() => {
        if (!busy) close();
      }}
      aria-labelledby="space-editor"
    >
      <form onSubmit={submit}>
        <header className="project-sheet-heading">
          <h1 id="space-editor">{title}</h1>
          <button
            type="button"
            className="sheet-dismiss"
            aria-label={t('dismissProject')}
            disabled={busy}
            onClick={() => close()}
          >
            <X size={16} />
          </button>
        </header>
        <div className="project-fields">
          <div className="editor-row">
            <EmojiPicker
              value={icon}
              onChange={setIcon}
              locale={appearance.locale}
              t={t}
              label={t('chooseIcon', { name: input || title })}
            />
            <input
              required
              readOnly={busy}
              aria-label={t('spaceName')}
              placeholder={t('spaceName')}
              value={input}
              onChange={(e) => {setInput(e.target.value);setError('')}}
            />
          </div>
        </div>
        <footer>
          {error && <p role="alert">{error}</p>}
          <button type="button" disabled={busy} onClick={() => close()}>
            {t('cancelEdit')}
          </button>
          <SubmitButton busy={busy} disabled={!input.trim()}>
            {t('createSpaceItem')}
          </SubmitButton>
        </footer>
      </form>
    </Modal>
  );
}
