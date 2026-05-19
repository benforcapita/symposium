const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("symposiumDesktop", {
  openProject: () => ipcRenderer.invoke("symposium:open-project"),
  onServerExit: (callback) => ipcRenderer.on("symposium:server-exit", (_event, payload) => callback(payload))
});
