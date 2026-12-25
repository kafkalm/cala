import assert from 'node:assert/strict';
import {test} from 'node:test';
import {marked,Renderer} from 'marked';
import {batchFileChecks,chatPaths,fileLink,workspacePath,fullPath,renderFileLinks} from '../src/shared/session/fileLinks.ts';
import {frontmatter} from '../src/shared/session/frontmatter.ts';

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

test('sandbox images resolve to the same local file for preview and download',()=>{
  const href='sandbox:/tmp/gv%20logo.png';
  assert.equal(fileLink(href)?.path,'/tmp/gv logo.png');
  assert.equal(fileLink('sandbox://remote/logo.png'),undefined);
  const renderer=new Renderer();
  renderFileLinks(renderer,true);
  const html=marked.parse('![gv]('+href+')\n\n[download]('+href+')',{renderer,async:false});
  assert.equal(html.match(/<img /g)?.length,1);
  assert.match(html,/<img src="\/tmp\/gv%20logo\.png"/);
  assert.match(html,/<a href="\/tmp\/gv%20logo\.png"/);
});

test('only a valid YAML header is removed from the Markdown preview',()=>{
  const text='\uFEFF---\r\nname: "Skill: A"\r\ndescription: >-\r\n  one\r\n  two\r\n---\r\n# Heading\r\n';
  assert.deepEqual(frontmatter(text),{fields:[{key:'name',value:'Skill: A'},{key:'description',value:'one two'}],body:'# Heading\r\n'});
  for(const raw of ['---\nheading\n---\n','---\nname: [broken\n---\n','---\nname: test','text\n---\nname: value\n---'])
    assert.equal(frontmatter(raw),undefined);
});

test('agent image links use the image renderer once and keep download links',()=>{
  function render(text:string,reply=true){
    const renderer=new Renderer();
    renderFileLinks(renderer,reply);
    return marked.parse(text,{renderer,async:false});
  }
  const link='[design.jpg](file:///tmp/design.jpg)';
  const html=render('- **Desktop** '+link+'\n- **iOS** [mobile](/tmp/mobile.PNG)');
  assert.equal(html.match(/<img /g)?.length,2);
  assert.doesNotMatch(html,/<a /);
  assert.match(render(link,false),/<a href="\/tmp\/design.jpg"/);
  const pair=render('![preview](/tmp/design.jpg)\n\n'+link);
  assert.equal(pair.match(/<img /g)?.length,1);
  assert.match(pair,/<a /);
  assert.doesNotMatch(render('[web](https://example.com/a.jpg) [doc](guide.md) `'+link+'`'),/<img /);
});

test('session URLs open separately while file links stay in the workspace',()=>{
  const renderer=new Renderer();
  renderFileLinks(renderer,true);
  const html=marked.parse('https://example.org/a?x=1&y=2#section [**local**](http://localhost:3000) [file](src/a.ts#L2) `https://example.org/code`',{renderer,async:false});
  assert.equal(html.match(/target="_blank" rel="noopener noreferrer"/g)?.length,2);
  assert.match(html,/href="https:\/\/example.org\/a\?x=1&amp;y=2#section"/);
  assert.match(html,/<a href="src\/a.ts#L2">file<\/a>/);
  assert.match(html,/<code>https:\/\/example.org\/code<\/code>/);
});

test('GitHub references shorten URLs and matching hashes, preserving titles and destinations',()=>{
  const renderer=new Renderer();
  renderFileLinks(renderer,true);
  const render=(text:string)=>marked.parseInline(text,{renderer,async:false});
  const repo='https://github.com/tokio-rs/axum';
  const url=repo+'/commit/9492f2e012345678901234567890123456789abc?diff=split#files';
  for(const input of [url,'[9492f2e]('+url+')','[`9492f2e012`]('+url+')']){
    const html=render(input);
    assert.ok(html.includes('class="github-ref"'));
    assert.ok(html.includes('href="'+url+'">9492f2e</a>'));
  }
  for(const path of ['pull/42','issues/42'])
    assert.match(render(repo+'/'+path),/>tokio-rs\/axum#42<\/a>/);
  assert.match(render('[**更新**]('+url+')'),/<strong>更新<\/strong>/);
  for(const input of ['[abcdef0]('+url+')',url.replace('github.com','github.com.example.org'),'`'+url+'`','9492f2e'])
    assert.doesNotMatch(render(input),/github-ref/);
});

test('chat paths keep labels intact and parse line locations',()=>{
  const path='/work/skills/common/seller-devkit/references/mock-workflow.md';
  assert.deepEqual(chatPaths(path,true),[{start:0,label:path,href:path,path}]);
  assert.equal(chatPaths('docs/a b.md',true)[0].path,'docs/a b.md');
  const paths=chatPaths('读取：references/mock-workflow.md，见 src/a.ts:42:5。',false);
  assert.deepEqual(paths.map(p=>p.path),['references/mock-workflow.md','src/a.ts']);
  assert.equal(fileLink(paths[1].href)?.location?.line,42);
  assert.equal(paths[1].label,'src/a.ts:42:5');
  assert.deepEqual(chatPaths('https://example.com/a.md v1.2.3',false),[]);
});

test('chat file checks share a batch and retry missing paths',async()=>{
  const calls:string[][]=[];
  const exists=batchFileChecks(async paths=>{calls.push(paths);return ['a.md']});
  assert.deepEqual(await Promise.all(['a.md','b.md','a.md'].map(exists)),[true,false,true]);
  await Promise.all(['a.md','b.md'].map(exists));
  assert.deepEqual(calls,[['a.md','b.md'],['b.md']]);
});
