const {test} = require('node:test');
const {build} = require('esbuild');
const {desktop, openPage} = require('./browser-page.cjs');

async function check() {
  const assert = (ok, label) => { if (!ok) throw Error(label) };
  const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
  async function until(ready) {
    const start = performance.now();
    while (!ready()) {
      if (performance.now() - start > 3000) throw Error('Timeout: ' + ready);
      await wait(12);
    }
  }
  const root = createRoot(document.body);
  const fileExists = async name => name === 'src/App.tsx';
  const history = { id:'history', kind:'assistant', text:'之前的回复', sourceEvent:1 };
  const render = (...rows) => flushSync(() => root.render(React.createElement(SessionTranscript, {
    entries:[history, ...rows], agent:'codex', fileExists,
  })));
  render();
  const user = { id:'question', kind:'user', text:'改了什么？', sourceEvent:2 };
  const reply = { id:'answer', kind:'assistant', sourceEvent:3, text:'修改了', imageEvent:null };
  render(user, reply);
  const body = document.querySelectorAll('.chat-assistant')[1];
  const spans = () => [...body.querySelectorAll('.chat-markdown span')];
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
    assert(body.querySelector('p')?.textContent === reply.text && !spans().length, 'reduced motion');
    root.unmount();
    return;
  }
  await until(() => body.querySelector('p')?.textContent === reply.text);
  assert(!document.querySelector('.chat-user .chat-markdown span'), 'user');
  assert(!document.querySelector('.chat-assistant').querySelector('.chat-markdown span'), 'history');
  assert(spans().length && getComputedStyle(spans()[0]).filter.includes('blur'), 'blur');
  await wait(75);
  render(user, {...reply, text:'修改了文档'});
  await until(() => body.querySelector('p')?.textContent === '修改了文档');
  assert(spans()[0].getAnimations()[0].effect.getTiming().delay < -60, 'age across Markdown updates');
  const text = '修改了文档 **标题** 和 `code`，请查看 src/App.tsx';
  render(user, {...reply, text, imageEvent:4});
  await until(() => body.querySelector('code')?.textContent === 'code');
  assert(!body.querySelector('code span'), 'inline code');
  await wait(350);
  assert(spans().every(span => !span.textContent.includes('修')), 'settled text replayed');
  await until(() => body.querySelector('a'));
  assert(body.querySelector('strong')?.textContent === '标题', 'bold');
  assert(body.querySelector('a')?.textContent === 'src/App.tsx', 'path across batches');
  assert(!spans().length, 'temporary spans removed');
  render(user, {...reply, text:'修正后的回复'});
  assert(!spans().length, 'correction');
  root.unmount();
}

test('only new reply text animates and respects reduced motion', async t => {
  const page = await openPage(t);
  const js = (await build({ ...require('../asset-build.cjs'), stdin:{contents:`
    import React from 'react';
    import {createRoot} from 'react-dom/client';
    import {flushSync} from 'react-dom';
    import {SessionTranscript} from './src/shared/session/SessionContent';
    window.check = ${check};
    void 0;
  `,resolveDir:desktop}, bundle:true, write:false, define:{'process.env.NODE_ENV':'"production"'} })).outputFiles[0].text;
  await page.addScriptTag({content:js});
  for (const reducedMotion of ['no-preference', 'reduce']) {
    await page.emulateMedia({reducedMotion});
    await page.evaluate(() => window.check());
  }
});
