// Only file tabs survive a session switch. The panel owns rendered contents
// and edits separately, so a background session retains no document buffers here.
export type FilePanel = {
  paths: string[];
  active?: string;
  open: boolean;
  requestId?: number;
  fallback?: string;
};

export type FileRequest = { id: number; path: string };

export class FilePanels {
  private panels = new Map<string, FilePanel>();
  private initialized = false;

  // Keys already include the executor. Only a new request replaces a panel,
  // so ordinary board refreshes never undo a close or a tab selection.
  receive = (tasks: { id: string; file_request?: FileRequest }[]) => {
    for (const { id, file_request: request } of tasks) {
      if (!request) continue;
      const panel = this.get(id);
      if (request.id <= (panel.requestId ?? 0)) continue;
      if (!this.initialized) {
        panel.requestId = request.id;
        continue;
      }
      const { path } = request;
      this.panels.set(id, {
        requestId: request.id,
        paths: panel.paths.includes(path) ? panel.paths : [...panel.paths, path],
        active: path,
        fallback: panel.open ? (panel.active === path ? panel.fallback : panel.active) : undefined,
        open: true,
      });
    }
    this.initialized = true;
  };

  get(id: string) {
    let panel = this.panels.get(id);
    if (!panel) {
      panel = { paths: [], open: false };
      this.panels.set(id, panel);
    }
    return panel;
  }
}

export function skipFile(panel: FilePanel, path: string) {
  panel.paths = panel.paths.filter(item => item !== path);
  if (panel.active === path) {
    panel.active = panel.fallback;
    panel.open = !!panel.active;
    delete panel.fallback;
  }
}

// The Electron bridge and paired HTTP client format the same 404 differently.
export function missingFile(message: string) {
  return message === 'HTTP 404: File not found' || message === 'HTTP 404 · File not found';
}
