// The temporary Electron profile never talks to an actual microphone or
// downloads a model. Exercise MediaRecorder, VAD, resampling, IPC and submit.
const assert = require('node:assert/strict');
module.exports = async ({ win, app, api, shot, panel, pause }) => {
  const trigger = () =>
    app.evaluate(({ BrowserWindow }) => {
      const main = BrowserWindow.getAllWindows()[0];
      main.focus();
      main.webContents.send('cala:bot-voice');
    });
  const glow = win.locator('.bot-glow');
  const compose = win.locator('.bot-compose textarea');
  const chat = win.locator('.bot-chat-scroll');
  const events = async () => (await api('workspace/activity?tab=chat')).items;
  console.log('System shortcut registered:', await win.evaluate(() => window.calaBotShortcutAvailable()));
  await app.evaluate(({ systemPreferences }) => {
    systemPreferences.getMediaAccessStatus = () => 'granted';
  });
  await win.evaluate(async () => {
    const cache = await caches.open('cala-speech-v2');
    const resource = 'https://cala.local/test-audio-model';
    await cache.put(resource, new Response('local test'));
    await cache.put('https://cala.local/speech-manifest', new Response(JSON.stringify([resource])));
    Object.defineProperty(navigator.permissions, 'query', { value: async () => ({ state: 'granted' }) });
    const audio = new AudioContext();
    Object.defineProperty(navigator.mediaDevices, 'getUserMedia', {
      value: async () => {
        await audio.resume();
        const output = audio.createMediaStreamDestination();
        const data = audio.createBuffer(1, Math.round(audio.sampleRate * 0.58), audio.sampleRate);
        const values = data.getChannelData(0);
        for (let i = 0; i < values.length; i++) values[i] = (Math.random() - 0.5) * 0.36;
        const src = audio.createBufferSource();
        src.buffer = data;
        src.connect(output);
        src.start(audio.currentTime + 0.25);
        return output.stream;
      },
    });
    window.CalaSpeechWorker = `self.onmessage=({data})=>{
     if(data.kind==='load')postMessage({kind:'ready'});
     else if(data.kind==='transcribe'&&data.audio.length>4000)setTimeout(()=>postMessage({kind:'result',text:'查看今天的进度'}),180);
     else postMessage({kind:'error',message:'Unexpected audio'});
   }`;
  });
  await panel(win);
  await compose.fill('保留这条没有发出的草稿');
  await win.keyboard.press('Escape');
  await chat.waitFor({ state: 'hidden' });
  await panel(win);
  await win.locator('.bot-heading [data-pane=settings]').click();
  await win.locator('.bot-settings [role=switch]').click();
  await win.locator('.bot-trigger').click();
  await win.locator('.bot-sheet').waitFor({ state: 'hidden' });
  await trigger();
  await glow.waitFor();
  await shot(win, 'listening');
  assert.ok(!(await compose.isVisible()));
  await win.keyboard.press('Escape');
  await glow.waitFor({ state: 'detached' });
  await trigger();
  await glow.waitFor();
  await win.evaluate(() => window.dispatchEvent(new Event('blur')));
  await glow.waitFor({ state: 'detached' });
  assert.equal((await events()).length, 0);
  await trigger();
  await glow.waitFor();
  await glow.waitFor({ state: 'detached' });
  await chat.locator('.bot-bubble').filter({ hasText: '查看今天的进度' }).waitFor();
  assert.equal((await events()).filter((item) => item.kind === 'user' && item.data.voice).length, 1);
  assert.equal(await compose.inputValue(), '保留这条没有发出的草稿');
  await shot(win, 'voice-submitted');
  await win.keyboard.press('Alt+d');
  await win.locator('.bot-compose .voice-input [aria-pressed=true]').waitFor();
  await pause(650);
  await win.keyboard.press('Alt+d');
  await win.waitForFunction(() =>
    document.querySelector('.bot-compose textarea').value.endsWith('查看今天的进度'),
  );
  assert.equal((await events()).filter((item) => item.kind === 'user').length, 1);
  assert.equal(await compose.inputValue(), '保留这条没有发出的草稿查看今天的进度');
  await win.keyboard.down('Alt');
  await win.keyboard.down('d');
  await win.locator('.bot-compose .voice-input [aria-pressed=true]').waitFor();
  await pause(650);
  await win.keyboard.up('Alt');
  await win.keyboard.up('d');
  await win.waitForFunction(() =>
    document.querySelector('.bot-compose textarea').value.endsWith('查看今天的进度查看今天的进度'),
  );
  assert.equal((await events()).filter((item) => item.kind === 'user').length, 1);
  assert.equal(await glow.count(), 0);
  console.log(
    'PASS: Electron voice IPC, hands-free detection, glow, cancel, blur, submit and draft-only microphone',
  );
};
