    // Money and dates as the settings want them: the account's market currency (no conversion), the smallest market price, the time and date format.
    // Loaded right after common.js (main.html); every page uses these.

    // ---- Currency ----
    // Prices are fetched from Steam in the ACCOUNT's wallet currency and shown EXACTLY in that currency.
    // There is no conversion. If the currency is not known yet (the wallet event did not arrive) no symbol is printed -
    // a wrong symbol would mean silently presenting the amount as if it were another currency.
    const CUR_SYM = {
      USD:'$', EUR:'€', GBP:'£', TRY:'₺', RUB:'₽', BRL:'R$', JPY:'¥', CNY:'¥',
      CAD:'CA$', AUD:'A$', INR:'₹', UAH:'₴', PLN:'zł', KZT:'₸', ARS:'AR$', MXN:'MX$',
    };
    // The local name of the cent/kurus - for the unit of fields like "Undercut amount"
    const CUR_SUBUNIT = {
      USD:'sent', EUR:'sent', GBP:'peni', TRY:'kuruş', RUB:'kopek', BRL:'sentavo',
      JPY:'yen', CNY:'fen', CAD:'sent', AUD:'sent', INR:'paisa', UAH:'kopiyka',
      PLN:'grosz', KZT:'tıyın', ARS:'sentavo', MXN:'sentavo',
    };
    const CUR_LOCALE = {
      USD:'en-US', EUR:'de-DE', GBP:'en-GB', TRY:'tr-TR', RUB:'ru-RU', BRL:'pt-BR',
      JPY:'ja-JP', CNY:'zh-CN', CAD:'en-CA', AUD:'en-AU', INR:'en-IN', UAH:'uk-UA',
      PLN:'pl-PL', KZT:'kk-KZ', ARS:'es-AR', MXN:'es-MX',
    };
    // The ONE right source: the Steam account's own wallet currency. The user cannot choose.
    // Why: amounts are money; currency conversion is open to rounding + stale rate + conversion in the wrong direction
    // errors, and the sale price is already listed in the account's currency. So that the amount you see and the amount
    // sent to Steam are THE SAME, conversion was removed entirely.
    function acctCur(){ return (appSettings && appSettings.accountCurrency) || null; }
    function curCode(){ return acctCur(); }
    function curSym(){ const c = curCode(); return c ? (CUR_SYM[c] || (c + ' ')) : ''; }
    function curSubunit(){ const c = curCode(); return c ? (CUR_SUBUNIT[c] || 'birim') : 'birim'; }
    function fmtMoney(n){
      const c = curCode();
      const loc = CUR_LOCALE[c] || localCode();
      const v = +n || 0;
      // On the Steam market the lowest sale is 0.03; there is NO such price as 0.00. Values greater than zero
      // that look like 0.00 when rounded to two digits (sale history averages
      // can come with 3 digits) are written with their real digits instead of being shown as if they were zero.
      if (v > 0 && v < 0.005){
        return curSym() + v.toLocaleString(loc, { minimumFractionDigits:3, maximumFractionDigits:4 });
      }
      return curSym() + v.toLocaleString(loc, { minimumFractionDigits:2, maximumFractionDigits:2 });
    }
    // The lower limit of the Steam Community Market (in the account's currency). A listing cannot be made below this;
    // if a computed "value" falls below this limit the data is not reliable and is marked as such.
    const MARKET_MIN = { USD:0.03, EUR:0.03, GBP:0.02, TRY:0.23, RUB:1.00, BRL:0.10, JPY:3, CNY:0.23,
                         CAD:0.04, AUD:0.05, INR:2.00, UAH:1.00, PLN:0.11, KZT:12, ARS:2.00, MXN:0.50 };
    function marketMin(){ const c = curCode(); return (c && MARKET_MIN[c] != null) ? MARKET_MIN[c] : 0.03; }

    // "Time format" - 24 hour / 12 hour (AM-PM)
    function fmtClock(d){
      const use12 = (typeof appSettings==='object' && appSettings && String(appSettings.timeFormat)==='12');
      return new Date(d).toLocaleTimeString(localCode(), { hour:'2-digit', minute:'2-digit', second:'2-digit', hour12: use12 });
    }
    function fmtDateShort(d){ return new Date(d).toLocaleDateString(localCode()); }
