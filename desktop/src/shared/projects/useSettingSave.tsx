import { useState, useSyncExternalStore } from 'react';
import { LoaderCircle } from 'lucide-react';
import { workspaceError } from '../../api/workspace';
import { uiText } from '../../i18n';
import { AutoSave } from '../../ui/autoSave';

// Each control writes a complete value. Keep only its latest pending edit.
export function useSettingSave() {
  const [queue] = useState(() => new AutoSave<() => Promise<void>>(async () => {}, write => write()));
  const { status, error } = useSyncExternalStore(queue.subscribe, queue.snapshot);
  const busy = status === 'saving';
  async function save(write: () => Promise<void>) {
    queue.change(write);
    await queue.flush();
  }
  const feedback = status === 'error' ? (
    <div className="project-settings-load-error" role="alert">
      {workspaceError(error)}
      <button type="button" onClick={() => void queue.flush(true)}>{uiText('retry')}</button>
    </div>
  ) : busy ? <LoaderCircle className="spin setting-save-progress" size={15} aria-label={uiText('saving')} /> : null;
  return { save, busy, feedback };
}
