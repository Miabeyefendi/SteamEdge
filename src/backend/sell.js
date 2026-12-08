// Selling on the market: the fee calculation, listing an item and the account's own listings (see also market.js for prices).
// Every request goes through the market gate. Everything arrives through `ctx`.

module.exports = function init(ctx) {
  const { accounts, ct, engineFor, inventorySources, ipcMain, log, steamFee } = ctx;

  // ---- SALE ----
  // Steam's fee calculation (see src/services/steamFee.js). toplamlar: the amounts the buyer pays,
  // in cents. Returns: for each, the amount that will go to Steam and the real price at which the listing
  // will appear on the market.
  ipcMain.handle('engine:saleFee', async (_e, totals) => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    let wallet = null;
    try {
      // Through the market gate, so it does not race the price queue, and with a limit so a slow Steam cannot hold the sale screen.
      wallet = await ctx.withTimeout(ctx.marketGate(() => ctx.engine.walletInfo()), 25000, 'zaman aşımı');
    } catch (e) {
      log('warn', 'could not read the wallet fee fields: ' + (e && e.message));
      return { ok: false, error: ct('Steam ücret hesabı yüklenemedi:') + ' ' + ct((e && e.message) || '') };
    }
    // The fee fields also go to the page: with them it can work the amounts out at once while Steam's own script is not answering.
    const fee = {
      pct: parseFloat(wallet.wallet_fee_percent != null ? wallet.wallet_fee_percent : 0.05),
      pubPct: parseFloat(wallet.wallet_publisher_fee_percent_default != null ? wallet.wallet_publisher_fee_percent_default : 0.10),
      min: parseInt(wallet.wallet_fee_minimum != null ? wallet.wallet_fee_minimum : 1, 10),
      base: parseInt(wallet.wallet_fee_base != null ? wallet.wallet_fee_base : 0, 10),
    };
    try {
      const outcome = await ctx.withTimeout(steamFee().compute(wallet, Array.isArray(totals) ? totals.slice(0, 5000) : []), 25000, 'zaman aşımı');
      return { ok: true, outcomeData: outcome, rate: ctx.engine.currencyCode(), fee };
    } catch (e) {
      log('warn', 'could not calculate the sale fee: ' + (e && e.message));
      return { ok: false, error: ct('Steam ücret hesabı yüklenemedi:') + ' ' + ct((e && e.message) || ''), fee };
    }
  });

  // What Steam's listing error means. ACCOUNT TRUSTWORTHINESS decides Steam's listing limit:
  // a new account can be stopped after 10-15 listings, an old account can list 80+ at
  // once. Continuing after hitting the limit only piles up errors;
  // the safest way is to stop and tell the user.
  //   limit  : Steam stopped listing (too many listings awaiting confirmation, too many requests, wallet cap)
  //   skip   : this item cannot be listed (it already has a listing awaiting confirmation, not in the inventory); move on to the next
  //   general: reason unclear; if it happens twice in a row it is treated like a limit
  function saleErrorType(e) {
    const m = String((e && (e.steamMessage || e.message)) || '');
    const http = e && e.httpStatus;
    if (/already have a listing|no longer in your inventory|not allowed to be traded|specified item/i.test(m)) return 'skip';
    if (http === 429 || http === 503 || http === 502
        || /too many|pending confirmation|previous action|wallet|maximum|exceed|rate limit|try again later/i.test(m)) return 'limit';
    return 'general';
  }
  // Listing is the most sensitive request an account makes. Every listing goes through the market gate (one at a time, with the
  // price queue, at least SELL_GAP_MS apart), and an asset that is being listed or was listed a moment ago is not sent again:
  // pressing Sell twice, or two screens asking for the same item, cannot send the same request twice.
  const SELL_GAP_MS = 1500;
  const SELL_REPEAT_MS = 10 * 60 * 1000;
  const sellInFlight = new Set();
  const sellDone = new Map();
  // appid and contextId say where the item lives (a game's backpack); without them it is a Steam community item (753, 6).
  ipcMain.handle('engine:sellItem', async (_e, { assetId, priceCents, amount, appid, contextId, steamID: owner }) => {
    // the account the sale started on: a batch that waited minutes must not list on the account that is on screen now
    const eng = engineFor(owner);
    if (!eng) return { ok: false, error: 'Bağlı değil.', typeName: 'limit' };
    const source = inventorySources.validSource(appid == null ? null : { appid, contextId });
    if (!source) return { ok: false, error: ct('Geçersiz envanter.'), typeName: 'skip' };
    const steamID = owner && accounts.has(String(owner)) ? String(owner) : ctx.activeSteamID;
    const key = steamID + ':' + (source.appid === inventorySources.COMMUNITY.appid ? '' : source.appid + ':') + String(assetId);
    const earlier = sellDone.get(key);
    if (sellInFlight.has(key) || (earlier && Date.now() - earlier < SELL_REPEAT_MS)) {
      return { ok: false, error: ct('Bu öğe için istek zaten gönderildi.'), typeName: 'skip' };
    }
    sellInFlight.add(key);
    try {
      const result = await ctx.marketGate(() => eng.sellItem(assetId, priceCents, amount || 1, source.appid, source.contextId), SELL_GAP_MS);
      sellDone.set(key, Date.now());
      // The statistic is the number of items "put on sale": a listing was made, whether it sold is not known. The amount is
      // what the seller will keep (Steam's cut deducted); "Average sale" is computed from it.
      const count = amount || 1;
      ctx.addStat(steamID, { cardsSold: count, saleAmount: (+priceCents || 0) * count, pricedForSale: count });
      return { ok: true, result };
    } catch (e) {
      return { ok: false, error: (e && e.message) || 'Listeleme reddedildi', typeName: saleErrorType(e), http: (e && e.httpStatus) || null };
    } finally {
      sellInFlight.delete(key);
    }
  });

  // ================== MY LISTINGS ==================
  // Both go through the market gate so they never race the price queue.
  ipcMain.handle('market:myListings', async () => {
    if (!ctx.engineReady || !ctx.engine) return { ok: false, error: 'Bağlı değil.' };
    try { return { ok: true, data: await ctx.marketGate(() => ctx.engine.getMyListings()) }; }
    catch (e) { return { ok: false, error: (e && e.message) || 'Pazar ilanları alınamadı.' }; }
  });
  ipcMain.handle('market:removeListing', async (_e, arg) => {
    // { listingId, steamID }: the account the listings were read from (the old form, a bare id, means the account on screen)
    const listingId = arg && typeof arg === 'object' ? arg.listingId : arg;
    const eng = engineFor(arg && typeof arg === 'object' ? arg.steamID : null);
    if (!eng) return { ok: false, error: 'Bağlı değil.' };
    try { await ctx.marketGate(() => eng.removeListing(listingId)); log('info', 'market listing removed: ' + listingId); return { ok: true }; }
    catch (e) { return { ok: false, error: (e && e.message) || 'İlan iptal edilemedi.', rateLimited: !!(e && e.rateLimited) }; }
  });
};
