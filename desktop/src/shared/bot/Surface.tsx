import React from 'react';
import { ArrowUpRight, CircleCheck, Check, ShieldQuestion } from 'lucide-react';
import type { PendingTask } from '../spaces/boardModel';
import { uiText } from '../../i18n';
import { SessionRequest, type SessionRequestData } from '../session/SessionRequest';
import { responseReceipt, type SessionReply } from '../session/transcript';
import { BotMarkdown } from './BotMarkdown';

export type BotTarget = {
  event?: number;
  projectId?: string;
  topicId?: string;
  taskId?: string;
  space?: string;
  requestId?: string;
};
type Component = {
  id: string;
  component: 'Row' | 'Column' | 'Text' | 'Button' | 'RequestForm';
  children?: string[];
  text?: string;
  variant?: string;
  label?: string;
  action?: { event: { name: 'answer' | 'reveal'; context: BotTarget & { questionId?: string } } };
};
type Surface = {
  surfaceId: string;
  catalogId: string;
  components: Component[];
  dataModel: { question?: SessionRequestData; submit?: string };
};
export type Entry = {
  owner?: string;
  id: string;
  seq: number;
  at: number;
  kind: string;
  text: string;
  flow?: string;
  state?: string;
  topic?: string;
  project?: string;
  task?: string;
  projectName?: string;
  topicTitle?: string;
  space?: string;
  pending: boolean;
  decision: boolean;
  unread: boolean;
  watching: boolean;
  data?: {
    id?: string;
    createSurface?: Surface;
    interaction?: SessionRequestData['interaction'];
    status?: string;
    actor?: string;
    operation?: string;
    dispatch?: 'queued' | 'delivered' | 'unsent' | 'next';
    forward?: string;
    reference?: string;
    name?: string;
    schedule?: string;
    voice?: boolean;
    home?: boolean;
    action?: string;
    key?: string;
    value?: string | boolean;
    project?: string;
    topic?: string;
    task?: string;
    request?: string;
    view?: string;
    service?: string;
  };
  answer?: SessionReply | { status: 'applied' | 'failed' | 'cancelled' | 'interrupted'; error?: string };
};

export function decision(entry: Entry) {
  const interaction = entry.data?.createSurface?.dataModel.question?.interaction || entry.data?.interaction;
  const questions = interaction?.kind === 'question' ? interaction.questions : [];
  const title = questions.map((q) => q.text).join(' · ') || entry.text;
  const reply = entry.answer && 'kind' in entry.answer ? entry.answer : null;
  const choice = responseReceipt(interaction, reply).text;
  return { questions, title, choice };
}

export function pendingLink(entry: Entry, pending: PendingTask[]) {
  for (const node of entry.data?.createSurface?.components ?? []) {
    const target = node.action?.event.context;
    if (!target?.requestId) continue;
    const request = pending.find((row) => row.id === target.taskId && row.requestId === target.requestId);
    if (request) return request;
  }
}

export function DecisionDetails({ entry }: { entry: Entry }) {
  const { questions, title, choice } = decision(entry);
  const answers =
    entry.answer && 'kind' in entry.answer && entry.answer.kind === 'question' ? entry.answer.answers : [];
  return (
    <div className="bot-details">
      {!questions.length && (
        <>
          <h3>{title}</h3>
          {choice && (
            <p>
              <CircleCheck size={16} />
              {choice}
            </p>
          )}
        </>
      )}
      {questions.map((q) => {
        const answer = answers.find((a) => a.question_id === q.id);
        return (
          <section key={q.id}>
            <h3>{q.text}</h3>
            {q.options.map((o) => (
              <div key={o.id} data-picked={answer?.option_ids?.includes(o.id) || false}>
                {answer?.option_ids?.includes(o.id) ? <CircleCheck size={17} /> : <span />}
                <span>
                  {o.label}
                  {o.description && <small>{o.description}</small>}
                </span>
              </div>
            ))}
            {answer?.text && (
              <p>
                <Check size={16} />
                {answer.text}
              </p>
            )}
          </section>
        );
      })}
    </div>
  );
}

// Resolve the host catalog into native controls. The model never supplies markup or callbacks.
export function BotSurface({
  entry,
  busy,
  respond,
  reveal,
  pending,
}: {
  entry: Entry;
  busy: boolean;
  respond: (body: unknown) => Promise<void>;
  reveal: (target: BotTarget) => void;
  pending: PendingTask[];
}) {
  const surface = entry.data?.createSurface;
  if (!surface || surface.catalogId !== 'urn:cala:workspace:v1') return <p>{entry.text}</p>;
  const { components, dataModel, surfaceId } = surface;
  const nodes = new Map(components.map((c) => [c.id, c]));
  function render(id: string): React.ReactNode {
    const node = nodes.get(id);
    if (!node) return null;
    const event = node.action?.event;
    switch (node.component) {
      case 'Column':
      case 'Row':
        return (
          <div className={'bot-' + node.component} key={id}>
            {node.children?.map(render)}
          </div>
        );
      case 'Text':
        if (!node.variant) return <BotMarkdown key={id} text={node.text || ''} />;
        return (
          <p key={id} data-variant={node.variant}>
            {node.text}
          </p>
        );
      case 'Button':
        if (event?.name === 'reveal' && event.context.requestId) {
          const item = pending.find(
            (task) => task.requestId === event.context.requestId && task.id === event.context.taskId,
          );
          if (item)
            return (
              <div key={id} className="bot-approval">
                <div>
                  <small>
                    <ShieldQuestion size={15} />
                    {item.project} / {item.topicTitle}
                  </small>
                  <strong>{item.requestTitle || item.title}</strong>
                </div>
                <button className="bot-primary" onClick={() => reveal(event.context)}>
                  {item.kind === 'pendingApproval' ? uiText('botApprove') : uiText('botOpen')}
                  <ArrowUpRight size={15} />
                </button>
              </div>
            );
          return (
            <button
              className="bot-link"
              key={id}
              onClick={() => reveal({ ...event.context, requestId: undefined })}
            >
              {uiText('botOpen')}
              <ArrowUpRight size={15} />
            </button>
          );
        }
        return (
          event?.name === 'reveal' && (
            <button key={id} className="bot-link" onClick={() => reveal(event.context)}>
              {node.label}
              <ArrowUpRight size={15} />
            </button>
          )
        );
      case 'RequestForm': {
        if (!entry.pending)
          return entry.answer ? (
            <div key={id} className="bot-answered">
              <CircleCheck size={16} />
              {decision(entry).choice || uiText('answered')}
            </div>
          ) : (
            <small key={id}>{uiText('botCancelled')}</small>
          );
        if (!dataModel.question || event?.name !== 'answer') return null;
        const submit = (reply?: SessionReply) =>
          respond({
            version: '1.0',
            action: {
              surfaceId,
              sourceComponentId: id,
              name: reply ? event.name : 'cancel',
              timestamp: new Date().toISOString(),
              context: { questionId: event.context.questionId, reply },
            },
          });
        return (
          <div className="bot-request" key={id}>
            <SessionRequest
              key={surfaceId}
              separateStop={false}
              busy={busy}
              request={dataModel.question}
              respond={(_, reply) => submit(reply)}
              submitLabel={dataModel.submit}
            />
            <button className="bot-cancel" disabled={busy} onClick={() => void submit()}>
              {uiText('botCancel')}
            </button>
          </div>
        );
      }
    }
  }
  return <>{render('root')}</>;
}
