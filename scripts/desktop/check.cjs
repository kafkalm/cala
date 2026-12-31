// Formal comparison uses the pinned Electron baseline. Daily runs target GPUI alone.
// node scripts/desktop/check.cjs drafts/topic creation/pending side
// node scripts/desktop/check.cjs --compare [group | group/case ...]  (no filters = all)
const fs=require('node:fs');
const path=require('node:path');
const crypto=require('node:crypto');
const {spawnSync}=require('node:child_process');
const root=path.resolve(__dirname,'../..');
const tests={
  agents:'accounts screens registration unavailable launch models tiers offers provider components compact',
  setup:'',
  'install-info':'',
  connectors:'',
  feishu:'',
  'native-agents':'',
  board:'',
  surfaces:'empty sidebar home settings device form tools focus',
  topic:'heading counts titleTip disclosure slide background menu rename sources paging changes drag command directory',
  messaging:'queue steer prediction completions recall streaming streamChart streamImages slowRestore slowSteer slowReceipt receipt steerReceipt attachmentReceipt',
  configuration:'change wide keys retry tiers extended reviewer context',
  requests:'question approval approvalKey expired secret',
  connection:'default picker',
  reading:'review links hover',
  bubble:'',
  history:'default reduced retry latest first collapsed streaming',
  fullscreen:'rail tools preferences display search',
  rail:'directory',
  attachments:'default only',
  drafts:'topic answers secret scope modes held',
  creation:'discussion fork twenty retry files draft pending pendingRejected rejected taskUpload raceUpload uploadRetry runRetry replaceFile',
  side:'',
  related:'fork cutoff split filePending',
  race:'checks routing adopt pending twenty reverse keyboard sheet recall',
  story:'docLinks context compactError largeText photos chart wide pdfclose paths html review shift lookup artwork manual flow flowError conflict artifacts log plan detail browser process code selection blocks paragraphs image diagram',
  visual:'',
  tools:'fileDrop filePreferences fileActions fileTransfer folderSearch resize syntax hunks diffSelection limit reader files web terminal completion references failedLinks split scrollback reflow close narrow',
  terminal:'images folder',
  bot:'summary markup multiple zone version stream paging anchoring unread client navigate reveal moved created empty work respond delivery schedules remove memory lists cancelQuestion',
  schedules:'project sources botInterval sessionInterval queue crossSpace archivedTarget',
  recent:'',
  monitor:'meters notices unread related',
  archive:'scenes paging retention purge',
  'history-actions':'single tree history',
  search:'screens quick list message repeated',
  preferences:'short general keys send composition panes lifecycle access languages',
  navigation:'organization space projects clone rail dialogs',
  workspace:'space project extensions install dialogs',
  host:'',
  remote:'receipt retry mesh restore reconnect',
  devices:'disk offline direct mesh invitation editors',
  resources:'monitor stop quota',
  statistics:'scenes ledger scope',
  radar:'screens sources decision paging analysis',
};
const all=Object.entries(tests).flatMap(([group,options])=>options.split(' ').map(s=>s?group+'/'+s:group));
// These features arrived after the pinned Electron baseline. Their main
// reference captures use the matching Core and renderer, outside --compare.
const macNative=all.concat('git-graph','connection/startup','fork-turn/case','forward/draft','forward/send','forward/create',
  'forward/excerpt','forward/start','forward/queue','forward/upload','forward-list/many',
  'rail/terminal','topic/cardScroll','story/chartInput','drafts/storage','creation/storage','creation/destination','forward/vanished','forward/reminder');
// Linux capture supports input and state assertions. AppKit commands and
// Metal scene snapshots require macOS. Linux screenshots use linux-check.sh.
const linuxNative=new Set([
  'topic/disclosure','topic/command','requests/secret','drafts/topic','drafts/scope',
  'creation/pending','creation/pendingRejected','creation/rejected','creation/taskUpload',
  'creation/raceUpload','creation/uploadRetry','creation/runRetry','creation/replaceFile',
  'side','drafts/storage','creation/storage','creation/destination','preferences/panes',
  'remote/receipt','remote/restore','remote/reconnect',
  'devices/invitation','statistics/scope',
]);
const matches=(test,id)=>test===id||test.startsWith(id+'/');

function plan(args,input=process.env,platform=process.platform){
  const native=!args.includes('--compare');
  if(!native&&args.includes('--native'))throw Error('--native and --compare are mutually exclusive.');
  const list=args.includes('--list');
  const wanted=args.filter(arg=>arg!=='--native'&&arg!=='--compare'&&arg!=='--list');
  const available=!native?all:platform==='darwin'?macNative:all.filter(id=>linuxNative.has(id));
  if(native){
    if(input.REFERENCE||input.REFERENCE_ONLY||input.CALA_TEST_BASELINE||wanted.includes('--reference'))
      throw Error('--native cannot be combined with Electron reference or baseline options.');
    if(!wanted.length&&!list)throw Error('--native requires explicit cases. See --native --list.');
  }
  for(const id of wanted){
    if(native&&id==='scrollbar')throw Error('scrollbar compares GPUI and Electron. Run scrollbar-test.cjs with both clients.');
    if(!(native?macNative:all).some(t=>matches(t,id)))throw Error('Unknown case '+id);
    const example=available.find(t=>matches(t,id));
    if(!example)throw Error(id+' requires macOS in the native runner. See --native --list.');
    if(native&&example!==id)throw Error('--native requires an explicit case, for example '+example);
  }
  const selected=available.filter(id=>!wanted.length||wanted.some(f=>matches(id,f)));
  // Always isolate logs, screenshots and checks, even with the same output override.
  const target=native?path.resolve(root,input.CALA_TEST_OUTPUT||'.cala/qa','native')
                     :path.resolve(root,input.CALA_TEST_OUTPUT||'.cala/qa/acceptance');
  const profile=input.PROFILE||(native?'debug':'release');
  const env={...input,CALA_TEST_OUTPUT:target,PROFILE:profile};
  for(const key of ['SETUP','EMPTY','THEME','TURNS','REFERENCE','REFERENCE_ONLY','NATIVE_ONLY','CALA_TEST_DESKTOP_TIERS','CALA_DESKTOP_BENCH'])delete env[key];
  if(native){
    env.NATIVE_ONLY='1';
    if(platform==='darwin')env.CALA_TEST_AX??='1';
  }
  return {native,list,selected,target,profile,env};
}

