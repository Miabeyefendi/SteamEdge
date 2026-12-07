// The app itself, not an account: the machine and memory figures, the version, the log files, desktop notifications and external links.
// Everything arrives through `ctx`.

module.exports = function init(ctx) {
  const { app, fs, ipcMain, log, LOG_DIR, logger, NOTIF_ICON, Notification, os, session, shell } = ctx;

  // What the machine has, for Settings > Modules > "Set up for this computer"
  ipcMain.handle('app:hardware', () => {
    let gpu = 'unknown';
    try { gpu = (app.getGPUFeatureStatus() || {}).gpu_compositing || 'unknown'; } catch (_) {}
    return { cores: os.cpus().length || 0, memGB: Math.round(os.totalmem() / (1024 * 1024 * 1024)), gpuCompositing: gpu };
  });

  // The app's real memory use, process by process. So that the answer to "how much RAM does it eat" is not a guess
  // Settings > Advanced shows this live. Electron runs multi process: five separate SteamEdge
  // rows show up in Task Manager, the user had to add them up one by one.
  // tek tek toplamasi gerekiyordu.
  ipcMain.handle('app:memory', () => {
    const measurements = app.getAppMetrics();
    const processes = measurements.map((p) => ({
      typeName: p.type,
      kb: (p.memory && (p.memory.privateBytes || p.memory.workingSetSize)) || 0,
    }));
    return {
      totalKb: processes.reduce((t, p) => t + p.kb, 0),
      processList: processes,
      gpuOn: ctx.settings.hwAccel !== false,
    };
  });
  // Empty the image and network cache. NO loss of settings, session or data - only things that can be
  // downloaded again go. The most direct way to win memory back in long sessions.
  ipcMain.handle('app:memoryClear', async () => {
    const earlier = app.getAppMetrics().reduce((t, p) => t + ((p.memory && p.memory.workingSetSize) || 0), 0);
    try {
      await session.defaultSession.clearCache();
      if (ctx.win && !ctx.win.isDestroyed()) ctx.win.webContents.session.clearCodeCaches({ urls: [] });
    } catch (e) { return { ok: false, error: e.message }; }
    await new Promise((r) => setTimeout(r, 600));
    const later = app.getAppMetrics().reduce((t, p) => t + ((p.memory && p.memory.workingSetSize) || 0), 0);
    log('info', 'cache cleared: ' + Math.round((earlier - later) / 1024) + ' MB');
    return { ok: true, gainKb: Math.max(0, earlier - later) };
  });

  ipcMain.handle('app:info', () => ({
    versionStr: app.getVersion(),
    electron: process.versions.electron,
    node: process.versions.node,
    chrome: process.versions.chrome,
    packaged: app.isPackaged,
  }));

  // ---- log files (Settings > Advanced) ----
  ipcMain.handle('log:write', (_e, { level, msg }) => { log(level || 'info', '[ui] ' + msg); return true; });
  // Says so if the folder or file does not exist yet (logging off or nothing written); the
  // button used to silently do nothing.
  async function openLogPath(p, missing) {
    if (!fs.existsSync(p)) return { ok: false, error: missing };
    const errorInfo = await shell.openPath(p);
    return errorInfo ? { ok: false, error: errorInfo } : { ok: true };
  }
  ipcMain.handle('log:open', () => openLogPath(LOG_DIR, 'Kayıt klasörü henüz oluşmadı.'));
  ipcMain.handle('log:openConnection', () => openLogPath(logger.files.connection, 'Bağlantı kaydı henüz oluşmadı.'));
  // Settings > Connection history: the last 24 hours of the account on screen, from the same lines connection.log holds
  const CONNECTION_SUMMARY_MS = 24 * 3600 * 1000;
  ipcMain.handle('log:connectionSummary', () => {
    if (!ctx.activeSteamID) return { ok: false };
    return { ok: true, spanMs: CONNECTION_SUMMARY_MS, ...logger.connectionSummary(ctx.activeSteamID, CONNECTION_SUMMARY_MS) };
  });

// Desktop notification - sent from the main process instead of the HTML5 Notification in the renderer.
// The result returns to the renderer so the "Test bildirimi" button can really say what happened.
  ipcMain.handle('notify:show', (_e, { title, body }) => {
    if (!Notification.isSupported()) {
      log('warn', 'notifications not supported (isSupported=false)');
      return { ok: false, error: 'İşletim sistemi bildirimleri desteklemiyor.' };
    }
    try {
      const n = new Notification({
        title: title || 'SteamEdge',
        body: body || '',
        icon: fs.existsSync(NOTIF_ICON) ? NOTIF_ICON : undefined,
        silent: true,   // we play the sound ourselves (the tone chosen in the settings)
      });
      n.on('click', () => ctx.showWindow());
      n.show();
      log('debug', 'notification sent: ' + (title || ''));
      return { ok: true };
    } catch (e) {
      log('warn', 'notification error: ' + (e && e.message));
      return { ok: false, error: (e && e.message) || 'bilinmeyen hata' };
    }
  });

  // External links - only the expected domain names (so a random URL cannot be opened).
  ipcMain.on('open:external', (_e, url) => {
    if (typeof url !== 'string') return;
    // The "Open release page" button of the update window opens the release address; the allow
    // list used to recognise only the profile address and the button silently did nothing.
    if (/^https:\/\/steamcommunity\.com\//.test(url) || /^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/?$/.test(url)
        || /^https:\/\/github\.com\/Miabeyefendi\/SteamEdge\/releases(\/[A-Za-z0-9_.\/-]*)?$/.test(url)) {
      shell.openExternal(url);
    }
  });
};
