const {test}=require('node:test');const assert=require('node:assert/strict');
const esbuild=require('esbuild');
function cache(){const code=esbuild.buildSync({entryPoints:[require('node:path').join(__dirname,'../src/features/session/eventCache.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;const m={exports:{}};new Function('module','exports',code)(m,m.exports);return m.exports}
test('task switches reuse cursor and rich events, executor caches are isolated',async()=>{
 const {readTaskEvents}=cache(),calls=[];const rows=[{id:1,task_id:'a',kind:'file.opened',payload:{path:'report.pdf'}},{id:2,task_id:'b',kind:'browser.opened',payload:{url:'http://localhost:3000'}}];
 const api=async(_,args)=>{calls.push(args.after);return {events:rows.filter(e=>e.id>args.after),next_cursor:2}};
 assert.equal((await readTaskEvents(api,'local','a'))[0].payload.path,'report.pdf');
 assert.equal((await readTaskEvents(api,'local','b'))[0].kind,'browser.opened');
 await readTaskEvents(api,'remote','a');assert.deepEqual(calls,[0,2,0]);
});
test('failed fetch retries same cursor without losing successful pages',async()=>{
 const {readTaskEvents}=cache();let fail=true;const api=async()=>{if(fail){fail=false;throw Error('offline')}return {events:[{id:1,task_id:'a',kind:'started',payload:{}}],next_cursor:1}};
 await assert.rejects(readTaskEvents(api,'h','a'),/offline/);assert.equal((await readTaskEvents(api,'h','a')).length,1);
});
test('concurrent sessions on one executor share the inflight request',async()=>{
 const {readTaskEvents}=cache();let release,calls=0;const api=async()=>{calls++;await new Promise(r=>release=r);return {events:[],next_cursor:0}};
 const a=readTaskEvents(api,'h','a'),b=readTaskEvents(api,'h','b');release();await Promise.all([a,b]);assert.equal(calls,1);
});
