// From desktop: ./node_modules/.bin/electron tests/terminal-images.electron.cjs
const {app, BrowserWindow} = require('electron');
const {buildSync} = require('esbuild');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cala-images-'));
app.setPath('userData', dir);

async function check() {
  const term = new Terminal({cols: 40, rows: 10});
  term.open(document.body);
  const disposeImages = loadTerminalImages(term);
  const write = data => new Promise(resolve => term.write(data, resolve));
  const show = data => write('\x1b]1337;File=inline=1;width=32px:' + data + '\x07\r\n');
  const source = document.createElement('canvas');
  source.width = source.height = 32;
  const ctx = source.getContext('2d');
  ctx.fillStyle = 'lime';
  ctx.fillRect(0, 0, 32, 32);
  const png = source.toDataURL().split(',')[1];
  const replies = [];
  term.onData(data => replies.push(data));
  const kitty = (args, data = '') => '\x1b_G' + args + ';' + data + '\x1b\\';
  // The graphics response must arrive before DA1 ends capability discovery.
  await write(kitty('i=31,s=1,v=1,a=q,t=d,f=24','AAAA') + '\x1b]1337;Capabilities\x1b\\\x1b[c');
  if (replies[0] !== kitty('i=31','OK') || !replies.at(-1)?.includes(';4;')) throw Error('Probe: ' + JSON.stringify(replies));
  const frame = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const pixel = () => document.querySelector('.xterm-image-layer-top')?.getContext('2d').getImageData(3,3,1,1).data;
  await write('\x1b[?1049h');
  const chunks = kitty('a=T,f=100,i=42,q=2,C=1,c=4,r=2,m=1', png.slice(0,64)) + kitty('q=2,m=0',png.slice(64));
  for (let i=0; i<chunks.length; i+=17) await write(new TextEncoder().encode(chunks.slice(i,i+17)));
  await frame();
  if (pixel()?.[1] !== 255 || term.buffer.active.cursorY || term.buffer.active.cursorX) throw Error('Kitty chunked PNG or cursor');
  await write('\x1b_Ga=d,d=I,i=42,q=2\x1b\\');
  await frame();
  if (pixel()?.[3]) throw Error('Kitty delete');
  await write('\x1b[H\x1bPq#1;2;100;0;0#1!12~\x1b\\');
  await frame();
  if (pixel()?.[0] !== 255) throw Error('Missing SIXEL');
  await write('\x1b[?1049l');
  await show(png);
  await show(source.toDataURL('image/jpeg').split(',')[1]);
  const top = term.buffer.active.cursorY;
  // Two 120 ms frames, red and blue.
  await show('R0lGODlhIAAgAPAAAP8AAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQADAAAACwAAAAAIAAgAAACHoSPqcvtD6OctNqLs968+w+G4kiW5omm6sq27gubBQAh+QQADAAAACwAAAAAIAAgAIAAAP8AAAACHoSPqcvtD6OctNqLs968+w+G4kiW5omm6sq27gubBQA7');
  const colors = new Set();
  for (let i = 0; i < 40; i++) {
    await new Promise(resolve => setTimeout(resolve, 40));
    const layer = document.querySelector('.xterm-image-layer-top');
    if (!layer) continue;
    const pixel = row => layer.getContext('2d').getImageData(3, Math.round(row * layer.height / term.rows) + 3, 1, 1).data;
    if (top < 2 || pixel(0)[1] < 245 || pixel(top / 2)[1] < 245) throw Error('Missing PNG or JPEG');
    colors.add(pixel(top).join(','));
    if (colors.has('255,0,0,255') && colors.has('0,0,255,255')) break;
  }
  if (!colors.has('255,0,0,255') || !colors.has('0,0,255,255')) throw Error('GIF frames: ' + [...colors]);
  await write('\x1bcOK');
  if (!term.buffer.active.getLine(0).translateToString(true).startsWith('OK')) throw Error('Output after reset');
  disposeImages();
  term.dispose();
}

app.whenReady().then(async () => {
  const win = new BrowserWindow({show: false, webPreferences: {backgroundThrottling: false}});
  const js = buildSync({stdin: {contents: `
    import {Terminal} from '@xterm/xterm';
    import {loadTerminalImages} from './src/desktop/session/terminalImages';
    window.check = ${check};
  `, resolveDir: process.cwd()}, bundle: true, write: false}).outputFiles[0].text;
  const file = path.join(dir, 'test.html');
  fs.writeFileSync(file, '<!doctype html><style>' + fs.readFileSync('node_modules/@xterm/xterm/css/xterm.css') + '</style><body>');
  await win.loadFile(file);
  await win.webContents.executeJavaScript(js + '\nwindow.check()');
  console.log('Kitty probe, chunked PNG, delete, SIXEL, iTerm PNG/JPEG, animated GIF and reset passed');
  app.exit(0);
}).catch(error => {console.error(error); app.exit(1)});
