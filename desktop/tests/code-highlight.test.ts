import {test} from 'node:test';
import assert from 'node:assert/strict';
import {highlightCode} from '../src/features/session/codeHighlight.ts';
test('Registered grammars highlight TSX and Python, preserving escaped source',()=>{
 const tsx=highlightCode('const node = <Button label="Send" />;','tsx');assert.match(tsx,/hljs-keyword/);assert.match(tsx,/hljs-name/);assert.match(tsx,/&lt;/);
 assert.match(highlightCode('def run():\n    return True','python'),/hljs-keyword/);
});
test('Unsupported languages stay readable escaped plain text',()=>{
 assert.equal(highlightCode('<script>alert("x")</script>','unknown'), '&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;');
});
