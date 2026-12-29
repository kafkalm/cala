import {replyAction,replyChange} from '../session/replyReview';
import React, {useCallback, useState} from 'react';
import {Menu} from '@base-ui/react/menu';
import {Diamond, GitFork, Trash2, ArrowRight, ArrowUpFromLine, FileDiff, GitCommitHorizontal, GitMerge, LoaderCircle, X} from 'lucide-react';
import {workspaceError, type WorkspaceApi} from '../../api/workspace';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {uiText as t} from '../../i18n';
import {Modal} from '../../ui/Modal';
import {SessionChanges} from '../session/SessionChanges';
import {DiffView} from '../session/SessionContent';
import type {FilePatch} from '../session/transcript';
import type {TopicGit} from '../spaces/boardModel';
import type {ExecutionTask} from './TopicExecutionCard';

export type GitSelection = {anchor: HTMLElement; id: string; whole: boolean};

export function GitChanges({api, id, topic, close}: {api: WorkspaceApi; id: string; topic: boolean; close: () => void}) {
  const label = t(topic ? 'gitViewChanges' : 'gitViewWorkspaceChanges');
  const [path, select] = useState('');
  const [patch, setPatch] = useState<FilePatch>();
  const [error, setError] = useState('');
  const read = useCallback<WorkspaceApi>((op, args) =>
    api(topic ? 'topicChanges' : op, {...args as object, ...workspaceRef(id)}), [api, id, topic]);
  React.useEffect(() => {
    if (!path) return;
    setError('');
    let active = true;
    read<FilePatch>('sessionChanges', {path}).then(file => {
      if (active) setPatch(file);
    }, e => { if (active) setError(workspaceError(e)) });
    return () => { active = false };
  }, [read, path]);
  return <Modal className="project-editor project-sheet git-changes" aria-label={label} onClose={close}>
    <header className="project-sheet-heading">
      <h1>{label}</h1>
      <button className="sheet-dismiss" aria-label={t('close')} onClick={close}><X size={16}/></button>
    </header>
    <SessionChanges api={read} taskId={id} visible revision="" selected={path}
      rowHeight={40} open={select}/>
    {error ? <p role="alert">{error}</p> : path && (patch?.path === path
      ? <DiffView key={path} files={[patch]} full/> : <p role="status">{t('loading')}</p>)}
  </Modal>;
}

type DeletePreview = {
  revision: string;
  sessions: {id: string; title: string; fork: boolean; schedule_count: number; blocked: string | null}[];
};

