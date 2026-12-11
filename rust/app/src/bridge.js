// What preload.js of the Electron version asks Electron and Node for, answered by the Rust app. preload.js itself follows this text unchanged
// (see window.rs), so both versions give the pages the same window.imu.
// (The window starts on an empty page for a moment; there is nothing to connect there.)
if (location.host !== 'tauri.localhost') return;
const tauri = window.__TAURI_INTERNALS__;
const listeners = new Map();
// Answers and messages are handed over once the page is complete. In Electron they never come earlier; here they can, and the theme then took the saved
// choice for a change and loaded the page again without end.
const complete = new Promise((done) => window.addEventListener('DOMContentLoaded', () => setTimeout(done)));
const deliver = (e) => (listeners.get(e.payload.channel) || []).forEach((cb) => cb({}, e.payload.data));
// The pages only talk once the app's messages can reach them: an answer sent earlier would be lost
const listening = tauri.invoke('plugin:event|listen', {
  event: 'ipc',
  target: { kind: 'Any' },
  handler: tauri.transformCallback((e) => complete.then(() => deliver(e))),
});
const call = async (channel, args) => {
  await listening;
  try { return await tauri.invoke('ipc', { channel, args: args.map((a) => (a === undefined ? null : a)) }); }
  finally { await complete; }
};
const modules = {
  electron: {
    contextBridge: { exposeInMainWorld: (name, api) => Object.defineProperty(window, name, { value: Object.freeze(api) }) },
    ipcRenderer: {
      invoke: (channel, ...args) => call(channel, args),
      send: (channel, ...args) => { call(channel, args).catch((e) => console.warn(String(e))); },
      on: (channel, cb) => { listeners.set(channel, (listeners.get(channel) || []).concat(cb)); },
    },
  },
  path: { join: (...parts) => parts.filter(Boolean).join('/') },
  fs: {
    // Synchronous on purpose, as in preload.js: the page parts and the dictionary have to be there before the first paint
    readFileSync: (file) => {
      if (file === 'package.json') return JSON.stringify({ version: APP_VERSION });
      const r = new XMLHttpRequest();
      r.open('GET', '/' + file, false);
      r.send();
      if (r.status !== 200) throw new Error('ENOENT: ' + file);
      return r.responseText;
    },
  },
};
// The browser's own menu does not belong in an app window. Ctrl + / - / 0 change the interface scale, as in mainwindow.js.
window.addEventListener('contextmenu', (e) => e.preventDefault());
window.addEventListener('keydown', (e) => {
  if (!(e.ctrlKey || e.metaKey) || !['+', '=', '-', '_', '0'].includes(e.key)) return;
  e.preventDefault();
  call('win:scale', [e.key === '0' ? 0 : e.key === '-' || e.key === '_' ? -1 : 1]);
}, true);
