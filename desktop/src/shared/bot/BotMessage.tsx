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
    prompt?: string;
    submit?: string;
    links?: { label: string; target: BotTarget }[];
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
  const interaction = entry.data?.interaction;
  const questions = interaction?.kind === 'question' ? interaction.questions : [];
  const title = questions.map((q) => q.text).join(' · ') || entry.text;
  const reply = entry.answer && 'kind' in entry.answer ? entry.answer : null;
  const choice = responseReceipt(interaction, reply).text;
  return { questions, title, choice };
}

export function pendingLink(entry: Entry, pending: PendingTask[]) {
  for (const { target } of entry.data?.links ?? []) {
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

export function BotLinks({
  entry,
  pending,
  reveal,
}: {
  entry: Entry;
  pending: PendingTask[];
  reveal: (target: BotTarget) => void;
}) {
  return entry.data?.links?.map(({ label, target }, i) => {
    const request =
      target.requestId && pending.find((p) => p.requestId === target.requestId && p.id === target.taskId);
    if (request)
      return (
        <div key={i} className="bot-approval">
          <div>
            <small>
              <ShieldQuestion size={15} />
              {request.project} / {request.topicTitle}
            </small>
            <strong>{request.requestTitle || request.title}</strong>
          </div>
          <button className="bot-primary" onClick={() => reveal(target)}>
            {request.kind === 'pendingApproval' ? uiText('botApprove') : uiText('botOpen')}
            <ArrowUpRight size={15} />
          </button>
        </div>
      );
    return (
      <button key={i} className="bot-link" onClick={() => reveal({ ...target, requestId: undefined })}>
        {target.requestId ? uiText('botOpen') : label}
        <ArrowUpRight size={15} />
      </button>
    );
  });
}

export function BotMessage({
  entry,
  busy,
  respond,
  children,
}: {
  entry: Entry;
  busy: boolean;
  respond: (body: unknown) => Promise<void>;
  children: React.ReactNode;
}) {
  const { interaction, prompt, submit } = entry.data ?? {};
  const text = prompt ?? (interaction ? '' : entry.text);
  return (
    <div className="bot-message">
      {text && <BotMarkdown text={text} />}
      {children}
      {interaction &&
        (entry.pending ? (
          <div className="bot-request">
            <SessionRequest
              key={entry.id}
              separateStop={false}
              busy={busy}
              request={{ id: entry.id, interaction }}
              respond={(_, reply) => respond({ id: entry.id, reply })}
              submitLabel={submit}
            />
            <button
              className="bot-cancel"
              disabled={busy}
              onClick={() => void respond({ id: entry.id, cancel: true })}
            >
              {uiText('botCancel')}
            </button>
          </div>
        ) : (
          <small>{uiText('botCancelled')}</small>
        ))}
    </div>
  );
}
