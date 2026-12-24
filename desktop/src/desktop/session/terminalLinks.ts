import type {ILink, IMarker, Terminal} from '@xterm/xterm';
import {absolute, fileLink} from '../../shared/session/fileLinks';

export type TerminalFile = NonNullable<ReturnType<typeof fileLink>>;

export function terminalTarget(text: string, cwd: string, home?: string) {
  const url = /^(?:localhost|127\.0\.0\.1|\[::1\]):\d+/i.test(text) ? 'http://' + text : text;
  if (/^https?:\/\//i.test(url)) {
    try { return new URL(url).href; } catch { return; }
  }
  if (/^[a-z][\w+.-]*:(?!\d)/i.test(text) && !/^file:\/\/\//i.test(text) && !/^[a-z]:[\\/]/i.test(text)) return;
  let path = text.replace(/:(\d+)(?::\d+)?$/, '#L$1').replaceAll('\\ ', ' ');
  if (path.startsWith('~/')) {
    if (!home) return;
    path = home + path.slice(1);
  }
  if (!absolute(path) && !/^file:\/\//i.test(path)) {
    if (!cwd || !/(?:\/|\.[a-zA-Z][\w-]*(?:#L\d+)?$|^(?:Makefile|Dockerfile|README|LICENSE)$)/i.test(path)) return;
    path = cwd.replace(/\/$/, '') + '/' + path;
  }
  const file = fileLink(path);
  if (!file || !absolute(file.path)) return;
  const parts: string[] = [];
  for (const part of file.path.split('/')) {
    if (part === '..') parts.pop();
    else if (part && part !== '.') parts.push(part);
  }
  file.path = (file.path.startsWith('/') ? '/' : '') + parts.join('/');
  return file;
}

// xterm coordinates count cells. JS string offsets count UTF-16 units.
export function terminalLinks(term: Terminal, line: number, cwd: string, home: string | undefined,
  open: (event: MouseEvent, target: string | TerminalFile) => void) {
  const buffer = term.buffer.active;
  let row = line - 1;
  const limit = Math.ceil(8192 / term.cols);
  while (row > 0 && buffer.getLine(row)?.isWrapped) {
    if (line - row > limit) return [];
    row--;
  }
  let text = '';
  const cells: {x:number; y:number}[] = [];
  const cell = buffer.getNullCell();
  for (let y = row; y < row + limit; y++) {
    const current = buffer.getLine(y);
    if (!current || (y > row && !current.isWrapped)) break;
    for (let x = 0; x < current.length; x++) {
      current.getCell(x, cell);
      if (!cell.getWidth()) continue;
      const chars = cell.getChars() || ' ';
      for (let i = 0; i < chars.length; i++) cells.push({x:x+1, y:y+1});
      text += chars;
    }
  }
  const links: ILink[] = [];
  const tokens = /"([^"\r\n]+)"|'([^'\r\n]+)'|(?:\\ |[^\s"'<>\x60])+/gu;
  for (const match of text.matchAll(tokens)) {
    const quoted = match[1] ?? match[2];
    const raw = quoted ?? match[0].replace(/^.*?：(?=https?:\/\/|localhost:|\/)/i, '').replace(/^[([{，。]+/, '').replace(/^(?:\w+|--[\w-]+)=/, '');
    let value = raw.replace(/[.,;:!?，。；：！？]+$/u, '');
    for (const [left,right] of ['()', '[]', '{}']) {
      let extra = value.split(right).length - value.split(left).length;
      while (extra-- > 0 && value.endsWith(right)) value = value.slice(0,-1);
    }
    const target = terminalTarget(value, cwd, home);
    if (!target) continue;
    const start = match.index! + match[0].indexOf(raw);
    const range = {start:cells[start], end:cells[start + value.length - 1]};
    if (range.start.y <= line && range.end.y >= line)
      links.push({text:value, range, activate:event => open(event,target)});
  }
  return links;
}

export function installTerminalLinks(term: Terminal, changeDirectory: (path:string)=>void,
  open: (event:MouseEvent, target:string|TerminalFile)=>void) {
  let base = '', home: string | undefined;
  const history = new Map<IMarker,string>();
  function directory(path:string) {
    if (!absolute(path)) return false;
    if (cwd(Infinity) === path) return true;
    const marker = term.registerMarker();
    history.set(marker,path);
    marker.onDispose(()=>{
      base = path;
      history.delete(marker);
    });
    changeDirectory(path);
    return true;
  }
  term.parser.registerOscHandler(1337, data => data.startsWith('CurrentDir=') && directory(data.slice(11)));
  term.parser.registerOscHandler(7, data => {
    try { return data.startsWith('file://') && directory(decodeURIComponent(new URL(data).pathname)); }
    catch { return false; }
  });
  function cwd(line:number) {
    let path = base;
    if (term.buffer.active.type === 'alternate') line = Infinity;
    for (const [marker,dir] of history) {
      if (marker.line >= line) break;
      path = dir;
    }
    return path;
  }
  term.options.linkHandler = {allowNonHttpProtocols:true, activate(event,text,range) {
    if (!/^(?:https?:\/\/|file:\/\/\/)/i.test(text)) return;
    const target = terminalTarget(text,cwd(range.start.y),home);
    if (target) open(event,target);
  }};
  term.registerLinkProvider({provideLinks(line,callback) {
    callback(terminalLinks(term,line,cwd(line),home,open));
  }});
  return (info:{cwd:string; home?:string}) => {
    base = info.cwd;
    home = info.home;
  };
}
