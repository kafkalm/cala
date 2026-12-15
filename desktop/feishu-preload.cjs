const {contextBridge,ipcRenderer}=require('electron');
ipcRenderer.on('cala:connect-current',()=>window.dispatchEvent(new Event('cala-connect-current')));
contextBridge.exposeInMainWorld('calaFeishu',{connect:(account)=>ipcRenderer.invoke('cala:feishu:connect',account)});
contextBridge.exposeInMainWorld('calaWorkspace', {pickExtension: kind => ipcRenderer.invoke('cala:pick-extension',kind),pickDirectory: () => ipcRenderer.invoke('cala:pick-workdir')});

contextBridge.exposeInMainWorld('calaSpaces',(op,args)=>ipcRenderer.invoke('cala:spaces',op,args));

contextBridge.exposeInMainWorld('calaBrowser',true);

contextBridge.exposeInMainWorld('calaSetup',action=>ipcRenderer.invoke('cala:setup',action));
ipcRenderer.on('cala:open-setup',()=>window.dispatchEvent(new Event('cala-open-setup')));

if (process.platform === 'darwin') {
  contextBridge.exposeInMainWorld('calaDockIcon', mode => ipcRenderer.invoke('cala:dock-icon', mode));
}

contextBridge.exposeInMainWorld('calaLocale', locale=>ipcRenderer.send('cala:locale',locale));
