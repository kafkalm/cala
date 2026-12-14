import type { WorkspaceApi } from '../features/topics/AgentPicker';

export type DraftAttachment = { name: string; file?: File; id?: string };
type Reference = { id: string; name: string };

export function needsFile(item: DraftAttachment) {
  return !item.id && !item.file;
}

export function addAttachments(current: DraftAttachment[], files: FileList | File[]) {
  const next = [...current];
  for (const file of files) {
    // Re-selecting one of two identical names must restore just one slot.
    const index = next.findIndex(item => needsFile(item) && item.name === file.name);
    if ((index < 0 && next.length >= 8) || file.size > 8 * 1024 * 1024) return;
    next[index < 0 ? next.length : index] = { name: file.name, file };
  }
  return next;
}

// An upload belongs to one executor. Keep its receipt only while the draft owns the File.
const uploaded = new WeakMap<File, { hostId: string; reference: Reference }>();

export async function uploadAttachments(api: WorkspaceApi, hostId: string, items: DraftAttachment[]) {
  // Wait for siblings before enabling retry, even if the first request fails.
  const results = await Promise.allSettled(items.map(async item => {
    if (item.id) return { id: item.id, name: item.name };
    const file = item.file!;
    const cached = uploaded.get(file);
    if (cached?.hostId === hostId) return cached.reference;
    const data = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result).split(',')[1]);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });
    const reference = await api<Reference>('uploadAttachment', { hostId, name: item.name, data });
    uploaded.set(file, { hostId, reference });
    return reference;
  }));
  return results.map(result => {
    if (result.status === 'rejected') throw result.reason;
    return result.value;
  });
}
