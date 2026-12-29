import {test} from 'node:test';
import assert from 'node:assert/strict';
import {fileReference,insertFiles,inverse,remap,transfer,type FileEdit} from '../src/shared/session/fileActions.ts';

test('dragging paths keeps the draft and quotes spaces, including a complete directory',()=>{
  const entries=[{path:'index.ts',directory:false},{path:'my docs',directory:true}];
  assert.deepEqual(insertFiles('check now',5,entries),{value:'check @index.ts @"my docs/" now',caret:27});
  assert.equal(fileReference(entries[1],true),'@"my docs/');
  assert.equal(insertFiles('',0,entries).value,'@index.ts @"my docs/" ');
});

test('a folder and its children move once and only affected tabs change',()=>{
  const edits=transfer(['src','src/sub/a','src','out/index.ts'],'out',false);
  assert.deepEqual(edits,[{action:'move',path:'src',to:'out/src'}]);
  assert.equal(remap('src/sub/a',edits),'out/src/sub/a');
  assert.equal(remap('src2/sub/a',edits),'src2/sub/a');
  assert.equal(remap('src/sub/a',[{action:'trash',path:'src'}]),undefined);
  assert.equal(remap('src/sub/a',transfer(['src'],'out',true)),'src/sub/a');
});

test('undo only reverses completed steps, using actual copy names and trash receipts',()=>{
  const edits:FileEdit[]=[{action:'move',path:'a',to:'b'},{action:'copy',path:'b',to:'b'},{action:'trash',path:'c'},{action:'file',path:'d'}];
  assert.deepEqual(inverse(edits,{changes:[{path:'a',to:'b'},{path:'b',to:'b copy'},{path:'c',ticket:'restore'}],error:'d exists'}),[
    {action:'restore',path:'c',ticket:'restore'},{action:'trash',path:'b copy'},{action:'move',path:'b',to:'a'},
  ]);
});
