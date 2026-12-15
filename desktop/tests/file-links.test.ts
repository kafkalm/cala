import assert from 'node:assert/strict';
import {test} from 'node:test';
import {fileLink,workspacePath,fullPath} from '../src/features/session/fileLinks.ts';
import {frontmatter} from '../src/features/session/frontmatter.ts';

test('line targets and file names are separate, even for escaped # or Unicode',()=>{
  assert.deepEqual(fileLink('../src/%E6%B5%8B%20%23+1.ts#L42-L45','docs/INDEX.md'),
    {path:'src/测 #+1.ts',name:'测 #+1.ts',location:{line:42,endLine:45}});
  assert.equal(fileLink('./README.md#section')?.path,'README.md');
  assert.equal(fileLink('deploy.ts#L7C11')?.location?.line,7);
  assert.equal(fileLink('50%.txt#L10')?.path,'50%.txt');
  for (const href of ['#L2','//example.org','https://a.co/b#L3','mailto:a@b.co','javascript:void(0)','file://remote/a'])
    assert.equal(fileLink(href),undefined);
});

test('absolute links point into the current checkout and share a tab with relative paths',()=>{
  const root={path:'/worktrees/cala/finback',project_path:'/repo/cala',separator:'/',name:'cala'};
  for(const href of ['file:///worktrees/cala/finback/src/a.ts#L32','/repo/cala/src/a.ts#L2','src/a.ts']){
    const path=workspacePath(fileLink(href)!.path,root);
    assert.equal(path,'src/a.ts');
    assert.equal(fullPath(path,root),'/worktrees/cala/finback/src/a.ts');
  }
  assert.equal(workspacePath('/repo/cala2/src/a.ts',root),'/repo/cala2/src/a.ts');
  assert.equal(fileLink('file:///C:/data/hello%20file.ts#L99')?.path,'C:/data/hello file.ts');
});

test('only a valid YAML header is removed from the Markdown preview',()=>{
  const text='\uFEFF---\r\nname: "Skill: A"\r\ndescription: >-\r\n  one\r\n  two\r\n---\r\n# Heading\r\n';
  assert.deepEqual(frontmatter(text),{fields:[{key:'name',value:'Skill: A'},{key:'description',value:'one two'}],body:'# Heading\r\n'});
  for(const raw of ['---\nheading\n---\n','---\nname: [broken\n---\n','---\nname: test','text\n---\nname: value\n---'])
    assert.equal(frontmatter(raw),undefined);
});
