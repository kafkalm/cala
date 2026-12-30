import { pairedStorageScope } from '../../api/host';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import { newId } from '../../ui/newId';
import { workspaceReader } from '../spaces/workspacePolling';

type Answer = { running: true } | { text: string } | { error: string };
type LegacyTurn = { question: string; answer: string; agent?: string; sentAt?: string; answeredAt?: string };
type Turn = { id?: string; question: string; answer?: string; agent?: string; sent_at?: string; answered_at?: string };
type Conversation = { turns: Turn[]; draft: string; error: string; request?: Turn };

async function importTurns(api: WorkspaceApi, id: string, history: Turn[]) {
  const encoder = new TextEncoder();
  const bytes = (value: unknown) => encoder.encode(JSON.stringify(value)).length;
  for (let offset = 0; offset < history.length;) {
    let size = bytes({ turns: [], offset });
    const turns: Turn[] = [];
    for (let i = offset; i < history.length; ++i) {
      const cost = bytes(history[i]) + (turns.length ? 1 : 0);
      // Keep batches small for peers. A single large answer must travel intact.
      if (turns.length && size + cost > 128 * 1024) break;
      turns.push(history[i]);
      size += cost;
    }
    const result = await api<{ imported: number }>('sideImport', { id, turns, offset });
    if (!Number.isInteger(result.imported) || result.imported < 0) throw Error(uiText('connectionFailed'));
    offset += turns.length;
  }
}

function restore(question: string, draft: string) {
  return [question, draft].filter(Boolean).join('\n\n');
}

// A retry may insert zero rows. Confirm every old pair, including repeats,
// before removing the only local copy.
function includesLegacy(turns: Turn[], legacy: Turn[]) {
  const counts = new Map<string, number>();
  const key = (turn: Turn) => JSON.stringify([turn.question, turn.answer]);
  for (const turn of turns) {
    const pair = key(turn);
    counts.set(pair, (counts.get(pair) ?? 0) + 1);
  }
  for (const turn of legacy) {
    const pair = key(turn);
    const count = counts.get(pair);
    if (!count) return false;
    counts.set(pair, count - 1);
  }
  return true;
}

const chats = new Map<string, ReturnType<typeof conversation>>();

export function sideConversation(api: WorkspaceApi, id: string, key: string) {
  return chats.get(key) ?? conversation(api, id, key);
}

function conversation(host: WorkspaceApi, id: string, key: string) {
  const draftKey = key + '.draft';
  const scope = pairedStorageScope();
  async function api<T>(op: string, args?: unknown) {
    // A queued import batch or status check still belongs to the original pairing.
    if (scope !== pairedStorageScope()) throw Error(uiText('pairingChanged'));
    return host<T>(op, args);
  }
  let state: Conversation = { turns: [], draft: '', error: '' };
  let legacy: string | null = null;
  try {
    state.draft = localStorage.getItem(draftKey) ?? '';
    const saved = localStorage.getItem(key);
    if (saved) {
      state.turns = (JSON.parse(saved) as LegacyTurn[]).map(({ question, answer, agent = '', sentAt = '', answeredAt = '' }) =>
        ({ question, answer, agent, sent_at: sentAt, answered_at: answeredAt }));
      legacy = saved;
    }
  } catch {}

  const listeners = new Set<() => void>();
  function release() {
    if (!listeners.size && !state.request && chats.get(key) === store) chats.delete(key);
  }
  function update(change: Partial<Conversation>) {
    state = { ...state, ...change };
    if (('draft' in change || 'request' in change) && scope === pairedStorageScope()) {
      // Recover the question as editable text if the app quits mid-request.
      const text = state.request ? restore(state.request.question, state.draft) : state.draft;
      try {
        if (text) localStorage.setItem(draftKey, text);
        else localStorage.removeItem(draftKey);
      } catch {}
    }
    listeners.forEach(listener => listener());
    release();
  }

  let loaded = false;
  const reader = workspaceReader(async () => {
    if (legacy) await importTurns(api, id, state.turns);
    const { turns } = await api<{ turns: Turn[] }>('sideHistory', { id });
    if (!Array.isArray(turns)) throw Error(uiText('connectionFailed'));
    if (legacy) {
      // A partial import or a lost acknowledgement is retried with the same offsets.
      if (!includesLegacy(turns, state.turns)) throw Error(uiText('connectionFailed'));
      if (localStorage.getItem(key) === legacy) localStorage.removeItem(key);
      legacy = null;
    }
    return turns;
  }, turns => {
    loaded = true;
    // On resume the durable answer may arrive before (or outlive) its polling result.
    const pending = state.request;
    if (pending && turns.some(turn => turn.id === pending.id)) update({ turns, request: undefined, error: '' });
    else update({ turns, error: '' });
  });
  async function refresh(read = reader.poll) {
    try {
      await read();
    } catch (error) {
      update({ error: workspaceError(error) });
    }
  }
  let cancelPoll: (() => void) | undefined;
  function stop(error = '') {
    if (!state.request) return;
    cancelPoll?.();
    update({ request: undefined, error, draft: restore(state.request.question, state.draft) });
  }
  async function ask(prompt: string, agent: string, fromMain = false) {
    if (!prompt.trim() || state.request) return;
    const request = { id: newId(), question: prompt, agent, sent_at: new Date().toISOString() };
    const params = { id, request: request.id };
    const current = () => state.request === request;
    cancelPoll = undefined;
    update({ request, error: '', draft: fromMain ? state.draft : '' });
    let started = false;
    function releaseRequest() {
      if (!started) return;
      started = false;
      void api('sideStop', params).catch(() => {});
    }
    try {
      // An inline /side question may arrive before the panel's first read.
      if (!loaded) await reader.poll();
      if (!current()) return;
      started = true;
      await api('sideAsk', { ...params, prompt });
      // Stop immediately during a slow poll. If Stop preceded the POST
      // acknowledgement, finally releases that UUID as soon as it exists.
      if (current()) cancelPoll = releaseRequest;
      while (current()) {
        const response = await api<Answer>('sideStatus', params);
        if (!current()) return;
        if ('error' in response) throw Error(response.error);
        if ('text' in response) {
          // Show the answer even if the subsequent authoritative read is interrupted.
          const turn = { ...request, answer: response.text, answered_at: new Date().toISOString() };
          update({ request: undefined, turns: [...state.turns, turn] });
          await refresh(reader.refresh);
          return;
        }
        await new Promise(resolve => setTimeout(resolve, 600));
      }
    } catch (error) {
      if (started && current() && (error as {status?: number})?.status === 404) await refresh();
      if (current()) stop(workspaceError(error));
    } finally {
      if (cancelPoll === releaseRequest) cancelPoll = undefined;
      releaseRequest();
    }
  }
  const store = {
    snapshot: () => state,
    subscribe(listener: () => void) {
      chats.set(key, store);
      listeners.add(listener);
      return () => { listeners.delete(listener); release(); };
    },
    setDraft: (draft: string) => update({ draft }),
    refresh, ask, stop,
  };
  return store;
}
