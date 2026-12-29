import { scopedKey } from '../../api/offline';
import { parseReferences, type MessageReference } from './transcript';

export { parseReferences, type MessageReference };
export const MAX_REFERENCES = 8;

export type ForwardReceipt = {
  entryId: string;
  targetId: string;
  targetTopicId?: string;
  targetTitle: string;
  mode: 'sent' | 'queued' | 'steered' | 'draft' | 'created';
};

export function referenceSnippet(text: string, maxChars = 120): string {
  const flat = text.replace(/\s+/g, ' ').trim();
  const chars = Array.from(flat);
  return chars.length > maxChars ? chars.slice(0, maxChars).join('') + '…' : flat;
}

export function sessionDraftKey(hostId: string, taskId: string): string {
  return scopedKey('cala.session.draft.' + 'host.' + (hostId ? hostId + '.' : '') + taskId);
}

export function draftReferencesKey(hostId: string, taskId: string): string {
  return scopedKey('cala.session.draftRefs.' + 'host.' + (hostId ? hostId + '.' : '') + taskId);
}

export function readDraftReferences(key: string): MessageReference[] {
  try {
    return parseReferences(JSON.parse(localStorage.getItem(key) || '[]'));
  } catch {
    return [];
  }
}

export function writeDraftReferences(key: string, items: MessageReference[]): void {
  try {
    if (items.length) localStorage.setItem(key, JSON.stringify(items.slice(0, MAX_REFERENCES)));
    else localStorage.removeItem(key);
    window.dispatchEvent(new CustomEvent('cala:draft-references', { detail: { key } }));
  } catch {
    // Storage quota errors are surfaced at send/edit sites.
  }
}

export function appendSessionDraft(
  hostId: string,
  taskId: string,
  addition: { reference?: MessageReference; prompt?: string },
): { refsOverflow: boolean } {
  let refsOverflow = false;
  if (addition.reference) {
    const refKey = draftReferencesKey(hostId, taskId);
    const existing = readDraftReferences(refKey);
    if (existing.length >= MAX_REFERENCES) {
      refsOverflow = true;
    } else {
      writeDraftReferences(refKey, [...existing, addition.reference]);
    }
  }
  const extra = addition.prompt?.trim();
  if (extra) {
    const textKey = sessionDraftKey(hostId, taskId);
    const current = localStorage.getItem(textKey) ?? '';
    const next = [current.trimEnd(), extra].filter(Boolean).join('\n\n');
    try {
      localStorage.setItem(textKey, next);
      window.dispatchEvent(new CustomEvent('cala:draft-text', { detail: { key: textKey, value: next } }));
    } catch {
      // Ignore quota errors here.
    }
  }
  return { refsOverflow };
}
