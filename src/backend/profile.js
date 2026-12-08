// The profile of the account on screen: name, avatar and level, the custom address and the account card details (Settings > Account).
// Each answer is kept in the account's own file, so the next start shows it before Steam answers. Everything arrives through `ctx`.

module.exports = function init(ctx) {
  const { ipcMain } = ctx;

  // Own Steam profile (avatar/name/level) via protocol.
  ipcMain.handle('engine:profile', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try {
      const profileData = await ctx.engine.getProfile();
      // Write the last known profile to the account's own file. So that at the next startup the interface can show
      // the name, avatar and level without waiting for the Steam session to be established: logging
      // on takes seconds and during that time a dash sat on the screen.
      const v = ctx.activeAccountData();
      v.profileInfo = { ...(v.profileInfo || {}), ...profileData, ts: Date.now() };
      ctx.writeAccountData(ctx.activeSteamID);
      return { ok: true, profile: v.profileInfo };
    } catch (e) { return { ok: false, error: e.message }; }
  });

  // Custom profile address (steamcommunity.com/id/<name>). Separate from the profile call: it is not in the
  // protocol, it is read from the web page and nobody should hold the name/avatar waiting for it.
  ipcMain.handle('engine:vanity', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try {
      const vanity = await ctx.engine.getVanityURL();
      const v = ctx.activeAccountData();
      v.profileInfo = { ...(v.profileInfo || {}), vanity };
      ctx.writeAccountData(ctx.activeSteamID);
      return { ok: true, vanity };
    } catch (e) { return { ok: false, error: e.message }; }
  });

  // The account card's details (see SteamEngine.getAccountDetails). Kept in the account's own file next to the profile, so the card is full at once on the next start.
  ipcMain.handle('engine:accountDetails', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try {
      const details = await ctx.engine.getAccountDetails();
      const v = ctx.activeAccountData();
      v.profileInfo = { ...(v.profileInfo || {}), details: { ...details, ts: Date.now() } };
      ctx.writeAccountData(ctx.activeSteamID);
      return { ok: true, details: v.profileInfo.details };
    } catch (e) { return { ok: false, error: e.message }; }
  });
};
