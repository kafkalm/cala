// After cargo build -p cala-core, run node --test desktop/tests/terminal-completion.browser.cjs
const {test}=require('node:test');
const {once}=require('node:events');
const {desktop,openPage}=require('./browser-page.cjs');
const {isolated}=require('../../scripts/desktop/core.cjs');
const {buildSync}=require('esbuild');
const fs=require('node:fs');
const path=require('node:path');
const {spawn,execFileSync}=require('node:child_process');
const {setTimeout:delay}=require('node:timers/promises');

test('real ZLE history, git branch, options, Unicode paths, click, arrows, Tab and Escape', async t => {
  const page=await openPage(t,{width:820,height:460});
  await isolated(async ({root,dir:workspace,env})=>{
    const dir=path.join(workspace,'cala-completion');
    fs.mkdirSync(dir);
    setup(dir);
    const binary=path.join(root,'target',process.env.PROFILE||'debug','cala-core');
    const core=spawn(binary,[],{cwd:dir,env:{...env,TEST_ZSH_PLUGINS:process.env.CALA_TEST_PLUGINS,SHELL:'/bin/zsh',ZDOTDIR:dir}});
    const done=once(core,'close');
    try{
      let base;
      for await(const line of require('node:readline').createInterface({input:core.stderr})){
        const match=line.match(/listening on (\S+)/);
        if(match){base='http://'+match[1];break}
      }
      core.stderr.resume();
      if(!base)throw Error('Isolated Core startup failed');
      const response=await fetch(base+'/v1/terminal',{method:'POST',headers:{Authorization:'Bearer '+env.CALA_TOKEN}});
      if(!response.ok)throw Error('Terminal ticket: '+response.status);
      const ticket=await response.json();
      await check(page,dir,base+ticket.path);
    } finally {
      core.kill();
      await done;
    }
  });
});

function setup(dir){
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
}

async function check(page,dir,socket){
  const css=['node_modules/@xterm/xterm/css/xterm.css','src/desktop/session/sessionTerminal.css','src/desktop/session/terminalCompletion.css'].map(f=>fs.readFileSync(path.join(desktop,f),'utf8')).join('\n');
  await page.setContent('<!doctype html><meta charset="utf-8"><style>*{box-sizing:border-box}body{margin:0;color:#ccc;background:#191d25;font:13px system-ui}#root{display:flex;height:100vh}'+css+'</style><div id="root"></div>');
  const js=buildSync({stdin:{resolveDir:desktop,loader:'tsx',contents:`
    import {createRoot} from 'react-dom/client';
    import {SessionTerminal} from './src/desktop/session/SessionTerminal';
    const api=async()=>({path:${JSON.stringify(socket)}});
    createRoot(document.getElementById('root')).render(<SessionTerminal active dark scheme="auto" api={api}/>);
  `},bundle:true,write:false,jsx:'automatic',define:{'process.env.NODE_ENV':'"production"'}}).outputFiles[0].text;
  await page.evaluate(js);
  const read=expr=>page.evaluate(expr);
  async function capture(name){
    if(process.env.CALA_TEST_CAPTURE)await page.screenshot({path:path.join(process.env.CALA_TEST_CAPTURE,name+'.png')});
  }
  async function until(expr){
    for(let i=0;i<100;i++){if(await read(expr))return;await delay(40)}
    await capture('fail');
    throw Error('Timeout '+expr+' '+await read('document.body.innerText.slice(-400)'));
  }
  const row=label=>until('Array.from(document.querySelectorAll("[role=option] code")).some(e=>e.textContent==='+JSON.stringify(label)+')');
  const input=async text=>{await read('document.querySelector("textarea").focus()');await page.keyboard.insertText(text);await delay(120)};
  const key=async keyCode=>{
    await page.keyboard.press(keyCode);
    await delay(100);
  };
  const clear=()=>key('Meta+Backspace');
  await until('document.activeElement?.tagName==="TEXTAREA" && document.querySelector(".terminal-path")?.innerText.includes("cala-completion")');
  await delay(400);
  await input('gi');
  await row('git');
  await clear();
  await input('git ch');
  await row('checkout');
  await capture('completion');
  await key('ArrowDown');
  await until('document.querySelector("[aria-selected=true] code")?.innerText==="cherry-pick"');
  await key('ArrowUp');
  await key('Tab');
  await row('feature/real-branch');
  await key('Escape');
  await until('!document.querySelector("[role=listbox]")');
  await clear();
  await input('git commit --am');
  await row('--amend');
  await clear();
  await page.setViewportSize({width:345,height:255});
  await delay(250);
  await input('cat example-');
  await row('example-031.md');
  await key('ArrowUp');
  await until(`document.querySelector('[aria-selected=true] code')?.innerText==='example-031.md'`);
  await until(`(()=>{const r=document.querySelector('[aria-selected=true]').getBoundingClientRect();
    return r.left>=0 && r.right<=innerWidth && r.bottom<=innerHeight && r.top>=0})()`);
  await capture('narrow');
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
  await key('ArrowRight');
  await key('Enter');
  await delay(250);
  if(fs.readFileSync(result,'utf8').trim()!=='history-ok')throw Error('history prediction');
}
