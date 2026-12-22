import { useEffect, useRef, useState } from 'react';
import { Popover } from '@base-ui/react/popover';
import { useVirtualizer } from '@tanstack/react-virtual';
import { Activity, Box, ChevronDown, ChevronRight, CircleX, Layers, LoaderCircle, Terminal } from 'lucide-react';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { currentLocale, uiText } from '../../i18n';

type Process = {
  pid: number;
  parent: number | null;
  kind: 'agent' | 'terminal' | 'side';
  name: string;
  rss_kib: number;
  cpu: number;
  ports?: number[];
  stop?: string | null;
  tree?: string | null;
  count: number;
};
type Props = { api: WorkspaceApi; id: string; visible: boolean; preview?: (port: number) => void };
type Selection = { row: Process; tree?: boolean; force?: string };

function memory(kib: number) {
  const mb = kib * 1024 / 1_000_000;
  if (mb >= 1000) return (mb / 1000).toFixed(2) + ' GB';
  return mb < 1 ? Math.round(mb * 1000) + ' KB' : Math.round(mb) + ' MB';
}

function ProcessTree({ rows, preview, select, selected }: {
  rows: Process[];
  preview?: Props['preview'];
  select: (row: Process) => void;
  selected?: Process;
}) {
  const [folded, setFolded] = useState(new Set<number>());
  const scroll = useRef<HTMLDivElement>(null);
  const depth = new Map<number, number>();
  const branches = new Set<number>();
  // Core returns parents before children, including reparented group members.
  const visible = rows.filter(({ pid, parent }) => {
    if (parent !== null) {
      branches.add(parent);
      if (!depth.has(parent) || folded.has(parent)) return false;
    }
    depth.set(pid, parent === null ? 0 : depth.get(parent)! + 1);
    return true;
  });
  const list = useVirtualizer({
    count: visible.length,
    getScrollElement: () => scroll.current,
    getItemKey: (i) => visible[i].pid,
    estimateSize: () => 36,
    overscan: 6,
  });
  function toggle(pid: number) {
    const next = new Set(folded);
    if (next.has(pid)) next.delete(pid);
    else next.add(pid);
    setFolded(next);
  }
  return (
    <div className="process-table" role="table" aria-label={uiText('sessionProcesses')} aria-rowcount={visible.length + 1}>
      <div className="process-grid process-columns" role="row">
        <span role="columnheader">{uiText('processName')}</span>
        <span role="columnheader">{uiText('processId')}</span>
        <span role="columnheader">{uiText('processCpu')}</span>
        <span role="columnheader" title={uiText('processRss')}>{uiText('processMemory')}</span>
      </div>
      <div ref={scroll} className="process-scroll" role="rowgroup">
        <div style={{ height: list.getTotalSize(), position: 'relative' }} role="presentation">
          {list.getVirtualItems().map(({ index, start }) => {
            const row = visible[index];
            const { pid, name, kind, parent, cpu, rss_kib } = row;
            const level = depth.get(pid)!;
            const prefix = parent === null && kind !== 'agent' ? uiText(kind === 'side' ? 'sideChat' : 'terminal') + ' · ' : '';
            const terminal = parent === null && kind === 'terminal';
            const Icon = terminal || /^-?(zsh|bash|sh|fish|dash)$/.test(name) ? Terminal
              : (name === 'cala-mcp' || name === 'cala-core') ? Layers : Box;
            const Chevron = folded.has(pid) ? ChevronRight : ChevronDown;
            const label = prefix + (terminal ? name.replace(/^-/, '') : name);
            const content = <><Icon size={15} aria-hidden /><bdi dir="ltr">{label}</bdi></>;
            return (
              <div className="process-grid process-row" data-selected={row === selected || undefined} key={pid} role="row" aria-rowindex={index + 2}
                style={{ transform: 'translateY(' + start + 'px)' }}>
                <div role="cell" className="process-name" style={{ paddingLeft: Math.min(level, 5) * 15 }} title={label}>
                  {level > 0 && <i aria-hidden />}
                  {branches.has(pid) ? (
                    <button type="button" aria-expanded={!folded.has(pid)} onClick={() => toggle(pid)}>
                      <Chevron size={14} aria-hidden />{content}
                    </button>
                  ) : <span>{content}</span>}
                  {!!row.ports?.length && <div className="process-ports">
                    {row.ports.map((port) => (
                      <button key={port} type="button" disabled={!preview || !!selected}
                        title={preview ? uiText('preview') + ' · localhost:' + port : String(port)}
                        onClick={() => preview?.(port)}>{':' + port}</button>
                    ))}
                  </div>}
                </div>
                <span role="cell">{pid}</span>
                <span role="cell">{cpu.toFixed(1)}%</span>
                <span role="cell">{memory(rss_kib)}</span>
                <div role="cell">
                  {row.stop && (
                    <button type="button" className="process-stop" disabled={!!selected}
                      aria-label={uiText('stopProcess') + ' · ' + name + ' (' + pid + ')'}
                      title={uiText('stopProcess')} onClick={() => select(row)}>
                      <CircleX size={15} aria-hidden />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

function Snapshot({ id, api, preview }: Omit<Props, 'visible'>) {
  const [selection, setSelection] = useState<Selection>();
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState('');
  const row = selection?.row;

  async function stop(tree: boolean) {
    if (sending || !row) return;
    setSending(true);
    try {
      const result = await api<{ force: string | null }>('stopSessionProcess', {
        id, pid: row.pid, target: tree ? row.tree : row.stop, tree, force: selection.force,
      });
      setSelection(result.force ? { row, tree, force: result.force } : undefined);
    } catch (err) {
      const message = workspaceError(err);
      setFailure(message.includes('Process changed or unavailable') ? uiText('processChanged') : message);
      setSelection(undefined);
    } finally {
      setSending(false);
    }
  }
  const [rows, setRows] = useState<Process[]>();
  const [error, setError] = useState('');
  const latest = useRef(api);
  latest.current = api;
  useEffect(() => {
    if (selection) return;
    let stopped = false, busy = false;
    let timer: ReturnType<typeof setTimeout>;
    async function read() {
      clearTimeout(timer);
      if (busy || document.hidden) return;
      busy = true;
      try {
        const result = await latest.current<{ processes: Process[] }>('sessionProcesses', { id });
        if (stopped) return;
        setRows(result.processes);
        setError('');
      } catch (err) {
        if (!stopped) setError(workspaceError(err));
      } finally {
        busy = false;
        if (!stopped && !document.hidden) timer = setTimeout(read, 2000);
      }
    }
    void read();
    document.addEventListener('visibilitychange', read);
    return () => {
      stopped = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', read);
    };
  }, [id, selection]);
  const single = rows?.length === 1 && ['en', 'es'].includes(currentLocale());
  return (
    <>
      <div className="process-heading">
        <Popover.Title>{uiText('sessionProcesses')}</Popover.Title>
        {!!rows?.length && !error && (
          <span title={uiText('processRss')}>
            {single ? '1 ' + uiText('processName').toLowerCase() : uiText('processCount', { count: rows.length })}
            {' · '}{memory(rows.reduce((sum, row) => sum + row.rss_kib, 0))}
          </span>
        )}
      </div>
      {error ? <div className="process-notice" role="alert">{error}</div>
        : !rows ? <div className="process-notice" role="status"><LoaderCircle className="status-spin" size={16} aria-label={uiText('loading')} /></div>
        : rows.length ? <ProcessTree rows={rows} selected={row} preview={preview}
          select={(target) => { setFailure(''); setSelection({ row: target }); }} />
        : <div className="process-notice" role="status">{uiText('noRunningProcesses')}</div>}
      {failure && <div className="process-actions" role="alert">
        <span>{failure}</span>
        <button type="button" onClick={() => setFailure('')}>{uiText('dismiss')}</button>
      </div>}
      {row && selection && <div className="process-actions" role="group" aria-label={uiText('stopProcess')}>
        <bdi title={row.name}>{row.name}</bdi><span>{row.pid}</span>
        {sending ? <LoaderCircle className="status-spin" size={16} aria-label={uiText('loading')} /> : <>
          <button type="button" autoFocus onClick={() => setSelection(undefined)}>{uiText('cancelEdit')}</button>
          {selection.force
            ? <button type="button" className="process-danger" onClick={() => stop(!!selection.tree)}>
                {selection.tree ? uiText('forceTree', { count: row.count }) : uiText('forceProcess')}
              </button>
            : <>
              <button type="button" className="process-danger" onClick={() => stop(false)}>{uiText('stopProcess')}</button>
              {row.tree && <button type="button" className="process-danger" onClick={() => stop(true)}>
                {uiText('stopTree', { count: row.count })}
              </button>}
            </>}
        </>}
      </div>}
    </>
  );
}

export function SessionProcesses({ id, api, visible, preview }: Props) {
  const [open, setOpen] = useState(false);
  useEffect(() => { if (!visible) setOpen(false); }, [visible]);
  const label = uiText('sessionProcesses');
  return (
    <Popover.Root open={visible && open} onOpenChange={setOpen}>
      <Popover.Trigger className="session-back process-toggle" title={label} aria-label={label}>
        <Activity size={17} />
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="end" alignOffset={-44} sideOffset={9} collisionPadding={12}>
          <Popover.Popup className="base-popup process-popup" aria-label={label} initialFocus={false}>
            <Popover.Arrow className="process-arrow" />
            <Snapshot id={id} api={api} preview={preview && ((port) => { setOpen(false); preview(port); })} />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
