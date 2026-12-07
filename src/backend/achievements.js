// The Achievements page: read the achievements of a game and write the changes. A request that names an account stays on it (engineFor).
// Everything arrives through `ctx`.

module.exports = function init(ctx) {
  const { engineFor, ipcMain } = ctx;

  ipcMain.handle('engine:achievements', async (_e, arg) => {
    const appid = (arg && typeof arg === 'object') ? arg.appid : arg;
    const isFresh = !!(arg && typeof arg === 'object' && arg.freshFlag);
    const eng = engineFor(arg && typeof arg === 'object' ? arg.steamID : null);
    if (!eng) return { ok: false, error: 'Bağlı değil.' };
    // freshFlag: throw away the schema/value cache, read again from Steam. The verification after a bulk
    // operation uses this; reading from the cache would give back our own guess.
    if (isFresh) { try { eng.invalidateStats(appid); } catch (_) {} }
    try { return { ok: true, data: await eng.getAchievements(appid) }; }
    catch (e) { return { ok: false, error: e.message }; }
  });

  ipcMain.handle('engine:setAchievements',async (_e, { appid, changes, steamID }) => {
    const eng = engineFor(steamID);
    // notConnected / refused: a bulk run waits for the connection and sends a write again that got no answer, but not one that Steam refused
    if (!eng) return { ok: false, error: 'Bağlı değil.', notConnected: true };
    try { return { ok: true, result: await eng.setAchievements(appid, changes) }; }
    catch (e) { return { ok: false, error: e.message, refused: !!(e && (e.protectedFlag || /EResult/.test(String(e.message || '')))), notConnected: !eng.isConnected }; }
  });
};
