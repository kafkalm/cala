const {test}=require('node:test');
const assert=require('node:assert/strict');
const {buildSync}=require('esbuild');
const code=buildSync({entryPoints:[require('node:path').join(__dirname,'../src/features/topics/raceBoard.ts')],bundle:true,platform:'node',format:'cjs',write:false}).outputFiles[0].text;
const loaded={exports:{}};
new Function('module','exports',code)(loaded,loaded.exports);
const {raceBoard,complete}=loaded.exports;
const task=(id,parent,status='completed')=>({id:JSON.stringify(['host',id]),orchestration_id:parent,status});
const main={id:'race',kind:'team',roots:['a','b','c'],decision:null};
const worker={id:'sub',kind:'worker',roots:['x','y'],commander:'b',decision:null};

test('group by ordered race roots without folding unrelated sessions or counting delegated tasks as entries',()=>{
  const tasks=[task('old'),task('child','b','running'),task('b'),task('a'),task('c')];
  const {current,ordinary}=raceBoard(tasks,[main]);
  assert.deepEqual(ordinary,[tasks[0]]);
  assert.equal(current[0].groups.length,3);
  assert.deepEqual(current[0].groups.map(g=>g[0].id),[tasks[3].id,tasks[2].id,tasks[4].id]);
  assert.equal(current[0].groups[1][1].raceChild,true);
  assert.deepEqual(current[0].groups.map(complete),[true,false,true]);
  assert.equal(current[0].pending,true);
});

test('a Worker race stays separate and blocks parent selection until it is decided',()=>{
  const tasks=[task('a'),task('b'),task('c'),task('x','b'),task('y','b')];
  const {current}=raceBoard(tasks,[main,worker]);
  assert.equal(current[0].groups.flat().length,3);
  assert.equal(current[0].pending,true);
  assert.equal(current[1].pending,false);
  const decided=raceBoard(tasks,[main,{...worker,decision:'x'}]);
  assert.equal(decided.current[0].pending,false);
  assert.equal(decided.history[0].groups.length,2);
  assert.deepEqual(decided.ordinary,[]);
});

test('adoption retains sessions in history while only the winner continues alongside ordinary tasks',()=>{
  const tasks=[task('a'),task('b'),task('c'),task('child','b'),task('other')];
  const {history,current,ordinary}=raceBoard(tasks,[{...main,decision:'b'}]);
  assert.equal(current.length,0);
  assert.equal(history[0].groups.flat().length,4);
  assert.deepEqual(ordinary.map(t=>t.id),[tasks[4].id,tasks[1].id,tasks[3].id]);
  assert.deepEqual(raceBoard(tasks,[{...main,decision:'original'}]).ordinary,[tasks[4]]);
});
