// Card farming per account: the farm controller of an account, the badge page watcher that counts the drops, achievements while farming,
// pausing for hour boosting and resuming, and what happens when all cards are collected. Also the Cards page: the drop list kept per account,
// the games that can still be refunded, and starting and stopping the farm.

module.exports = function init(ctx) {
  const { FarmController, accountBoostRunning, accountBroadcast, accountEvent, accountName, accountRunning, accounts, addDailyCard, addStat, app, ipcMain, log, logger, sendRaw, slotOf } = ctx;

  // ---- Card farming (per account) ----
  // The badge page is watched in the MAIN PROCESS and per account. The interface used to poll only
  // the account on screen once a minute; a card dropped on a background account was not counted, and a game that ran
  // out of cards never left the queue. The interval is deliberately 3 minutes: on a big library the badge page is
  // several pages and several accounts may be running at the same time.
  const CARD_WATCH_MS = 3 * 60 * 1000;
  function cardFarmOptions(steamID) {
    return {
      autoNext: ctx.settingFor(steamID, 'autoNextGame') !== false,
      maxGames: ctx.settingFor(steamID, 'cardMaxGames'),
      fastMinPlaytimeMin: ctx.settingFor(steamID, 'fastMinPlaytimeMin'),
      fastRotateMinSec: ctx.settingFor(steamID, 'fastRotateMinSec'),
      fastRotateMaxSec: ctx.settingFor(steamID, 'fastRotateMaxSec'),
    };
  }
  // The "When all cards are collected" action set to "Close the app". The check is repeated after a grace period so a job that was
  // paused for another one (resumeFarm) or a second account that is still working keeps the app open.
  let exitTimer = null;
  function scheduleExitWhenIdle(steamID) {
    if (exitTimer) return;
    log('info', 'all cards collected: closing the app in 20 s if nothing else is running');
    exitTimer = setTimeout(() => {
      exitTimer = null;
      if (ctx.settingFor(steamID, 'farmFinishedAction') !== 'exit') return;
      let busy = false;
      accounts.forEach((s) => { if (accountRunning(s) || (s && s.pendingFarm)) busy = true; });
      if (busy) { log('info', 'close cancelled: a job is still running'); return; }
      log('info', 'closing the app: every job is finished');
      ctx.isQuitting = true;
      app.quit();
    }, 20000);
  }
  // "When all cards are collected" set to "Start hour boosting": the account's remembered hour-boost list starts running,
  // as the Hour Booster page would start it without sync (the page's own options such as sequential idling are not applied here).
  async function startBoostAfterCards(steamID) {
    const s = accounts.get(steamID);
    if (!s || !s.engine || !s.ready || accountBoostRunning(s) || s.realistic) return;
    try {
      const ids = ctx.accountData(steamID).boostGameIds || [];
      if (!ids.length) {
        log('info', '[' + accountName(steamID) + '] cards done, no hour-boost list saved: nothing to start');
        accountEvent(steamID, { typeName: 'cardStopped', feedEntry: { kind: 'card', title: 'Kart Düşürme', text: 'Saat yükseltme listesi boş olduğu için başlatılmadı.', status: 'Uyarı' } });
        return;
      }
      const owned = new Map((await s.engine.getOwnedGames()).map((o) => [o.appid, o]));
      const limit = Math.max(1, Math.min(32, +ctx.settingFor(steamID, 'boostMaxGames') || 32));
      const games = ids.filter((id) => owned.has(id)).slice(0, limit)
        .map((id) => ({ appid: id, name: owned.get(id).name, playtimeMin: owned.get(id).playtimeForever || 0 }));
      if (!games.length || accountBoostRunning(s) || s.realistic) return;
      ctx.boostStart(steamID, { appids: games.map((g) => g.appid), durationMs: 0, games, allItems: null });
      log('info', '[' + accountName(steamID) + '] cards done: hour boosting started (' + games.length + ' games)');
      accountEvent(steamID, { typeName: 'boostStarted', feedEntry: { kind: 'hours', title: 'Saat Yükseltme', text: 'Kartlar bitti; saat yükseltme başladı.', status: 'Çalışıyor' } });
    } catch (e) { log('warn', '[' + accountName(steamID) + '] starting hour boosting after the cards failed: ' + (e && e.message)); }
  }
  function farmBroadcast(steamID) {
    const broadcast = accountBroadcast(steamID);
    return (channelName, payloadData) => {
      broadcast(channelName, payloadData);
      if (channelName !== 'farm:tick' || !payloadData || payloadData.running) return;
      const s = accounts.get(steamID);
      stopCardWatcher(s);
      if (payloadData.cause === 'finished' && payloadData.wasRunning) {
        log('info', '[' + accountName(steamID) + '] card farming done: all cards collected');
        accountEvent(steamID, {
          typeName: 'cardsDone',
          feedEntry: { kind: 'card', title: 'Kart Düşürme', text: 'Tüm kartlar toplandı.', status: 'Başarılı' },
        });
        resumeFarm(steamID);
        if (ctx.settingFor(steamID, 'farmFinishedAction') === 'exit') scheduleExitWhenIdle(steamID);
        else if (ctx.settingFor(steamID, 'farmFinishedAction') === 'boost') startBoostAfterCards(steamID);
      } else if ((payloadData.cause === 'duration' || payloadData.cause === 'gameFinished') && payloadData.wasRunning) {
        // "Move on when a game is done" is off: it says why it stopped, otherwise the user
        // thought the job had closed on its own.
        accountEvent(steamID, {
          typeName: 'cardStopped',
          feedEntry: { kind: 'card', title: 'Kart Düşürme', status: 'Durdu',
            text: payloadData.cause === 'duration'
              ? 'Oyunun süresi doldu; sıradakine geçme kapalı olduğundan durdu.'
              : 'Oyunun kartları bitti; sıradakine geçme kapalı olduğundan durdu.' },
        });
      }
    };
  }
  function startCardFarm(steamID, mode, games, durationMs, extra) {
    const s = slotOf(steamID);
    if (!s.engine || !s.ready) return false;
    if (!s.farm) s.farm = new FarmController(s.engine, farmBroadcast(steamID), 'card');
    s.farm.engine = s.engine;
    const proceed = !!(extra && extra.proceeding);
    log('info', `[${accountName(steamID)}] farm ${proceed ? 'resume' : 'start'}: mode=${mode} games=${(games || []).length} duration=${durationMs}ms`);
    s.farm.start(mode, games || [], durationMs, { ...cardFarmOptions(steamID), ...(extra || {}) });
    if (!proceed && s.farm.running) addStat(steamID, { sessions: 1 });
    if (s.farm.running) startCardWatcher(steamID, games || []);
    return true;
  }
  // Playtime is not on the badge page; it is carried over from the last known list and the queue (fast mode needs it).
  function withPlaytimes(steamID, gameList, queue) {
    const playtimes = new Map();
    const v = ctx.accountData(steamID);
    ((v.lists && v.lists.drop) || []).forEach((g) => playtimes.set(g.appid, g.playtimeMin || 0));
    (queue || []).forEach((g) => playtimes.set(g.appid, g.playtimeMin || playtimes.get(g.appid) || 0));
    return gameList.map((g) => ({ ...g, playtimeMin: playtimes.get(g.appid) || 0 }));
  }
  // Start on the Card Farming page or the overview. The page sends the list it last read, which can be hours old: a game whose cards had all dropped
  // in the meantime went into the queue and was played for nothing (4.3.6). The badge page is read again first; a game it no longer lists (a complete
  // read) or marks as done stays out, and with no game left nothing starts. When the read fails the page's list is used, as before.
  // seq: a Stop pressed while the page is read wins (startSeq goes up).
  async function startCardFarmFromPage(steamID, mode, games, durationMs) {
    const s = slotOf(steamID);
    const seq = s.farmStartSeq = (s.farmStartSeq || 0) + 1;
    let queue = (games || []).slice();
    if (queue.length && s.engine && s.ready) {
      try {
        const { gameEntries, finishedOnes, complete } = await s.engine.getDropGames(true);
        const fresh = new Map(gameEntries.map((g) => [g.appid, g]));
        const before = queue.length;
        queue = queue.filter((g) => fresh.has(g.appid) || (!complete && !finishedOnes.has(g.appid)))
          .map((g) => (fresh.has(g.appid) ? { ...g, remaining: fresh.get(g.appid).remaining, name: fresh.get(g.appid).name || g.name } : g));
        if (queue.length < before) log('info', '[' + accountName(steamID) + '] farm start: ' + (before - queue.length) + ' game(s) without cards left out');
        const current = withPlaytimes(steamID, gameEntries, games);
        if (complete) storeLists('drop', current, steamID);
        if (steamID === ctx.activeSteamID) sendRaw('farm:list', { steamID, games: current, sessionDropped: 0, droppedItems: 0 });
      } catch (e) {
        log('warn', '[' + accountName(steamID) + '] farm start: the badge page could not be read, the list of the page is used: ' + (e && e.message));
      }
    }
    if (s.farmStartSeq !== seq) return false;            // stopped, or started again, while the page was read
    if (!queue.length) {
      log('info', '[' + accountName(steamID) + '] farm start: no game with cards left');
      accountBroadcast(steamID)('farm:tick', { running: false, cause: 'noCards', wasRunning: false });
      accountEvent(steamID, { typeName: 'cardStopped', feedEntry: { kind: 'card', title: 'Kart Düşürme', text: 'Kartı kalan oyun yok.', status: 'Uyarı' } });
      return false;
    }
    return startCardFarm(steamID, mode, queue, durationMs);
  }
  function startCardWatcher(steamID, gameList) {
    const s = accounts.get(steamID);
    if (!s) return;
    const old = s.watcher;
    stopCardWatcher(s);
    // The wait for the next achievement of "Unlock achievements while farming" counts from the last unlock of the ACCOUNT, kept in its file: it used to start
    // again with every start of the app, so an app that was closed and opened every half hour or so never reached the 20 to 40 minutes (13 hours, no unlock).
    // An account that never unlocked one starts counting at its first farm, and keeps that time over restarts.
    const v = ctx.accountData(steamID);
    if (!(v.farmAchAt > 0)) { v.farmAchAt = Date.now(); ctx.writeAccountDataDelayed(steamID); }
    s.watcher = {
      timer: null, achievementTimer: null, occupiedFlag: false, achievementBusy: false, failure: 0,
      // When continuing (a settings change) the previous measurement is kept, otherwise the drop in between would be lost.
      leftover: old && old.leftover ? old.leftover : new Map((gameList || []).map((g) => [g.appid, g.remaining])),
      nameList: new Map((gameList || []).map((g) => [g.appid, g.name])),
      sessionDropped: old ? old.sessionDropped || 0 : 0,
      lastAchievement: old ? old.lastAchievement || 0 : v.farmAchAt,
    };
    s.watcher.timer = setInterval(() => watchCards(steamID), CARD_WATCH_MS);
    s.watcher.achievementTimer = setInterval(() => openCardAchievements(steamID), 60000);
  }
  function stopCardWatcher(s) {
    if (!s || !s.watcher) return;
    if (s.watcher.timer) clearInterval(s.watcher.timer);
    if (s.watcher.achievementTimer) clearInterval(s.watcher.achievementTimer);
    s.watcher.timer = null; s.watcher.achievementTimer = null;
  }
  async function watchCards(steamID) {
    const s = accounts.get(steamID);
    if (!s || !s.watcher || !s.farm || !s.farm.running || !s.engine || !s.ready) return;
    const trace = s.watcher;
    if (trace.occupiedFlag) return;
    trace.occupiedFlag = true;
    try {
      const { gameEntries: gameList, finishedOnes: finished, complete } = await s.engine.getDropGames(true);
      trace.failure = 0;
      const current = withPlaytimes(steamID, gameList, s.farm.games);
      const newItem = new Map(current.map((g) => [g.appid, g]));
      let droppedNow = 0;
      trace.leftover.forEach((earlier, appid) => {
        let currentTime = newItem.has(appid) ? newItem.get(appid).remaining : null;
        if (currentTime == null && finished.has(appid)) currentTime = 0;
        if (currentTime == null || !(currentTime < earlier)) return;
        const count = earlier - currentTime;
        droppedNow += count;
        const name = (newItem.get(appid) && newItem.get(appid).name) || trace.nameList.get(appid) || ('App ' + appid);
        accountEvent(steamID, {
          typeName: 'cardDropped', appid, displayName: name, itemCount: count,
          feedEntry: { kind: 'card', title: '# kart düştü'.replace('#', count), text: name, status: 'Başarılı' },
        });
      });
      current.forEach((g) => { trace.leftover.set(g.appid, g.remaining); trace.nameList.set(g.appid, g.name); });
      finished.forEach((id) => trace.leftover.set(id, 0));
      if (droppedNow) {
        trace.sessionDropped += droppedNow;
        addDailyCard(steamID, droppedNow);
        addStat(steamID, { cardsDropped: droppedNow });
      }
      storeLists('drop', current, steamID);
      if (steamID === ctx.activeSteamID) sendRaw('farm:list', { steamID, games: current, sessionDropped: trace.sessionDropped, droppedItems: droppedNow });
      s.farm.updateGames(current, finished, { complete });
    } catch (e) {
      trace.failure++;
      log('warn', '[' + accountName(steamID) + '] badge watcher: ' + (e && e.message));
    } finally {
      trace.occupiedFlag = false;
    }
  }
  // "Unlock achievements while farming" (farmAchUnlock). It was in the interface and only worked for the account on screen,
  // while the window was open. One achievement every 20 to 40 minutes (random), so a long farm opens a few, not dozens.
  async function openCardAchievements(steamID) {
    if (!ctx.settingFor(steamID, 'farmAchUnlock')) return;
    const s = accounts.get(steamID);
    if (!s || !s.watcher || !s.farm || !s.farm.running || !s.engine || !s.ready) return;
    const trace = s.watcher;
    if (!trace.achievementWait) trace.achievementWait = (20 + Math.random() * 20) * 60000;
    if (trace.achievementBusy || Date.now() - (trace.lastAchievement || 0) < trace.achievementWait) return;
    const appid = s.farm.currentActiveAppid;
    if (!appid) return;
    trace.achievementBusy = true;
    try {
      const data = await s.engine.getAchievements(appid);
      const locked = ((data && data.achievements) || []).filter((a) => !a.achieved && !a.protectedFlag);
      if (!locked.length) return;
      const picked = ctx.settingFor(steamID, 'achSpread') ? locked[Math.floor(Math.random() * locked.length)] : locked[0];
      await s.engine.setAchievements(appid, [{ apiName: picked.apiName, unlock: true }]);
      trace.lastAchievement = Date.now();
      trace.achievementWait = 0;
      const v = ctx.accountData(steamID);
      v.farmAchAt = trace.lastAchievement;
      v.achLog.unshift({ appid, game: data.gameName || null, apiName: picked.apiName, name: picked.name, unlock: true, ts: Date.now() });
      logger.event(steamID, 'ach.unlock', 'app=' + appid + ' api=' + picked.apiName + ' by=farm');
      if (v.achLog.length > 2000) v.achLog.length = 2000;
      ctx.writeAccountDataDelayed(steamID);
      accountEvent(steamID, {
        typeName: 'achievementUnlocked', appid, displayName: picked.name,
        feedEntry: { kind: 'card', title: 'Başarım açıldı', text: picked.name, status: 'Başarılı' },
      });
    } catch (e) {
      log('warn', '[' + accountName(steamID) + '] could not unlock an achievement during farming: ' + (e && e.message));
    } finally {
      trace.achievementBusy = false;
    }
  }
  // "Pause farming while boosting hours". The setting's description said "when hour boosting ends
  // card farming continues where it left off" but the code only stopped it; it never
  // started again. Now the paused job is kept and resumed when hour boosting ends.
  function delayFarm(steamID, reasonWhy) {
    const s = accounts.get(steamID);
    if (!s || !s.farm || !s.farm.running) return false;
    const position = s.farm.location();          // first: credit the warm-up progress to the games in fast mode
    s.pendingFarm = {
      mode: s.farm.mode, games: s.farm.games.map((g) => ({ ...g })),
      durationMs: s.farm.durationMs, location: position,
    };
    s.farm.stop('boost');
    log('info', '[' + accountName(steamID) + '] card farming paused: ' + reasonWhy);
    accountEvent(steamID, {
      typeName: 'cardPaused',
      feedEntry: { kind: 'card', title: 'Kart Düşürme', text: 'Saat yükseltme sürerken duraklatıldı.', status: 'Uyarı' },
    });
    return true;
  }
  // forceIt: resume even if hour boosting continues (the "pause" setting was turned off).
  function resumeFarm(steamID, forceIt) {
    const s = accounts.get(steamID);
    if (!s || !s.pendingFarm || s.realistic) return;
    if (!forceIt && accountBoostRunning(s)) return;
    if (!s.ready || !s.engine) return;
    const b = s.pendingFarm;
    s.pendingFarm = null;
    // Options come from the CURRENT settings (cardFarmOptions); the old options of the paused job
    // used to be restored, a setting that changed in between did not reach the resumed job.
    startCardFarm(steamID, b.mode, b.games, b.durationMs, { proceeding: b.location });
    accountEvent(steamID, {
      typeName: 'cardResumed',
      feedEntry: { kind: 'card', title: 'Kart Düşürme', text: 'Kaldığı yerden sürüyor.', status: 'Çalışıyor' },
    });
  }

  // The last fetched lists are kept in the account's own file. The purpose: at startup the Overview should not
  // wait empty. The badge page and the library call take a few seconds; during
  // that time "Total cards" and "Library" showed a dash. Now the last known values are
  // drawn instantly and overwritten when the fresh data comes.
  function storeLists(field, payloadData, steamID) {
    const id = steamID || ctx.activeSteamID;
    const v = ctx.accountData(id);
    v.lists = { ...(v.lists || {}), [field]: payloadData, [field + 'Ts']: Date.now() };
    ctx.writeAccountDataDelayed(id);
  }
  ipcMain.handle('engine:lastLists', () => {
    const v = ctx.activeAccountData();
    return { ok: true, ...(v.lists || {}) };
  });

  // Games of an account that can still be refunded: bought within REFUND_DAYS and played under REFUND_MAX_MIN. Cached for ten
  // minutes per account. When Steam does not answer the answer is "none", so the farm is not held back by a failed lookup.
  const REFUND_DAYS = 14, REFUND_MAX_MIN = 120, REFUND_CACHE_MS = 10 * 60000;
  const refundCache = new Map();   // steamID -> { at, ids: Set }
  async function refundableAppIds(steamID, playtimes) {
    const s = accounts.get(steamID);
    if (!s || !s.engine || !s.ready) return new Set();
    let hit = refundCache.get(steamID);
    if (!hit || Date.now() - hit.at > REFUND_CACHE_MS) {
      try { hit = { at: Date.now(), ids: await s.engine.getRecentAppIds(REFUND_DAYS) }; }
      catch (e) { log('warn', '[' + ctx.accountName(steamID) + '] recent purchases could not be read: ' + (e && e.message)); hit = { at: Date.now() - REFUND_CACHE_MS + 60000, ids: new Set() }; }
      refundCache.set(steamID, hit);
    }
    return new Set([...hit.ids].filter((id) => (playtimes.get(id) || 0) < REFUND_MAX_MIN));
  }
  ipcMain.handle('engine:dropGames', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try {
      const games = await ctx.engine.getDropGames();
      // The badge page does not give the playtime; but fast mode needs it for the "2 hour" rule
      // (Steam only starts dropping cards once a game passes 2 hours). We merge the time from the owned game
      // list. If it cannot be obtained the games count as having no time (0 min).
      let mins = new Map();
      try {
        const owned = await ctx.engine.getOwnedGames();
        owned.forEach((o) => mins.set(o.appid, o.playtimeForever || 0));
      } catch (e) { log('warn', 'could not get the playtime: ' + e.message); }
      const output = games.map((g) => ({ ...g, playtimeMin: mins.get(g.appid) || 0 }));
      storeLists('drop', output);
      const refundIds = ctx.settingFor(ctx.activeSteamID, 'farmSkipRecent') ? [...await refundableAppIds(ctx.activeSteamID, mins)] : [];
      return { ok: true, games: output, refundIds };
    } catch (e) { return { ok: false, error: e.message }; }
  });

  // The Cards page: start and stop the card farm of the account on screen.
  ipcMain.on('engine:startFarm', (_e, { mode, games, durationMs }) => {
    if (!ctx.engineReady || !ctx.engine || !ctx.activeSteamID) return;
    // The card threshold was REMOVED: every game with cards left joins the queue. The threshold silently skipped games
    // with a single card left and led to the "why is it not dropping" question.
    const s = slotOf(ctx.activeSteamID);
    s.pendingFarm = null;
    ctx.cancelSettingWaits(s, 'card');
    // the badge page is read again before the queue is made (cardfarm.js startCardFarmFromPage)
    startCardFarmFromPage(ctx.activeSteamID, mode, games || [], durationMs);
  });
  ipcMain.on('engine:stopFarm', () => {
    const s = accounts.get(ctx.activeSteamID);
    if (!s) return;
    s.farmStartSeq = (s.farmStartSeq || 0) + 1;      // a start still reading the badge page does not start after this
    s.pendingFarm = null;
    ctx.cancelSettingWaits(s, 'card');
    if (s.farm && s.farm.running) s.farm.stop('user');
  });

  return { delayFarm, refundableAppIds, resumeFarm, startCardFarm, startCardFarmFromPage, stopCardWatcher, storeLists };
};
