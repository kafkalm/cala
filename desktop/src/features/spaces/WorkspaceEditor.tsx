import React, { useRef, useState } from 'react';
import { X } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import { workspaceApi as host } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { newId } from '../../ui/newId';
import type { SessionTask } from '../session/transcript';
import { CreationAttachments, useCreationAttachments } from '../topics/CreationAttachments';
import { Modal } from '../../ui/Modal';
import { AgentPicker, type AgentSelection } from '../topics/AgentPicker';
import { EmojiPicker } from '../projects/EmojiPicker';

type Props = {
  appearance: Appearance;
  editor: 'space' | 'task';
  executionHost: string;
  topic: string;
  initialAgent: AgentSelection;
  close: () => void;
  openSpace: (id: string) => Promise<void>;
  openTask: (created: SessionTask) => void;
};

export function WorkspaceEditor({
  appearance,
  editor,
  executionHost,
  topic,
  initialAgent,
  close,
  openSpace,
  openTask,
}: Props) {
  const { t } = appearance;
  const title = t(editor === 'space' ? 'newSpace' : 'addTask');
  const [input, setInput] = useState(''),
    [busy, setBusy] = useState(false),
    [error, setError] = useState('');
  const [taskAgent, setTaskAgent] = useState(initialAgent);
  const [icon, setIcon] = useState('🏝️');
  const creationAttachments = useCreationAttachments(host, executionHost);
  const [creatingStage, setCreatingStage] = useState('');
  const taskSubmission = useRef<{ body: string; key: string }>(null);
  async function submit(e: React.FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (busy) return;
    const name = input.trim();
    setBusy(true);
    setError('');
    try {
      if (editor === 'space') {
        const created = await host<{ id: string }>('createSpace', { name, icon });
        await openSpace(created.id);
      } else if (editor === 'task') {
        setCreatingStage(creationAttachments.files.length ? 'upload' : 'create');
        const attachments = await creationAttachments.upload();
        setCreatingStage('create');
        const payload = {
          attachments,
          hostId: executionHost,
          topic_id: workspaceRef(topic).id,
          title: Array.from(name.split('\n')[0]).slice(0, 64).join(''),
          prompt: name,
          ...taskAgent,
        };
        const body = JSON.stringify(payload);
        if (taskSubmission.current?.body !== body) taskSubmission.current = { body, key: newId() };
        const created = await host<SessionTask>('task', {
          ...payload,
          idempotencyKey: taskSubmission.current.key,
        });
        openTask(created);
      }
      close();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setCreatingStage('');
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
          {editor === 'space' ? (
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
                disabled={busy}
                aria-label={t('spaceName')}
                placeholder={t('spaceName')}
                value={input}
                onChange={(e) => setInput(e.target.value)}
              />
            </div>
          ) : (
            <>
              <textarea
                className="topic-intent"
                aria-label={t('taskPrompt')}
                placeholder={t('taskPrompt')}
                required
                autoFocus
                disabled={busy}
                value={input}
                onChange={(e) => setInput(e.target.value)}
              />
              <CreationAttachments
                files={creationAttachments.files}
                onChange={creationAttachments.setFiles}
                zh={appearance.locale === 'zh-CN'}
                disabled={busy}
              />
              <div className="topic-execution">
                <AgentPicker
                  value={taskAgent}
                  onChange={setTaskAgent}
                  api={host}
                  hostId={executionHost}
                  locale={appearance.locale}
                  disabled={busy}
                />
              </div>
            </>
          )}
          {error && <p role="alert">{error}</p>}
        </div>
        <footer>
          <button type="button" disabled={busy} onClick={() => close()}>
            {t('cancelEdit')}
          </button>
          <button className="settings-primary" disabled={busy || !input.trim()}>
            {busy
              ? creatingStage === 'upload'
                ? appearance.locale === 'zh-CN'
                  ? '上传附件…'
                  : 'Uploading…'
                : appearance.locale === 'zh-CN'
                  ? '创建中…'
                  : 'Creating…'
              : t('createSpaceItem')}
          </button>
        </footer>
      </form>
    </Modal>
  );
}
