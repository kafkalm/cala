import assert from 'node:assert/strict';
import {test} from 'node:test';
import {tokenAt,continuation,insertChoice,skillChoices,commandChoice,isContextCommand,sideQuestion} from '../src/shared/session/completion.ts';

test('side only intercepts a leading command, independently of the agent skill syntax',()=>{
  assert.equal(sideQuestion('/side'),'');
  assert.equal(sideQuestion(' /side  为什么？\n再举个例子 '),'为什么？\n再举个例子');
  for(const text of ['/sider','/side/test','/side.md','mention /side','$side']) {
    assert.equal(sideQuestion(text),undefined);
    assert.equal(commandChoice(tokenAt(text,text.length),'side','Side chat'),undefined);
  }
  for(const text of ['/','/si','/side'])assert.equal(commandChoice(tokenAt(text,text.length),'side','Side chat')?.insert,'/side');
});

test('recognize a token at the caret without capturing email, URLs or path separators',()=>{
  for(const value of ['https://example.org/docs','a@b','src/lib','a$b','@foo bar','你好，普通文本'])
    assert.equal(tokenAt(value,value.length),undefined);
  assert.equal(tokenAt('/hello',3),undefined);
  assert.equal(tokenAt('请用$ui',5)?.query,'ui');
  assert.equal(tokenAt('@"docs and files/',17)?.query,'"docs and files/');
  assert.equal(tokenAt('hello\n/审查',9)?.query,'审查');
});

test('rank names before descriptions and insert an agent-specific skill reference without altering adjacent text',()=>{
  const candidates=[{name:'api',detail:'Review'},{name:'review-diff',detail:''},{name:'review',detail:'Diff'}];
  const rows=skillChoices(candidates,'Review','codex');
  assert.deepEqual(rows.map(r=>r.insert),['$review','$review-diff','$api']);
  assert.equal(skillChoices(candidates,'review','claude')[0].insert,'/review');
  assert.deepEqual(insertChoice('请 /rev 文件',tokenAt('请 /rev 文件',6)!,rows[0]),{value:'请 $review 文件',caret:9});
  assert.deepEqual(insertChoice('@d',tokenAt('@d',2)!,{name:'docs',detail:'',insert:'@docs/',directory:true}),{value:'@docs/',caret:6});
});

test('ghost text never replaces input or offers an unrelated sentence',()=>{
  assert.equal(continuation('帮我','帮我检查一下'),'检查一下');
  assert.equal(continuation('please','Please review'),' review');
  assert.equal(continuation('','帮我检查'),'帮我检查');
  for(const draft of [' ','试试','帮我检查','帮我检查一下'])assert.equal(continuation(draft,'帮我检查'),'');
});

test('native commands keep their order, parameter hints and exact spelling alongside local skills',()=>{
  const skills=[{name:'audit',detail:'Review changes'},{name:'extra',detail:'Local only'}];
  const commands=[{name:'goal',description:'Finish a goal'},{name:'plan',hint:'<task>',description:'Plan first'},
    {name:'skill:audit'},{name:'goal'}];
  const rows=skillChoices(skills,'','pi',commands);
  assert.deepEqual(rows.map(row=>row.insert),['/goal','/plan','/skill:audit','/extra']);
  assert.equal(rows[1].detail,'<task> · Plan first');
  assert.equal(rows[2].detail,'Review changes');
  const draft='/skill:au';
  const token=tokenAt(draft,draft.length)!;
  assert.equal(token.query,'skill:au');
  assert.equal(insertChoice(draft,token,skillChoices(skills,token.query,'pi',commands)[0]).value,'/skill:audit ');
  assert.equal(skillChoices(skills,'audit','claude',[{name:'audit'}]).length,1);
  assert.equal(skillChoices(skills,'goal','agy',[]).length,0);
});

test('context commands are standalone and only suggested at the start',()=>{
  for(const name of ['clear','compact'] as const){
    assert.ok(isContextCommand(' /'+name+' '));
    assert.equal(commandChoice(tokenAt('/c',2),name,name)?.insert,'/'+name);
    for(const value of ['mention /'+name,'/'+name+'.md','/'+name+' this','$'+name]){
      assert.ok(!isContextCommand(value));
      assert.equal(commandChoice(tokenAt(value,value.length),name,name),undefined);
    }
  }
});
