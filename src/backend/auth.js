// Signing in (login.html) and signing out of every account. Everything arrives through `ctx`.

module.exports = function init(ctx) {
  const { authSlots, CONFIG_DIR, disconnectAll, enterLoginWindow, fs, getAuthSlot, ipcMain, path, windowOpened } = ctx;

  // auth - every call carries {slotId, ...}; each (+) box in login.html uses its own independent
  // SteamAuth instance (see getAuthSlot).
  // The login screen wants the QR as soon as it opens; so that loading steam-session does not hold the window,
  // requests are handled after the window shows (order is kept: they all wait on the same promise).
  ipcMain.on('auth:startQR', (_e, { slotId } = {}) => windowOpened.then(() => getAuthSlot(slotId).startQR()));
  ipcMain.on('auth:startCredentials', (_e, { slotId, accountName, password }) => windowOpened.then(() => getAuthSlot(slotId).startCredentials(accountName, password)));
  ipcMain.on('auth:submitGuard', (_e, { slotId, code }) => windowOpened.then(() => getAuthSlot(slotId).submitGuard(code)));
  ipcMain.on('auth:cancel', (_e, { slotId } = {}) => windowOpened.then(() => getAuthSlot(slotId).cancel()));
  ipcMain.on('auth:loginCookie', (_e, { slotId, sessionid, steamLoginSecure, steamparental }) => windowOpened.then(() => getAuthSlot(slotId).loginCookie(sessionid, steamLoginSecure, steamparental)));

  // logout: clear saved session, back to login
  ipcMain.on('auth:logout', () => {
    // "Sign out of all accounts" - all of them close, including the ones running in the background
    disconnectAll();
    try { fs.unlinkSync(path.join(CONFIG_DIR, 'session.json')); } catch (_) {}
    try { fs.unlinkSync(path.join(CONFIG_DIR, 'web-session.json')); } catch (_) {}
    authSlots.clear(); ctx.addingAccountMode = false;
    if (!ctx.win) return;
    enterLoginWindow();
    ctx.win.loadFile(path.join(__dirname, '..', 'login', 'login.html'));
  });
};
