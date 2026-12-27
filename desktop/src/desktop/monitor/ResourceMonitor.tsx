import { displayPaused } from '../../shared/spaces/workspacePolling';
import { ContextMenu } from '@base-ui/react/context-menu';
import { Menu } from '@base-ui/react/menu';
import { sectionsFor, total, groups, type Mode, type Sort, type Row, type Snapshot, type Usage } from './resourceModel';
import { Popover } from '@base-ui/react/popover';
import { Activity, ArrowDown, ArrowUp, Check, ChevronDown, ChevronRight, Cpu, LoaderCircle, MemoryStick, RefreshCw, Square, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { workspaceApi, workspaceError } from '../../api/workspace';
import { uiText } from '../../i18n';

type Point = Usage & { at: number };
type Selection = { row: Row; force?: string };

function memory(kib: number) {
  if (kib >= 1048576) return Number((kib / 1048576).toFixed(1)) + ' GB';
  return Math.round(kib / 1024) + ' MB';
}
function percent(cpu: number) {
  return cpu.toFixed(1) + '%';
}

function Trend({ points, metric }: { points: Point[]; metric: keyof Usage }) {
  const end = points.at(-1)!.at;
  const span = Math.max(1, end - points[0].at);
  const max = Math.max(metric === 'cpu' ? 5 : 1, ...points.map(p => p[metric])) * 1.15;
  const coords = points.map(p => [180 - (end - p.at) * 180 / span, 39 - p[metric] / max * 36]);
  const line = coords.map(p => p.join(',')).join(' ');
  return <svg className="resource-trend" viewBox="0 0 180 42" preserveAspectRatio="none" aria-hidden="true">
    <path d="M0 13H180 M0 26H180 M0 39H180" stroke="currentColor" opacity=".15" strokeDasharray="2 3"/>
    <polygon points={coords[0][0]+',39 '+line+' 180,39'} fill="currentColor" opacity=".12"/>
    <polyline points={line} stroke="currentColor" fill="none" strokeWidth="1.6" strokeLinejoin="round"/>
    <circle cx="180" cy={coords.at(-1)![1]} r="2.4" fill="currentColor"/>
  </svg>;
}

function ProcessRow({row, beginStop}: {row: Row; beginStop: () => void}) {
  const ports = row.ports?.map(port => ':' + port).join(' ');
  const label = [row.name, ports, 'PID ' + row.pid].filter(Boolean).join(' · ');
  const line = <div className="resource-line resource-process" title={label}>
    <span><b>{row.name}</b>
      {ports && <span className="resource-ports">{ports}</span>}<small>{row.pid}</small>
    </span>
    <span>{percent(row.cpu)}</span><span>{memory(row.rss_kib)}</span>
  </div>;
  if (!row.stop) return line;
  return <ContextMenu.Root>
    <ContextMenu.Trigger render={line} tabIndex={0}/>
    <ContextMenu.Portal container={document.querySelector('.workspace-app')}>
      <ContextMenu.Positioner className="base-positioner">
        <ContextMenu.Popup className="agent-picker-menu base-popup">
          <ContextMenu.Item nativeButton render={<button type="button"/>} onClick={beginStop}>
            <Square size={12}/>{uiText('stopProcess')}
          </ContextMenu.Item>
        </ContextMenu.Popup>
      </ContextMenu.Positioner>
    </ContextMenu.Portal>
  </ContextMenu.Root>;
}

export function ResourceMonitor({openSession}: {openSession: (id: string, space: string) => void}) {
  const [open, setOpen] = useState(false);
  const [sample, setSample] = useState<Snapshot>();
  const [points, setPoints] = useState<Point[]>([]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [pinned, setPinned] = useState<Map<string | number, number>>();
  const [mode, setMode] = useState<Mode>('session');
  const [sort, setSort] = useState<Sort>({metric: 'cpu', descending: true});
  const ports = open && Object.values(expanded).some(Boolean);
  const [refresh, setRefresh] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [selection, setSelection] = useState<Selection>();
  const [stopping, setStopping] = useState(false);
  const [stopError, setStopError] = useState('');
  const title = uiText('resourceMonitor');

  useEffect(() => {
    let active = true;
    let timer: number;
    let reading = false;
    async function read() {
      if (displayPaused() || reading) return;
      reading = true;
      try {
        const data = await workspaceApi<Snapshot>('resourceUsage', {ports});
        if (!active) return;
        const at = Date.now();
        setSample(data);
        setPoints(old => [...old.filter(p => at - p.at < 60000), { at, ...total(data.processes) }]);
        setError('');
      } catch (e) {
        if (active) setError(workspaceError(e));
      } finally {
        reading = false;
        if (active) {
          setLoading(false);
          timer = window.setTimeout(read, open ? 2000 : 15000);
        }
      }
    }
    function resume() {
      clearTimeout(timer);
      if (!displayPaused()) void read();
    }
    if (open) { setLoading(true); void read(); }
    else timer = window.setTimeout(read, 15000);
    document.addEventListener('visibilitychange', resume);
    return () => {
      active = false;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', resume);
    };
  }, [open, refresh, ports]);

  async function stop({row, force}: Selection) {
    setStopping(true);
    setStopError('');
    try {
      const result = await workspaceApi<{force?: string}>('stopResource', {
        owner: row.owner, pid: row.pid, target: row.stop, force,
      });
      setSelection(result.force ? {row, force: result.force} : undefined);
    } catch (e) {
      const message = workspaceError(e);
      setStopError(message.includes('409') ? uiText('processChanged') : message);
      setSelection(undefined);
    } finally {
      setStopping(false);
      setRefresh(n => n + 1);
    }
  }

  const current = points.at(-1);
  const hot = !error && sample && current && (current.cpu >= 80 || current.rss_kib >= sample.total_kib * .8);
  const names: Record<string, string> = {cala: 'Cala', agent: uiText('agentLabel'), terminal: uiText('terminal'),
    browser: uiText('toolsBrowser'), other: uiText('resourceOther')};
  const modes = {session: uiText('resourceBySession'), type: uiText('resourceByType')};
  const sections = sample ? sectionsFor(sample, mode, sort, pinned) : [];
  function pin() {
    const order = new Map<string | number, number>();
    sections.forEach(({key, rows}, index) => {
      order.set(key, index);
      rows.forEach((row, i) => order.set(row.pid, i));
    });
    setPinned(order);
  }
  function changeOpen(value: boolean) {
    setOpen(value);
    if (!value) {
      setSelection(undefined);
      setStopError('');
      setExpanded({});
      setPinned(undefined);
    }
  }
  function column(metric: keyof Usage, label: string) {
    return <button aria-pressed={sort.metric === metric}
      onClick={() => setSort({metric, descending: sort.metric !== metric || !sort.descending})}>
      {sort.metric === metric && (sort.descending ? <ArrowDown size={13}/> : <ArrowUp size={13}/>)}{label}
    </button>;
  }
  return <Popover.Root open={open} onOpenChange={changeOpen}>
    <Popover.Trigger className="project-row resource-trigger" data-hot={hot || undefined} title={title} aria-label={title}>
      <Activity size={17}/>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner" side="top" align="center" sideOffset={10} collisionPadding={12}>
        <Popover.Popup className="base-popup resource-panel" aria-label={title}>
          <header>
            <Activity size={16}/><strong>{title}</strong>
            <button disabled={loading} aria-label={uiText('refresh')} onClick={() => setRefresh(n=>n+1)}>
              <RefreshCw size={14} className={loading ? 'spin' : ''}/>
            </button>
            <Popover.Close aria-label={uiText('close')}><X size={16}/></Popover.Close>
          </header>
          {error && <p role="alert">{error}</p>}
          {!sample && !error && <p role="status">{uiText('loading')}</p>}
          {sample && current && <>
            <div className="resource-charts">
              <div><span><Cpu size={14}/>{uiText('processCpu')}</span>
                <strong>{percent(current.cpu)}</strong>
                <Trend points={points} metric="cpu"/>
              </div>
              <div><span><MemoryStick size={15}/>{uiText('processMemory')}</span>
                <strong>{memory(current.rss_kib)}</strong> / {memory(sample.total_kib)}
                <Trend points={points} metric="rss_kib"/>
              </div>
            </div>
            <div className="resource-bar">
              {groups.map(group => {
                const size = total(sample.processes.filter(row => row.group === group)).rss_kib;
                return <i key={group} data-group={group} title={names[group]+' · '+memory(size)} style={{flexGrow:size}}/>;
              })}
            </div>
            <div className="resource-line resource-columns">
              <span>{uiText(mode === 'session' ? 'chatSession' : 'processName')}</span>
              {column('cpu',uiText('processCpu'))}{column('rss_kib',uiText('processMemory'))}
            </div>
            <div className="resource-list" key={mode} onMouseEnter={pin} onMouseLeave={() => setPinned(undefined)}>
              {sections.map(({key, session, marker, rows, cpu, rss_kib}) => {
                const name = session?.title || session?.topic || names[key];
                const toggle = () => setExpanded(old => ({...old, [key]: !old[key]}));
                const show = !!expanded[key] && !!rows.length;
                return <section key={key} data-session={session ? key : undefined}>
                  <div className="resource-line resource-group">
                    <span>
                      <button className="resource-expand" disabled={!rows.length} aria-expanded={show} aria-label={name} onClick={toggle}>
                        <ChevronRight size={14}/>
                      </button>
                      <i data-group={marker} aria-hidden="true"/>
                      <button className="resource-name" disabled={!rows.length} title={session ? session.topic+' / '+name : name}
                        onClick={session ? () => {changeOpen(false); openSession(key,session.space);} : toggle}>
                        <b>{name}</b>
                      </button>
                      <small>({rows.length})</small>
                    </span>
                    <span>{percent(cpu)}</span><span>{memory(rss_kib)}</span>
                  </div>
                  {show && rows.map(row => <ProcessRow key={row.pid} row={row}
                    beginStop={() => {if (!stopping) {setStopError(''); setSelection({row});}}}/>)}
                </section>;
              })}
            </div>
            {!selection && <footer className="resource-summary">
              <span>{uiText('resourceTotals',{sessions:Object.keys(sample.sessions).length,processes:sample.processes.length})}</span>
              <Menu.Root>
                <Menu.Trigger>{modes[mode]}<ChevronDown size={13}/></Menu.Trigger>
                <Menu.Portal container={document.querySelector('.workspace-app')}>
                  <Menu.Positioner className="base-positioner" side="top" align="end" sideOffset={4}>
                    <Menu.Popup className="agent-picker-menu base-popup">
                      {(Object.keys(modes) as Mode[]).map(value =>
                        <Menu.Item key={value} nativeButton render={<button type="button"/>}
                          onClick={() => {setExpanded({}); setMode(value);}}>
                          {modes[value]}{mode === value && <Check size={14}/>}
                        </Menu.Item>)}
                    </Menu.Popup>
                  </Menu.Positioner>
                </Menu.Portal>
              </Menu.Root>
            </footer>}
            {stopError && <p role="alert">{stopError}</p>}
            {selection && <footer>
              <b>{selection.row.name}</b><small>{selection.row.pid}</small>
              <button disabled={stopping} onClick={()=>setSelection(undefined)}>{uiText('cancelEdit')}</button>
              <button disabled={stopping} onClick={()=>void stop(selection)}>
                {stopping && <LoaderCircle className="spin" size={13}/>}
                {uiText(selection.force ? 'forceProcess' : 'stopProcess')}
              </button>
            </footer>}
          </>}
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}
