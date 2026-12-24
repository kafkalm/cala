// From desktop: ./node_modules/.bin/electron tests/terminal-links.electron.cjs
const {app,BrowserWindow} = require('electron');
const {buildSync} = require('esbuild');
const fs = require('node:fs');
const path = require('node:path');
const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(),'cala-links-'));
app.setPath('userData',dir);

async function check() {
  const term = new Terminal({cols:32,rows:10});
  term.open(document.body);
  const write = data => new Promise(resolve=>term.write(data,resolve));
  const targets = [];
  let cwd;
  installTerminalLinks(term,dir=>cwd=dir,(_,value)=>targets.push(value))({cwd:'/work',home:'/Users/me'});
  const url = 'https://example.org/long/path?a=1&b=2';
  await write('中文 ('+url+').\r\nsrc/a.ts:42:9\r\n');
  await write('\x1b]1337;CurrentDir=/work/sub\x07"my file.md"\r\n');
  await write('\x1b]7;file:///work/new%20dir\x07../README.md ~/x.txt\r\nlocalhost:3000/test');
  await write('\r\n\x1b]8;;file:///work/test.ts#L7\x07source\x1b]8;;\x07\r\n地址：https://example.org/。');
  if (cwd!=='/work/new dir') throw Error(cwd);
  const screen = document.querySelector('.xterm-screen');
  const box = screen.getBoundingClientRect();
  function click(x,y) {
    for (const type of ['mousemove','mousedown','mouseup']) {
      screen.dispatchEvent(new MouseEvent(type,{bubbles:true,clientX:box.left+(x-.5)*box.width/term.cols,clientY:box.top+(y-.5)*box.height/term.rows}));
    }
  }
  click(1,2);
  click(3,3);
  click(3,4);
  click(3,5);
  click(15,5);
  click(4,6);
  click(2,7);
  click(9,8);
  if (targets[6]?.location?.line!==7 || targets[7]!=='https://example.org/' || targets[0]!==url || targets[1]?.path!=='/work/src/a.ts' || targets[1]?.location.line!==42 ||
      targets[2]?.path!=='/work/sub/my file.md' || targets[3]?.path!=='/work/README.md' ||
      targets[4]?.path!=='/Users/me/x.txt' || targets[5]!=='http://localhost:3000/test')
    throw Error(JSON.stringify(targets));
  term.dispose();
}

app.whenReady().then(async()=>{
  const win = new BrowserWindow({show:false,webPreferences:{backgroundThrottling:false}});
  const js = buildSync({stdin:{contents:`
    import {Terminal} from '@xterm/xterm';
    import {installTerminalLinks} from './src/desktop/session/terminalLinks';
    window.check = ${check};
  `,resolveDir:process.cwd()},bundle:true,write:false}).outputFiles[0].text;
  const file = path.join(dir,'test.html');
  fs.writeFileSync(file,'<!doctype html><style>'+fs.readFileSync('node_modules/@xterm/xterm/css/xterm.css')+'</style><body>');
  await win.loadFile(file);
  await win.webContents.executeJavaScript(js+'\nwindow.check()');
  console.log('PASS terminal clicks, wrapping, line numbers, cwd history and home');
  app.exit(0);
}).catch(error=>{console.error(error);app.exit(1)});
