// From desktop, after cargo build -p cala-core: ./node_modules/.bin/electron tests/terminal-completion.electron.cjs
const {app,BrowserWindow}=require('electron');
const {buildSync}=require('esbuild');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {setTimeout:delay}=require('node:timers/promises');
const dir=fs.mkdtempSync(path.join(require('node:os').tmpdir(),'cala-completion-'));
app.setPath('userData',path.join(dir,'profile'));
const token=crypto.randomUUID();
let core;

async function check(){
  fs.writeFileSync(path.join(dir,'.zshrc'),"PROMPT='test> '\ncd -- \"$ZDOTDIR\"\n");
  if(process.env.CALA_TEST_PLUGINS) {
    for(const plugin of ['zsh-autosuggestions','zsh-syntax-highlighting'])
      fs.appendFileSync(path.join(dir,'.zshrc'),`source "$TEST_ZSH_PLUGINS/${plugin}/${plugin}.zsh"\n`);
  }
  fs.mkdirSync(path.join(dir,'中文 docs'));
  for(let i=0;i<80;i++)fs.writeFileSync(path.join(dir,'example-'+String(i).padStart(3,'0')+'.md'),'');
  fs.writeFileSync(path.join(dir,'中文 docs','notes.md'),'test');
  const git=(...args)=>execFileSync('git',args,{cwd:dir});
  git('init','-q');
  git('-c','user.name=Test','-c','user.email=test@example.org','commit','--allow-empty','-qm','initial');
  git('branch','feature/real-branch');
  core=spawn('../target/debug/cala-core',[],{env:{...process.env,TEST_ZSH_PLUGINS:process.env.CALA_TEST_PLUGINS,SHELL:'/bin/zsh',ZDOTDIR:dir,
    CALA_DATA_DIR:path.join(dir,'core'),CALA_TOKEN:token,CALA_LISTEN:'127.0.0.1:0'}});
  let base;
  for await(const line of require('node:readline').createInterface({input:core.stderr})){
    const match=line.match(/listening on (\S+)/);
    if(match){base='http://'+match[1];break}
  }
  const ticket=await (await fetch(base+'/v1/terminal',{method:'POST',headers:{Authorization:'Bearer '+token}})).json();
  const win=new BrowserWindow({show:false,width:820,height:460,webPreferences:{backgroundThrottling:false}});
  const wc=win.webContents;
  const file=path.join(dir,'terminal.html');
  const css=['node_modules/@xterm/xterm/css/xterm.css','src/desktop/session/sessionTerminal.css','src/desktop/session/terminalCompletion.css'].map(f=>fs.readFileSync(f,'utf8')).join('\n');
  fs.writeFileSync(file,'<!doctype html><meta charset="utf-8"><style>*{box-sizing:border-box}body{margin:0;color:#ccc;background:#191d25;font:13px system-ui}#root{display:flex;height:100vh}'+css+'</style><div id="root"></div>');
  await win.loadFile(file);
  wc.debugger.attach();await wc.debugger.sendCommand('Emulation.setFocusEmulationEnabled',{enabled:true});
  const js=buildSync({stdin:{resolveDir:process.cwd(),loader:'tsx',contents:`
    import {createRoot} from 'react-dom/client';
    import {SessionTerminal} from './src/desktop/session/SessionTerminal';
    const api=async()=>({path:${JSON.stringify(base+ticket.path)}});
    createRoot(document.getElementById('root')).render(<SessionTerminal active dark scheme="auto" api={api}/>);
  `},bundle:true,write:false,jsx:'automatic',define:{'process.env.NODE_ENV':'"production"'}}).outputFiles[0].text;
  await wc.executeJavaScript(js);
  const read=expr=>wc.executeJavaScript(expr);
  async function until(expr){
    for(let i=0;i<100;i++){if(await read(expr))return;await delay(40)}
    if(process.env.CALA_TEST_CAPTURE)fs.writeFileSync(path.join(process.env.CALA_TEST_CAPTURE,'fail.png'),(await wc.capturePage()).toPNG());
    throw Error('Timeout '+expr+' '+await read('document.body.innerText.slice(-400)'));
  }
  const row=label=>until('Array.from(document.querySelectorAll("[role=option] code")).some(e=>e.textContent==='+JSON.stringify(label)+')');
  const input=async text=>{await read('document.querySelector("textarea").focus()');await wc.insertText(text);await delay(120)};
  const key=async (keyCode,modifiers=[])=>{
    for(const type of ['keyDown','keyUp'])wc.sendInputEvent({type,keyCode,modifiers});
    await delay(100);
  };
  const clear=()=>key('Backspace',['meta']);
  await until('document.activeElement?.tagName==="TEXTAREA" && document.querySelector(".terminal-path")?.innerText.includes("cala-completion")');
  await delay(400);
  await input('gi');
  await row('git');
  await clear();
  await input('git ch');
  await row('checkout');
  if(process.env.CALA_TEST_CAPTURE)fs.writeFileSync(path.join(process.env.CALA_TEST_CAPTURE,'completion.png'),(await wc.capturePage()).toPNG());
  await key('Down');
  await until('document.querySelector("[aria-selected=true] code")?.innerText==="cherry-pick"');
  await key('Up');
  await key('Tab');
  await row('feature/real-branch');
  await key('Escape');
  await until('!document.querySelector("[role=listbox]")');
  await clear();
  await input('git commit --am');
  await row('--amend');
  await clear();
  win.setContentSize(345,255);
  await delay(250);
  await input('cat example-');
  await row('example-031.md');
  await key('Up');
  await until(`document.querySelector('[aria-selected=true] code')?.innerText==='example-031.md'`);
  await until(`(()=>{const r=document.querySelector('[aria-selected=true]').getBoundingClientRect();
    return r.left>=0 && r.right<=innerWidth && r.bottom<=innerHeight && r.top>=0})()`);
  if(process.env.CALA_TEST_CAPTURE)fs.writeFileSync(path.join(process.env.CALA_TEST_CAPTURE,'narrow.png'),(await wc.capturePage()).toPNG());
  await input('079');
  await row('example-079.md');
  await clear();
  await input('npm ins');
  await row('install');
  await clear();
  await input('cargo bu');
  await row('build');
  await clear();
  await input('cd 中');
  await row('中文 docs/');
  await read('document.querySelector("[role=option]").click()');
  await key('Enter');
  await until('document.querySelector(".terminal-path")?.innerText.endsWith("中文 docs")');
  await input('cat no');
  await row('notes.md');
  await clear();
  await input('echo history-ok > check');
  await key('Enter');
  await delay(180);
  const result=path.join(dir,'中文 docs','check');
  fs.unlinkSync(result);
  await input('echo hist');
  await key('Right');
  await key('Enter');
  await delay(250);
  if(fs.readFileSync(result,'utf8').trim()!=='history-ok')throw Error('history prediction');
  win.destroy();
  console.log('PASS real ZLE history, git branch, options, Unicode paths, click, arrows, Tab and Escape');
}
app.whenReady().then(check).then(()=>finish(0),error=>{console.error(error);finish(1)});
function finish(code){
  const exit=()=>{
    fs.rmSync(dir,{recursive:true,force:true});
    app.exit(code);
  };
  if(core?.exitCode===null){
    core.once('exit',exit);
    core.kill();
  }else exit();
}