export function GitActions({deleteScope,onFork,session,selection, name, git, running, api, refresh, close, enabled}: {
  deleteScope: false | 'single' | 'tree'; onFork?:()=>void; session: ExecutionTask; selection: GitSelection; name: string; git?: TopicGit|null; running: number; api: WorkspaceApi;
  refresh: () => Promise<void>; close: () => void; enabled: boolean;
}) {
  const {anchor, whole} = selection;
  const isolated = session.race_state === 'candidate' || (session.fork_from && session.parent_task_id);
  const [dialog, setDialog] = useState<'changes' | 'preview' | 'delete'>();
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [preview, setPreview] = useState<DeletePreview>();
  async function previewDelete() {
    setDialog('preview');
    setPreview(undefined);
    setError('');
    try {
      const result = await api<DeletePreview>('previewSessionDelete', workspaceRef(session.id));
      if (!result.revision) throw Error(t('unsupportedOperation', {name: t('deleteSession')}));
      setPreview(result);
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setDialog('delete');
    }
  }
  const targets = preview?.sessions ?? [];
  const children = targets.slice(1);
  const blocked = targets.find(target => target.blocked);
  const schedules = preview ? targets.reduce((sum, target) => sum + target.schedule_count, 0) : session.schedule_count;
  const title = children.length ? t('trashSessions', {count: targets.length}) : t('deleteSession');
  const focusTarget = busy === 'delete'
    ? anchor.closest('.execution-card')?.querySelector<HTMLElement>('.execution-heading')
    : anchor;
  const branch = git?.target || t('gitDefaultBranch');
  const dirty = git?.state === 'dirty';
  const scope = t(whole ? 'gitTopicScope' : 'gitSessionScope');
  const change = !whole && replyChange(session);
  async function perform(action: string, write: () => Promise<unknown>) {
    if (busy) return;
    setBusy(action);
    setError('');
    try {
      await write();
    } catch (e) {
      setError(workspaceError(e));
      setBusy('');
      return;
    }
    close();
    await refresh();
  }
  if (dialog === 'changes') return <GitChanges api={api} topic={whole} id={whole ? session.topic_id : session.id} close={close}/>;
  if (dialog === 'delete' || dialog === 'preview') return <Modal className="project-editor project-sheet session-delete-dialog"
    aria-label={title + ' · ' + name} finalFocus={() => focusTarget ?? anchor} onClose={() => { if (!busy) close() }}>
    <header className="project-sheet-heading"><h1>{title}</h1></header>
    <div className="project-fields">
      <p>{name}</p>
      {dialog === 'preview' && <small role="status">{t('loading')}</small>}
      {!!children.length && <ul aria-label={t('subSessions')}>
        {children.map(child => <li key={child.id}>{child.fork && <b>{t('forkSession')} · </b>}{child.title}</li>)}
      </ul>}
      {!!schedules && <small>{t('botSchedules')} · {schedules}</small>}
      {blocked && <p role="alert">{blocked.title} · {blocked.blocked}</p>}
      {error && <p role="alert">{error}</p>}
    </div>
    <footer>
      <button type="button" disabled={!!busy} onClick={close}>{t('cancelEdit')}</button>
      {error || blocked ? <button type="button" onClick={previewDelete}>{t('retry')}</button> :
        <button type="button" className="settings-button settings-destructive" disabled={!!busy || !deleteScope || dialog === 'preview'}
          onClick={() => void perform('delete', () => api('deleteSession', {
            ...workspaceRef(session.id), expected: children.length ? preview?.revision : undefined,
          }))}>
          {busy && <LoaderCircle className="spin" size={15}/>}
          {t('confirmDelete')}
        </button>}
    </footer>
  </Modal>;
  function command(Icon: typeof GitMerge, label: string, merge = false) {
    return <Menu.Item nativeButton render={<button type="button"/>} closeOnClick={false}
      disabled={!!busy || !enabled} onClick={() => void perform(label, () => api('reply', {
        ...workspaceRef(session.id), topic: workspaceRef(session.topic_id).id,
        expected_idle: true, prompt: [scope, label, whole && merge && t('gitTopicIntegration')].filter(Boolean).join('\n'),
      }))}>
      {busy === label ? <LoaderCircle className="spin" size={15}/> : <Icon size={15}/>}
      {label}
    </Menu.Item>;
  }
  return <Menu.Root open onOpenChange={open => { if (!open && !busy) close() }}>
    <Menu.Portal container={document.querySelector('.workspace-app')}>
      <Menu.Positioner className="base-positioner" anchor={anchor} align={whole?'start':'end'} sideOffset={5} collisionPadding={8}>
        <Menu.Popup className="agent-picker-menu base-popup git-actions" finalFocus={() => focusTarget ?? anchor}>
          <div className="git-scope" title={name}>
            <b>{t(whole?'gitWholeTopic':'gitThisSession')}</b>
            {whole && <ArrowRight size={12}/>}<span>{name}</span>
          </div>
          {change && <Menu.Item nativeButton render={<button type="button"/>} closeOnClick={false}
            disabled={!!busy} onClick={() => void perform('reminder', () => api('replyReview', {...workspaceRef(session.id), ...change}))}>
            {busy === 'reminder' ? <LoaderCircle className="spin" size={15}/> : <Diamond size={15}/>}
            {t(replyAction(session,!!change.dismissed))}
          </Menu.Item>}
          {!whole&&<Menu.Item nativeButton render={<button type="button"/>} disabled={!!busy || !onFork} onClick={onFork}><GitFork size={15}/>{t('forkSession')}</Menu.Item>}
          {whole && running > 0 && <p role="status">{t('gitRunning',{count:running})}</p>}
          {(whole || isolated) && <Menu.Item nativeButton render={<button type="button"/>} closeOnClick={false}
            disabled={!!busy} onClick={() => setDialog('changes')}><FileDiff size={15}/>{t(whole ? 'gitViewChanges' : 'gitViewWorkspaceChanges')}</Menu.Item>}
          {git && git.state !== 'merged' && <>
            <Menu.Separator/>
            {dirty && command(GitCommitHorizontal,t('gitCommit'))}
            {!git.local && command(ArrowUpFromLine,t(dirty?'gitCommitBranch':'gitPushBranch'))}
            {command(GitMerge,t(git.local?'gitMergeLocal':dirty?'gitCommitTarget':'gitPushTarget',{branch}), true)}
          </>}
          {deleteScope && <>
            <Menu.Separator/>
            <Menu.Item nativeButton render={<button type="button"/>} className="session-delete" closeOnClick={false}
              aria-haspopup="dialog" disabled={!!busy} onClick={() => {
                setError('');
                if (deleteScope === 'tree') void previewDelete();
                else setDialog('delete');
              }}>
              <Trash2 size={15}/>{t('deleteSession')}
            </Menu.Item>
          </>}
          {error && <p role="alert">{error}</p>}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}
