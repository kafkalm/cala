import React, { useMemo, useRef, useState } from 'react';
import { Check, CheckCircle2, Circle, CircleDashed, Diamond, Plus, Search, X } from 'lucide-react';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { currentLocale, uiText } from '../../i18n';
import { Modal } from '../../ui/Modal';
import { useSelectionMotion } from '../../ui/useSelectionMotion';
import { boardTaskStatus, isUnread } from '../../shared/spaces/boardModel';
import type { RelatedSessions } from '../../shared/session/SessionDelegations';
import { directoryRows } from '../../shared/topics/SessionDirectory';
import type { ExecutionTask } from '../../shared/topics/TopicExecutionCard';
import { raceBoard } from '../../shared/topics/raceBoard';
import type { Race } from '../../shared/topics/raceDraft';

type Props = {
  topic: { id: string; title: string; entry_task_id?: string | null; races?: Race[] };
  activeTaskId: string;
  related: RelatedSessions;
  trigger: React.RefObject<HTMLButtonElement | null>;
  close: () => void;
};

export function MobileTopicSessions({ topic, activeTaskId, related, trigger, close }: Props) {
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<'all' | 'attention' | 'working'>('all');
  const inputRef = useRef<HTMLInputElement>(null);
  const tabsRef = useSelectionMotion<HTMLDivElement>(filter, '[aria-pressed=true]');
  const tasks = related.tasks as ExecutionTask[];
  const rounds = useMemo(
    () => (topic.races?.length ? raceBoard(tasks, topic.races) : undefined),
    [tasks, topic.races],
  );
  const races = rounds ? [...rounds.current, ...rounds.history] : [];
  const locale = currentLocale();
  const rows = useMemo(() => directoryRows(topic, tasks, races), [topic, tasks, races, locale]);
  const showSearch = tasks.length > 6;
  const term = query.trim().toLocaleLowerCase();
  const matched = term ? rows.filter((row) => row.text.includes(term)) : rows;
  const results = filter === 'all' ? matched : matched.filter((row) => row.state === filter);

  return (
    <Modal className="mobile-topic-sheet" finalFocus={trigger} aria-label={topic.title} onClose={close}>
      <div className="mobile-topic-sheet-grabber" aria-hidden="true" />
      <header className="mobile-topic-sheet-head">
        <h2 title={topic.title}>{topic.title}</h2>
        <div className="mobile-topic-sheet-actions">
          {related.onAdd && (
            <button
              type="button"
              aria-label={uiText('addTask')}
              onClick={() => {
                close();
                related.onAdd?.();
              }}
            >
              <Plus size={19} />
            </button>
          )}
          <button type="button" aria-label={uiText('dismiss')} onClick={close}>
            <X size={19} />
          </button>
        </div>
      </header>

      {showSearch && (
        <div className="mobile-topic-sheet-search-wrap">
          <label className="mobile-topic-sheet-search">
            <Search size={16} aria-hidden="true" />
            <input
              ref={inputRef}
              value={query}
              aria-label={uiText('searchSessions')}
              placeholder={uiText('searchSessions')}
              onChange={(e) => setQuery(e.target.value)}
            />
            {query && (
              <button
                type="button"
                aria-label={uiText('clearSearch')}
                onClick={() => {
                  setQuery('');
                  inputRef.current?.focus();
                }}
              >
                <X size={15} />
              </button>
            )}
          </label>
          <div className="mobile-topic-sheet-tabs" ref={tabsRef}>
            {(
              [
                ['all', 'all'],
                ['attention', 'sessionsAttention'],
                ['working', 'sessionsWorking'],
              ] as const
            ).map(([key, labelKey]) => (
              <button
                key={key}
                type="button"
                aria-pressed={filter === key}
                onClick={() => setFilter(key)}
              >
                {uiText(labelKey)}{' '}
                <span>{key === 'all' ? matched.length : matched.filter((row) => row.state === key).length}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="mobile-topic-sheet-list" role="listbox" aria-label={uiText('allSessions')}>
        {results.map(({ task, name, context, agent, state }) => {
          const status = boardTaskStatus(task);
          const current = workspaceRef(task.id).id === activeTaskId;
          const unread = isUnread(task) && !current;
          const Icon =
            state === 'attention'
              ? Diamond
              : status === 'completed'
                ? CheckCircle2
                : status === 'running'
                  ? CircleDashed
                  : Circle;
          return (
            <button
              key={task.id}
              type="button"
              role="option"
              aria-selected={current}
              className="mobile-topic-sheet-row"
              data-state={state}
              data-current={current || undefined}
              data-unread={unread || undefined}
              onClick={() => {
                close();
                if (!current) related.openTask(task.id);
              }}
            >
              <Icon size={16} className="mobile-topic-row-icon" aria-hidden="true" />
              <span className="mobile-topic-row-copy">
                <strong>{name}</strong>
                <small>{context ? (context.includes(agent.name) ? context : agent.name + ' · ' + context) : agent.title}</small>
              </span>
              {current ? (
                <Check size={16} className="mobile-topic-row-check" aria-hidden="true" />
              ) : unread ? (
                <span className="mobile-topic-row-dot" role="img" aria-label={uiText('unread')} />
              ) : null}
            </button>
          );
        })}
        {!results.length && (
          <p className="mobile-topic-sheet-empty" role="status">
            {uiText('noResults')}
          </p>
        )}
      </div>
    </Modal>
  );
}
