import test from 'node:test';
import assert from 'node:assert/strict';
import {sectionsFor, total, type Snapshot} from '../src/desktop/monitor/resourceModel.ts';

const data: Snapshot = {
  total_kib: 4096,
  sessions: {a:{title:'Review',topic:'One',space:'A'}, b:{title:'Review',topic:'Two',space:'B'}},
  processes: [
    {name:'Codex',pid:1,group:'agent',owner:'a',cpu:2,rss_kib:200},
    {name:'node',pid:2,group:'terminal',owner:'a',cpu:4,rss_kib:100,ports:[5173]},
    {name:'Codex',pid:3,group:'agent',owner:'b',cpu:5,rss_kib:500},
    {name:'Cala',pid:4,group:'cala',cpu:0,rss_kib:700},
    {name:'sh',pid:5,group:'terminal',owner:'',cpu:1,rss_kib:10},
    {name:'worker',pid:6,group:'agent',owner:'deleted',cpu:1,rss_kib:20},
  ],
};
test('sessions combine agent and terminal, preserve identity across spaces and account for orphan processes',()=>{
  const result=sectionsFor(data,'session',{metric:'cpu',descending:true});
  assert.deepEqual(result.map(s=>s.key),['a','b','other','cala']);
  assert.deepEqual(result[0].rows.map(r=>r.pid),[2,1]);
  assert.deepEqual(result.map(s=>s.marker),['agent','agent','other','cala']);
  assert.equal(result[0].rss_kib,300);
  assert.equal(result[1].session.space,'B');
  assert.deepEqual(total(result),total(data.processes));
});
test('switching to type and reversing memory sort includes empty types and preserves the snapshot',()=>{
  const result=sectionsFor(data,'type',{metric:'rss_kib',descending:false});
  assert.deepEqual(result.map(s=>s.key),['browser','terminal','cala','agent']);
  assert.deepEqual(result.map(s=>s.marker),result.map(s=>s.key));
  assert.deepEqual(result[3].rows.map(r=>r.pid),[6,1,3]);
  assert.deepEqual(data.processes.map(r=>r.pid),[1,2,3,4,5,6]);
  assert.deepEqual(total(result),total(data.processes));
});

test('live updates keep the hovered order but refresh measurements',()=>{
  const pinned=new Map<string|number,number>([['b',0],['a',1],[1,0],[2,1]]);
  const result=sectionsFor(data,'session',{metric:'cpu',descending:true},pinned);
  assert.deepEqual(result.map(s=>s.key),['b','a','other','cala']);
  assert.deepEqual(result[1].rows.map(r=>r.pid),[1,2]);
  assert.equal(result[1].marker,'agent');
  assert.equal(result[1].cpu,6);
});

test('a session with only terminal processes keeps the terminal marker',()=>{
  const sample={...data,processes:data.processes.filter(row=>row.owner==='a'&&row.group==='terminal')};
  const [section]=sectionsFor(sample,'session',{metric:'cpu',descending:true});
  assert.equal(section.marker,'terminal');
});
