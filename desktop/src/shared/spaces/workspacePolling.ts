// A mutation during a read requires one more read. Concurrent callers share it.
export function workspaceReader<T>(read: () => Promise<T>, publish: (value: T) => void) {
  let active: Promise<void> | undefined;
  let dirty = false;
  async function drain() {
    try {
      do {
        dirty = false;
        try {
          const value = await read();
          if (!dirty) publish(value);
        } catch (error) {
          if (!dirty) throw error;
        }
      } while (dirty);
    } finally {
      active = undefined;
    }
  }
  function invalidate() {
    if (active) dirty = true;
  }
  function refresh() {
    invalidate();
    return (active ??= drain());
  }
  return { invalidate, refresh, poll: () => active ?? refresh() };
}

// Electron can report a visible page while the Mac is locked.
export function displayPaused() {
  return document.hidden || document.documentElement.hasAttribute('data-display-paused');
}

// Pause in the background. Resume immediately when the window or network returns.
export function pollWhileVisible(
  read: () => Promise<void>,
  onError: (error: unknown) => void,
  interval: number | (() => number) = 3500,
) {
  const nextInterval = () => (typeof interval === 'function' ? interval() : interval);
  let timer: ReturnType<typeof setTimeout>,
    stopped = false,
    running = false,
    delay = nextInterval();
  async function tick() {
    clearTimeout(timer);
    if (stopped || running || displayPaused()) return;
    running = true;
    try {
      await read();
      delay = nextInterval();
    } catch (error) {
      if (!stopped) onError(error);
      delay = Math.min(30000, delay * 2);
    } finally {
      running = false;
      if (!stopped && !displayPaused()) timer = setTimeout(tick, delay);
    }
  }
  document.addEventListener('visibilitychange', tick);
  window.addEventListener('online', tick);
  void tick();
  return () => {
    stopped = true;
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', tick);
    window.removeEventListener('online', tick);
  };
}
