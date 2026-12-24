import test from 'node:test';
import assert from 'node:assert/strict';
import {arrange, firstPane, replacePane, terminalLayoutKey, type Layout} from '../src/shared/session/terminalLayout.ts';

test('nested panes keep their IDs, size ratios and neighbors across restore and close', () => {
  const row: Layout = {id:'row', axis:'height', fraction:.5, a:'b', b:'c'};
  const tree: Layout = {id:'column', axis:'width', fraction:.6, a:'a', b:row};
  const restored = JSON.parse(JSON.stringify(tree));
  const {panes} = arrange(restored, 1001, 601);
  assert.deepEqual(panes.map(p => p.id), ['a','b','c']);
  assert.deepEqual(panes[2].box, {left:601, top:301, width:400, height:300});
  assert.equal(replacePane(tree,'a',null), row);
  assert.equal(firstPane(row),'b');
  assert.deepEqual(replacePane(tree,'c',null), {...tree,b:'b'});
  assert.notEqual(terminalLayoutKey('task',1), terminalLayoutKey(undefined,1));
  assert.notEqual(terminalLayoutKey('task',1), terminalLayoutKey('task',2));
});

test('deep splits stay reachable and dividers respect both subtree minimums', () => {
  let tree: Layout = '0';
  for (let i=1;i<20;i++) {
    tree = {id:'split'+i,axis:i%2 ? 'width':'height',fraction:.95,a:tree,b:String(i)};
  }
  const {panes,dividers,bounds} = arrange(tree, 500, 280);
  assert.equal(panes.length,20);
  assert.equal(dividers.length,19);
  for (const {box} of panes) {
    assert.ok(box.width>=220 && box.height>=116);
    assert.ok(box.left+box.width<=bounds.width && box.top+box.height<=bounds.height);
  }
  for (const {min,max,at} of dividers) assert.ok(min<=at && at<=max);
});
