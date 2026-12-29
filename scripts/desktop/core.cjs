// Boot a private real Core. No existing database, workspace or user GUI is touched.
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const os = require('node:os');
const { randomUUID } = require('node:crypto');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { createInterface } = require('node:readline');
const { seed, until } = require('../readme/workspace.cjs');
const root = path.resolve(__dirname, '../..');
const out = path.resolve(root,process.env.CALA_TEST_OUTPUT||'.cala/qa');
async function isolated(callback) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(),'cala-native-'));
  fs.mkdirSync(out,{recursive:true});
  // A separate database alone does not isolate CLI account discovery.
  const home = path.join(dir,'home');
  fs.mkdirSync(home);
  // Stabilize PTY input across independent worktrees. A stock zsh prompt contains
  // the login name and a random 3–7 character directory. Keep the narrow split’s
  // wrap boundary under test with the same 25-column prompt on both sides.
  fs.writeFileSync(path.join(home,'.zshrc'),"PROMPT='cala@desktop workspace %# '\n");
  const env = {...process.env,HOME:home,CALA_GLOBAL_SHORTCUTS:"0",XDG_CONFIG_HOME:path.join(home,'.config'),CODEX_HOME:path.join(home,'.codex'),
    CLAUDE_CONFIG_DIR:path.join(home,'.claude'),CALA_LISTEN:'127.0.0.1:0',CALA_PAIR_URL:'http://127.0.0.1:0', CALA_DEVICE_NAME:process.platform==='linux'?'Linux':'Mac-mini.local',
    CALA_TEST_BOT_THREAD:path.join(dir,"test-thread"),CALA_TOKEN:randomUUID(),CALA_DATA_DIR:path.join(dir,'data'),CALA_CODEX_BIN:path.join(root,'scripts/fixtures/codex.py'),CALA_TEST_README:'1'};
  delete env.CALA_URL;
  for(const k of ['CALA_CLI_DIR','CALA_ROLE','OPENAI_API_KEY','ANTHROPIC_API_KEY','ANTHROPIC_AUTH_TOKEN','CLAUDE_CODE_OAUTH_TOKEN','GEMINI_API_KEY'])delete env[k];
  try {
    return await callback({dir,env,out,root,until});
  } finally {
    fs.rmSync(dir,{recursive:true,force:true,maxRetries:5,retryDelay:100});
  }
}
async function withCore(callback, retrySeed = true) {
  const retry = await isolated(async({dir,env})=>{
    if(process.env.CALA_DESKTOP_BENCH){
      // Load the extra protocol transcript only in this temporary peer.
      const fixtures=path.join(root,'scripts/fixtures');
      const original=fs.readFileSync(env.CALA_CODEX_BIN,'utf8');
      const extra=fs.readFileSync(path.join(__dirname,'long.py'),'utf8');
      env.CALA_TEST_APP_ICON=path.join(root,'assets/desktop/cala.png');
      env.CALA_CODEX_BIN=path.join(dir,'codex.py');
      const code=original.replace("sys.dont_write_bytecode = True",
        "sys.dont_write_bytecode=True\nsys.path.insert(0,"+JSON.stringify(fixtures)+")\n"+extra+"\n")
        .replace("        if os.getenv('CALA_TEST_README'):","        if transcript(prompt,thread,turn,complete,event): continue\n        if os.getenv('CALA_TEST_README'):");
      fs.writeFileSync(env.CALA_CODEX_BIN,code,{mode:0o755});
    }
    const core = spawn(path.join(root,'target',process.env.PROFILE||'debug','cala-core'),[],{cwd:dir,env,stdio:['ignore','ignore','pipe']});
    const done = once(core,'close');
    try {
      for await (const line of createInterface({input:core.stderr})) {
        const addr=line.match(/listening on (\S+)/);
        if(addr){env.CALA_URL='http://'+addr[1];break}
      }
      core.stderr.resume();
      if(!env.CALA_URL?.startsWith('http://127.0.0.1:')) throw Error('Isolated Core startup failed');
      const api=async(route,body,method=body?'POST':'GET')=>{
        const r=await fetch(env.CALA_URL+'/v1/'+route,{method,headers:{Authorization:'Bearer '+env.CALA_TOKEN,'Content-Type':'application/json'},body:body?JSON.stringify(body):undefined});
        if(!r.ok)throw Error(route+' '+await r.text());
        return r.json();
      };
      if(!process.env.EMPTY){
        try {
          await seed(dir,api,zh=>zh);
        } catch (err) {
          // Concurrent git worktree add can see a sibling's empty commondir.
          // Discard this fixture before starting a client. Never replay its actions.
          if(!retrySeed || !/^topics\/start .*failed to read [^\n]*worktrees\/[^\n]*\/commondir:/.test(err.message))throw err;
          console.warn('RETRY fixture git-worktree-commondir');
          return true;
        }
      }
      await callback({dir,env,out,api,root,until,corePid:core.pid});
    } finally {
      core.kill();
      await done;
    }
  });
  if(retry)await withCore(callback,false);
}
// NSArgumentDomain applies to this launch only. Never write system defaults.
function scrollbarArgs(){
  const preference=process.env.CALA_TEST_SCROLLBARS;
  if(!preference||process.platform!=='darwin')return [];
  if(!['Always','WhenScrolling'].includes(preference))throw Error('Unexpected AppleShowScrollBars value');
  return ['-AppleShowScrollBars',preference];
}
// Forward to the real Core. A test may discard an acknowledged response.
async function through(a, drop, run) {
  let failure;
  const proxy = http.createServer((request, response) => {
    const forward = http.request(new URL(request.url, a.env.CALA_URL),
      {method: request.method, headers: request.headers}, async incoming => {
        let discard;
        try { discard = await drop(request, incoming.statusCode); }
        catch (error) { failure ??= error; discard = true; }
        if (discard) {
          incoming.resume();
          incoming.once('end', () => response.destroy());
        } else {
          response.writeHead(incoming.statusCode, incoming.headers);
          incoming.pipe(response);
        }
      });
    forward.on('error', () => response.destroy());
    request.pipe(forward);
  });
  proxy.listen(0, '127.0.0.1');
  await once(proxy, 'listening');
  try {
    await run({...a, env: {...a.env, CALA_URL:'http://127.0.0.1:' + proxy.address().port}});
  } finally {
    proxy.close();
    proxy.closeAllConnections();
    if (failure) throw failure;
  }
}

module.exports = {withCore,isolated,scrollbarArgs,through};
