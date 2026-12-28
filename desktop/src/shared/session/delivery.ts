import type { WorkspaceApi } from '../../api/workspace';
export type PendingSend = {
  key: string;
  prompt: string;
  attachments: { id: string; name: string }[];
  turn?: string;
  edited?: boolean;
  filesEdited?: boolean;
};

export function outstanding(raw: string | null): PendingSend | undefined {
  // Older versions recorded only "pending". Keep their manual confirmation.
  if (raw?.startsWith('{')) {
    const value = JSON.parse(raw);
    if (value.key) return value;
  }
}

type Receipt = {
  operation_id: string;
  state: string;
  status?: number;
  result?: { error?: string; id?: string; turnId?: string; status?: string };
};
export function accepted(result: Receipt['result'], task: string, turn?: string) {
  if (!result || result.error) return false;
  return turn ? result.turnId === turn : result.id === task && !!result.status;
}

export function outcome(receipt: Receipt, key: string, task: string, turn?: string) {
  const { operation_id, state, status, result } = receipt;
  if (operation_id !== key || state !== 'finished' || !status || status === 202) return;
  if (status >= 400 && status < 500) return { error: 'HTTP ' + status + ' · ' + (result?.error ?? '') };
  if (status >= 200 && status < 300 && accepted(result, task, turn)) return { error: '' };
}

const checking = new Map<string, Promise<Receipt>>();
export async function reconcile(api: WorkspaceApi, hostId: string, task: string, key: string, turn?: string) {
  const scope = JSON.stringify([hostId, task, key]);
  let query = checking.get(scope);
  if (!query) {
    query = api<Receipt>('operation', { hostId, id: key }).finally(() => checking.delete(scope));
    checking.set(scope, query);
  }
  try {
    return outcome(await query, key, task, turn);
  } catch {
    // A missing receipt or an offline executor cannot authorize another write.
    return;
  }
}