const sha=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
function capturePassed(status,lines){
  // A stale case name can leave the driver loop empty and still exit 0.
  // capture.rs prints mode= when the window opens. Electron prints thin=.
  return status===0&&lines.some(line=>/^scrollbars overlay=(true|false) mode=/.test(line))
    &&!lines.some(line=>line.startsWith('ASSERT FAILED'));
}
function run({native,list,selected,target,profile,env}){
  if(list)return console.log(selected.join('\n'));
  const capture=path.join(root,'target',profile,'examples','capture');
  const core=path.join(root,'target',profile,'cala-core');
  const baseline=native?null:require('./baseline.cjs').baseline;
  const source=baseline?.(profile);
  const versions=native?{mode:'native',capture:sha(capture),core:sha(core)}
                       :{capture:sha(capture),core:source.core,source};
  const logdir=path.join(target,'logs');
  fs.mkdirSync(logdir,{recursive:true});
  const dest=path.join(target,'checks.json');
  const data=fs.existsSync(dest)?JSON.parse(fs.readFileSync(dest,'utf8')):{schema:1,tests:{}};
  if(Object.values(data.tests).some(record=>(record.mode==='native')!==native))
    throw Error('Native and baseline checks cannot share '+dest+'. Choose a different CALA_TEST_OUTPUT.');
  let errors=0;
  for(const [i,id] of selected.entries()){
    const [group,key]=id.split('/');
    const file=path.join(__dirname,group+'-test.cjs');
    const log=path.join(logdir,id.replace('/','-')+'.log');
    const old=data.tests[id];
    // Keep a machine-readable cause without publishing the log (it can
    // contain a temporary pairing address). This happens before the app starts.
    const setupError=old && !old.ok && fs.existsSync(log) &&
      /Error: topics\/start .*failed to read [^\n]*worktrees\/[^\n]*\/commondir:/.test(fs.readFileSync(log,'utf8'));
    const started=new Date();
    const out=fs.openSync(log,'w',0o600);
    const command=[file];
    if(key&&key!=='default')command.push(key);
    const task=spawnSync(process.execPath,command,{cwd:root,env,stdio:['ignore',out,out]});
    fs.closeSync(out);
    const lines=fs.readFileSync(log,'utf8').split('\n');
    const ok=capturePassed(task.status,lines);
    const screens=lines.flatMap(x=>x.match(/^scene .*\/native-(.+)\.png \d+x\d+/)?.slice(1)||[]);
    const seconds=Number(((Date.now()-started)/1000).toFixed(2));
    const record={profile,...versions,driver:sha(file),started:started.toISOString(),seconds,ok,screens};
    const retries=lines.filter(line=>line==='RETRY fixture git-worktree-commondir').length;
    if(retries)record.seedRetries=retries;
    const overlays=lines.filter(s=>s.startsWith('scrollbars overlay=')).map(s=>s.startsWith('scrollbars overlay=true'));
    if(overlays.length)record.overlay=[...new Set(overlays)];
    const trees=lines.filter(l=>l==='native accessibility 1').length;
    if(trees)record.accessibilityWindows=trees;
    const focus=lines.filter(l=>l.startsWith('active ')).map(l=>l.startsWith('active true'));
    if(focus.length)record.focus=focus;
    if(old)record.previous=[...(old.previous||[]),{started:old.started,ok:old.ok,capture:old.capture,seedRetries:old.seedRetries,
      ...(setupError ? {failure:'git-worktree-commondir'} : {})}];
    data.tests[id]=record;
    fs.writeFileSync(dest+'.tmp',JSON.stringify(data,null,2)+'\n');
    fs.renameSync(dest+'.tmp',dest);
    console.log('['+(i+1)+'/'+selected.length+']',ok?'PASS':'FAIL',id,seconds+'s',ok?'':path.relative(root,log));
    if(!ok)errors++;
    if(task.signal)throw Error('Interrupted '+id);
  }
  console.log(selected.length-errors+'/'+selected.length,'passed');
  if(native){
    if(sha(core)!==versions.core)throw Error('Core changed during run. Repeat after building.');
  }else{
    require('node:assert/strict').deepEqual(baseline(profile),source,'Baseline changed during capture');
  }
  if(sha(capture)!==versions.capture)throw Error('Binary changed during run. Repeat after building.');
  if(errors)process.exitCode=1;
}

module.exports={plan,capturePassed};
if(require.main===module){
  try{run(plan(process.argv.slice(2)))}
  catch(error){console.error(error.message);process.exitCode=1}
}
