const {contextBridge,ipcRenderer}=require('electron');
ipcRenderer.on('cala:close-current',()=>window.dispatchEvent(new Event('cala-close-current')));
ipcRenderer.on('cala:connect-current',(_,brand)=>window.dispatchEvent(new CustomEvent('cala-connect-current',{detail:brand})));
contextBridge.exposeInMainWorld('calaWorkspace', {pickExtension: kind => ipcRenderer.invoke('cala:pick-extension',kind),pickDirectory: () => ipcRenderer.invoke('cala:pick-workdir')});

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
contextBridge.exposeInMainWorld('calaSetShortcuts',(bot,close)=>ipcRenderer.invoke('cala:set-shortcuts',bot,close));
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
