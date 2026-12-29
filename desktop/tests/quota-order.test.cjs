const {test}=require('node:test');
const assert=require('node:assert/strict');
const {buildSync}=require('esbuild');
const code=buildSync({
  entryPoints:[require('node:path').join(__dirname,'../src/shared/settings/ProviderUsage.tsx')],
  bundle:true,platform:'node',packages:'external',loader:require('../asset-build.cjs').loader,write:false,
}).outputFiles[0].text;
const loaded={exports:{}};
const storage=new Map();
new Function('module','exports','require','window','localStorage',code)(loaded,loaded.exports,require,{},{
  getItem:key=>storage.get(key),setItem:(key,value)=>storage.set(key,value),
});
const {quotaAccounts,quotaRoster}=loaded.exports;

test('quota refresh keeps catalog order even when balances cross or a reading is missing',()=>{
  const agents=['agy','claude','codex','codex'];
  const ids=['native-agy','native-claude','native-codex','work'];
  for(const balances of [[90,70,40,0],[0,70,99,1],[80,null,20,10]]){
    const accounts=quotaAccounts(ids.map((id,i)=>({
      id,agents:[agents[i]],builtin:i<3,
      quota:{email:id+'@example.com',status:balances[i]===null?'unavailable':'available',
        windows:balances[i]===null?[]:[{remaining_percent:balances[i]}]},
    })));
    assert.deepEqual(accounts.map(a=>a.id),ids);
    assert.deepEqual(accounts.map(a=>a.left??null),balances);
  }
});

const read=(agent,left,failed_at_ms,email)=>({
  id:'native-'+agent,agents:[agent],builtin:true,
  quota:left==null?{status:'unavailable',windows:[],failed_at_ms,email}:
    {status:'available',email,windows:[{remaining_percent:left}]},
});
const summary=rows=>quotaAccounts(rows).map(a=>[a.name,a.left]);

test('three distinct failures per account, including a network outage, survive remount',()=>{
  const roster=quotaRoster('desktop');
  assert.deepEqual(summary(roster.update([read('claude'),read('codex',5)])),[['Codex',5]]);
  const first=[read('claude',40),read('codex',null,100)];
  const expected=[['Claude',40],['Codex',5]];
  assert.deepEqual(summary(roster.update(first)),expected);
  assert.deepEqual(summary(roster.update(first)),expected);
  assert.deepEqual(summary(roster.update()),expected);
  assert.deepEqual(quotaRoster('other').current(),[]);
  const restored=quotaRoster('desktop');
  assert.deepEqual(summary(restored.current()),expected);
  assert.deepEqual(summary(restored.update([read('claude',35),read('codex',null,200)])),
    [['Claude',35],['Codex',undefined]]);
  assert.deepEqual(summary(restored.update([read('codex',0)])),[['Codex',0]]);
  assert.deepEqual(summary(restored.update()),[['Codex',0]]);
  assert.deepEqual(summary(restored.update()),[['Codex',0]]);
  assert.deepEqual(summary(restored.update()),[['Codex',undefined]]);
  assert.deepEqual(summary(restored.update([read('codex',98)])),[['Codex',98]]);
});

test('a successful reading resets the streak and a different login never inherits the balance',()=>{
  const roster=quotaRoster('phone');
  roster.update([read('codex',15)]);
  roster.update();
  roster.update();
  roster.update([read('codex',60,null,'first@example.com')]);
  assert.deepEqual(summary(roster.update()),[['Codex',60]]);
  assert.deepEqual(summary(roster.update([read('codex',null,1,'first@example.com')])),[['Codex',60]]);
  assert.deepEqual(summary(roster.update([read('codex',null,2,'second@example.com')])),[['Codex',undefined]]);
  roster.update([{...read('codex'),quota:{status:'unsupported',windows:[]}}]);
  assert.deepEqual(roster.current(),[]);
});

test('settings retain a failed account reading without writing to the sidebar store',()=>{
  const roster=quotaRoster('');
  roster.update([read('codex',45)]);
  assert.deepEqual(summary(roster.update([read('codex',null,101)])),[['Codex',45]]);
  assert.deepEqual(summary(roster.update()),[['Codex',45]]);
  assert.equal(storage.has(''),false);
  assert.deepEqual(roster.update([]),[]);
  assert.deepEqual(roster.current(),[]);
});
