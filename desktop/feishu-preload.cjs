const {contextBridge,ipcRenderer}=require('electron');
ipcRenderer.on('cala:display-paused', (_, paused) => {
  const root = document.documentElement;
  if (root.hasAttribute('data-display-paused') === paused) return;
  root.toggleAttribute('data-display-paused', paused);
  if (!document.hidden) document.dispatchEvent(new Event('visibilitychange'));
});
ipcRenderer.on('cala:tool-key',(_,input)=>window.dispatchEvent(new KeyboardEvent('keydown',input)));
ipcRenderer.on('cala:close-current',()=>window.dispatchEvent(new Event('cala-close-current')));
ipcRenderer.on('cala:connect-current',(_,brand)=>window.dispatchEvent(new CustomEvent('cala-connect-current',{detail:brand})));
contextBridge.exposeInMainWorld('calaWorkspace', {revealFile: path => ipcRenderer.invoke('cala:reveal-file',path),openTerminalPath: path => ipcRenderer.invoke('cala:terminal-path',path),pickExtension: kind => ipcRenderer.invoke('cala:pick-extension',kind),pickDirectory: defaultPath => ipcRenderer.invoke('cala:pick-workdir',defaultPath)});

contextBridge.exposeInMainWorld('calaSpaces',(op,args)=>ipcRenderer.invoke('cala:spaces',op,args));
// The first keystroke can reopen a closed Mac window before its Board mounts.
let voiceListener, requestedAt=0;
ipcRenderer.on('cala:bot-voice',()=>{
  if(voiceListener)voiceListener();
  else requestedAt=Date.now();
});
contextBridge.exposeInMainWorld('calaBotShortcut',callback=>{
  voiceListener=callback;
  if(Date.now()-requestedAt<5000&&document.hasFocus())callback();
  requestedAt=0;
  return ()=>{if(voiceListener===callback)voiceListener=undefined};
});
contextBridge.exposeInMainWorld('calaMicrophoneReady',()=>ipcRenderer.invoke('cala:microphone-ready'));
contextBridge.exposeInMainWorld('calaSetShortcuts',(bot,close,tools)=>ipcRenderer.invoke('cala:set-shortcuts',bot,close,tools));
contextBridge.exposeInMainWorld('calaBotShortcutAvailable',()=>ipcRenderer.invoke('cala:bot-shortcut'));

contextBridge.exposeInMainWorld('calaBrowser',true);

contextBridge.exposeInMainWorld('calaSetup',action=>ipcRenderer.invoke('cala:setup',action));
ipcRenderer.on('cala:open-setup',()=>window.dispatchEvent(new Event('cala-open-setup')));

if (process.platform === 'darwin') {
  contextBridge.exposeInMainWorld('calaAppleSpeech', {
    locales: () => ipcRenderer.invoke('cala:apple-speech'),
    transcribe: (locale, samples) => ipcRenderer.invoke('cala:apple-speech',locale,samples)
  });
  contextBridge.exposeInMainWorld('calaDockIcon', mode => ipcRenderer.invoke('cala:dock-icon', mode));
}

contextBridge.exposeInMainWorld('calaLocale', locale=>ipcRenderer.send('cala:locale',locale));

// With no selection, reuse the message or code block's own copy action.
document.addEventListener('contextmenu', async event => {
  if (event.defaultPrevented || !window.getSelection()?.isCollapsed ||
      event.target.closest('img,input,textarea,[contenteditable=true]')) return;
  const button = event.target.closest('.message-code')?.querySelector('[data-copy-code]') ??
    event.target.closest('.chat-message')?.querySelector(':scope > .message-actions > button');
  if (!button) return;
  event.preventDefault();
  if (await ipcRenderer.invoke('cala:copy-menu')) button.click();
});

// Use Chromium's image copy path, including for cross-origin Markdown images.
document.addEventListener('copy', event => {
  if (event.defaultPrevented || !window.getSelection()?.isCollapsed) return;
  const preview = document.querySelector('.session-picture img');
  if (!preview && document.activeElement?.matches('input,textarea,[contenteditable=true],.xterm *')) return;
  const image = preview || document.querySelector('.session-page button:focus img, .session-page img:hover');
  if (!image?.naturalWidth) return;
  const rect = image.getBoundingClientRect();
  const clip = image.closest('.picture-viewport')?.getBoundingClientRect();
  const x = Math.floor((Math.max(rect.left, clip?.left ?? 0) + Math.min(rect.right, clip?.right ?? innerWidth)) / 2);
  const y = Math.floor((Math.max(rect.top, clip?.top ?? 0) + Math.min(rect.bottom, clip?.bottom ?? innerHeight)) / 2);
  if (document.elementFromPoint(x, y) !== image) return;
  event.preventDefault();
  ipcRenderer.send('cala:copy-image', x, y);
});
