import React, { useRef, useState } from 'react';
import { Folder, X } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import { defaultSpaceIcon, workspaceApi as host, workspaceError, type Space } from '../../api/workspace';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { newId } from '../../ui/newId';
import type { SessionTask } from '../session/transcript';
import { ComposerInput } from '../session/ComposerInput';
import { CreationAttachments } from '../topics/CreationAttachments';
import { uploadAttachments, type DraftAttachment } from '../../api/attachments';
import { Modal } from '../../ui/Modal';
import { SubmitButton } from '../../ui/SubmitButton';
import { AgentPicker, useAgentAccess, type AgentSelection } from '../topics/AgentPicker';
import { EmojiPicker } from '../projects/EmojiPicker';

type Props = {
  appearance: Appearance;
  editor: 'space' | 'task';
  executionHost: string;
  topic: string;
  destination?: { id: string; project: string; title: string };
  initialAgent: AgentSelection;
  close: () => void;
  openSpace: (space: Space) => void;
  openTask: (created: SessionTask) => void;
};

export function WorkspaceEditor({
  appearance,
  editor,
  executionHost,
  topic,
  destination,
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
  const composer = useRef<HTMLTextAreaElement>(null);
  const [taskAgent, setTaskAgent] = useState(initialAgent);
  const [icon, setIcon] = useState(defaultSpaceIcon);
  const options = useAgentAccess(host, executionHost, editor === 'task');
  const [files, setFiles] = useState<DraftAttachment[]>([]);
  const [uploading, setUploading] = useState(false);
  const missingAgent=editor==='task'&&options.installed.ids&&!options.installed.ids.includes(taskAgent.agent);
  const taskSubmission = useRef<{ body: string; key: string }>(null);
  async function submit(e: React.FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const name = input.trim();
    if (busy || !name || missingAgent) return;
    setBusy(true);
    setError('');
    try {
      if (editor === 'space') {
        const created = await host<Space>('createSpace', { name, icon });
        openSpace(created);
      } else if (editor === 'task') {
        setUploading(files.length > 0);
        const attachments = await uploadAttachments(host, executionHost, files);
        setUploading(false);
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
      setError(workspaceError(e));
    } finally {
      setBusy(false);
      setUploading(false);
    }
  }
  return (
    <Modal
      className="project-editor project-sheet space-editor"
      data-editor={editor}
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
                readOnly={busy}
                aria-label={t('spaceName')}
                placeholder={t('spaceName')}
                value={input}
                onChange={(e) => {setInput(e.target.value);setError('')}}
              />
            </div>
          ) : (
            <>
              {destination && <div className="task-destination" title={destination.project+' / '+destination.title}>
                <Folder size={15} aria-hidden="true"/>
                <span>{destination.project}</span>
                <span aria-hidden="true">/</span>
                <span>{destination.title}</span>
              </div>}
              <CreationAttachments
                files={files}
                onError={setError}
                onChange={next => {setFiles(next);setError('')}}
                disabled={busy}
              >
                {pasteImages => <ComposerInput
                  composer={composer} api={host} agent={taskAgent.agent}
                  project={{id:destination?.id??'',hostId:executionHost,providerId:taskAgent.provider_id}}
                  label={t('taskPrompt')} disabled={busy} draft={input} paste={pasteImages}
                  setDraft={text=>{setInput(text);setError('')}}
                />}
              </CreationAttachments>
              <div className="topic-execution">
                <AgentPicker
                  options={options}
                  value={taskAgent}
                  onChange={setTaskAgent}
                  api={host}
                  hostId={executionHost}
                  disabled={busy}
                />
              </div>
            </>
          )}
        </div>
        <footer>
          {error && <p role="alert">{error}</p>}
          <button type="button" disabled={busy} onClick={() => close()}>
            {t('cancelEdit')}
          </button>
          <SubmitButton busy={busy} disabled={!input.trim()||missingAgent}
            uploading={editor === 'task' ? uploading : undefined}>
            {t('createSpaceItem')}
          </SubmitButton>
        </footer>
      </form>
    </Modal>
  );
}
