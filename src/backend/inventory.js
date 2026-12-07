// The Inventory page: the items of the Steam community inventory or of a game's backpack, the sources list, the CSV export and opening booster packs.
// Everything it needs from main.js arrives through `ctx`.

module.exports = function init(ctx) {
  const { app, ct, dialog, fs, inventorySources, ipcMain, log, path, toCsv } = ctx;

  // "Export CSV" on the Inventory page: the page sends the rows it shows, this writes them where the user chooses.
  ipcMain.handle('inventory:exportCsv', async (_e, rows) => {
    if (!Array.isArray(rows) || !rows.length || rows.length > 200000 || !rows.every((r) => Array.isArray(r) && r.length < 40)) return { ok: false, error: 'Dışa aktarılacak satır yok.' };
    const stamp = new Date().toISOString().slice(0, 10);
    const r = await dialog.showSaveDialog(ctx.win, {
      title: ct('Envanteri CSV olarak kaydet'),
      defaultPath: path.join(app.getPath('documents'), 'steamedge-inventory-' + stamp + '.csv'),
      filters: [{ name: 'CSV', extensions: ['csv'] }],
    });
    if (r.canceled || !r.filePath) return { ok: false, canceled: true };
    try {
      // the BOM makes Excel read the text as UTF-8
      fs.writeFileSync(r.filePath, '\ufeff' + toCsv(rows), 'utf8');
      log('info', 'inventory exported: ' + rows.length + ' rows');
      return { ok: true, file: r.filePath, count: rows.length - 1 };
    } catch (e) { return { ok: false, error: (e && e.message) || 'Dosya yazılamadı.' }; }
  });

  // arg (optional): { appid, contextId, appName } - the backpack of a game instead of the Steam community inventory.
  // `incomplete` says a later page of a big inventory was refused: the items are only a part of it.
  ipcMain.handle('engine:inventory', async (_e, arg) => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    const source = inventorySources.validSource(arg);
    if (!source) return { ok: false, error: ct('Geçersiz envanter.') };
    try {
      const items = await ctx.engine.getInventory(source.appid, source.contextId, (arg && arg.appName) ? String(arg.appName).slice(0, 80) : null);
      return { ok: true, items, incomplete: !!items.incomplete };
    } catch (e) { return { ok: false, error: e.message }; }
  });
  // The games the account has items in (the source list of the Inventory page). Steam's inventory page is read once in ten minutes.
  let inventorySourcesCache = null;
  ipcMain.handle('engine:inventorySources', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    const who = ctx.activeSteamID;
    if (inventorySourcesCache && inventorySourcesCache.steamID === who && Date.now() - inventorySourcesCache.ts < 10 * 60 * 1000) return inventorySourcesCache.value;
    try {
      const got = await ctx.marketGate(() => ctx.engine.getInventorySources());
      const value = { ok: true, found: got.found, list: got.list };
      inventorySourcesCache = { steamID: who, ts: Date.now(), value };
      return value;
    } catch (e) { return { ok: false, error: e.message }; }
  });








  ipcMain.handle('engine:unpackBooster', async (_e, { assetId, appid }) => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try { return await ctx.marketGate(() => ctx.engine.unpackBooster(assetId, appid)); }
    catch (e) { return { ok: false, error: (e && e.message) || 'Booster paketi açılamadı' }; }
  });

};
