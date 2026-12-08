    const api = window.imu;
    document.getElementById('min').onclick = () => api && api.win.minimize();
    document.getElementById('max').onclick = () => api && api.win.maximize();
    document.getElementById('close').onclick = () => api && api.win.close();

    const designed = { overview: document.getElementById('tab-overview'), card: document.getElementById('tab-card'), inventory: document.getElementById('tab-inventory'), hours: document.getElementById('tab-hours'), realistic: document.getElementById('tab-realistic'), achievements: document.getElementById('tab-achievements'), keys: document.getElementById('tab-keys'), chat: document.getElementById('tab-chat'), settings: document.getElementById('tab-settings') };
    const empty = document.getElementById('tab-empty');
    const emptyName = document.getElementById('emptyName');
    // Opening a tab. The body used to be directly inside the nav link's click listener; since the Chat button in the top bar
    // has no counterpart in the sidebar it was moved to a separate function. The nav links call it too,
    // so there is only one path left.
    async function openTab(tab, sourceConnection) {
      // A page that is switched off (Settings > Modules) is not opened by any road (menu, overview tile, start page, search): the overview opens instead.
      if (!moduleOn(tab)) { tab = 'overview'; sourceConnection = document.querySelector('.nav a[data-tab="overview"]'); }
      // If leaving the Settings tab, the unsaved changes warning (settings.js)
      const leavingSettings = !designed.settings.classList.contains('hidden');
      if (leavingSettings && typeof confirmLeaveSettings === 'function') {
        const ok = await confirmLeaveSettings();
        if (!ok) return;
      }
      if (tab === 'exit') { window.imu.logout(); return; }
      // Open windows that belong to another page close (see edgeConfirm > o.pageName).
      document.querySelectorAll('.e-modal-back[data-page]').forEach(m=>{
        if (m.getAttribute('data-page') !== tab && typeof m._shutdownInner === 'function') m._shutdownInner(false);
      });
      document.querySelectorAll('.nav a').forEach(x => x.classList.remove('active'));
      // Chat has no link in the sidebar; then none of them stays marked.
      if (sourceConnection) sourceConnection.classList.add('active');
      setRailTop(tab);
      Object.values(designed).forEach(s => s.classList.add('hidden'));
      empty.classList.add('hidden');
      if (designed[tab]) designed[tab].classList.remove('hidden');
      else {
        empty.classList.remove('hidden');
        emptyName.textContent = sourceConnection ? sourceConnection.textContent.trim() : tab;
      }
      flushHeavyLists(tab);
      if (tab === 'overview') loadOverview();
      if (tab === 'card') loadCards();
      if (tab === 'hours') loadHours();
      if (tab === 'inventory') loadInventory();
      if (tab === 'realistic') loadRealistic();
      if (tab === 'achievements') loadAchievementsPage();
      if (tab === 'keys') loadKeys();
      if (tab === 'chat') loadChat();
      if (tab === 'settings') loadSettingsPage();
      redrawHeavyList(tab);
      paintRunButtons();
    }
    document.querySelectorAll('.nav a[data-tab]').forEach(a => {
      a.addEventListener('click', () => openTab(a.getAttribute('data-tab'), a));
    });

    // ---- KEEPING THE LISTS OF HIDDEN TABS IN MEMORY ----
    // In accounts with a big library these lists mean thousands of rows: a 400 game queue alone is
    // ~9,600 DOM nodes. When a tab is hidden they are not on screen but the browser
    // kept holding all of them in memory.
    //
    // The fix: the list body of a hidden tab is emptied, and redrawn when the tab is returned to.
    // NO DATA IS DELETED - the lists are drawn from JS arrays anyway, only the DOM is deleted. Selections,
    // sorting and filters stay on the JS side too, so nothing is lost on return.
    // Not a single extra request goes to Steam.
    const HEAVY_LISTS = {
      card:    { container: 'cardQueue',    draw: () => (typeof renderCards === 'function' && typeof cardsLoaded !== 'undefined' && cardsLoaded) && renderCards() },
      inventory:     { container: 'invRows',      draw: () => (typeof renderInventory === 'function' && typeof inventoryLoaded !== 'undefined' && inventoryLoaded) && renderInventory() },
      hours:    { container: 'hoursListBody', draw: () => (typeof renderHoursList === 'function' && typeof hoursLoaded !== 'undefined' && hoursLoaded) && renderHoursList() },
      achievements: { container: 'acBody',       draw: () => (typeof renderAchievements === 'function' && typeof acData !== 'undefined' && acData) && renderAchievements() },
    };
    const suspendedTabs = new Set();

    function flushHeavyLists(openedTab){
      Object.keys(HEAVY_LISTS).forEach(t => {
        if (t === openedTab || suspendedTabs.has(t)) return;
        const container = document.getElementById(HEAVY_LISTS[t].container);
        // There is no point suspending a list that was never filled; also let us not delete one line
        // status texts like "loading" and leave the user alone with an empty screen.
        if (!container || container.children.length < 2) return;
        container.innerHTML = '';
        suspendedTabs.add(t);
      });
    }
    function redrawHeavyList(tab){
      if (!suspendedTabs.has(tab)) return;
      suspendedTabs.delete(tab);
      try { HEAVY_LISTS[tab].draw(); } catch (_) { /* the page has not loaded yet - its own load draws it */ }
    }

    // ---- shared helpers (all pages use them) ----
    const E = window.imu.engine;

    // LIBRARY HEADER (library_capsule / header) - Steam's standard is 920x430 pixels,
    // that is ~2.14:1. The library LOGO (logo.png) was tried but it is a transparent PNG: the back stays
    // empty and it looked bad in the box. Since the header image is a full JPG
    // `object-fit:cover` fills the box completely, no gap is left.
    //   header.jpg 460x215 - the name of the same 2.14:1 ratio on the CDN; 920x430 is 2x of this.
    const CDN = 'https://cdn.cloudflare.steamstatic.com/steam/apps/';
    const IMG_KIND = { header: 'header.jpg', capsule: 'capsule_616x353.jpg', logo: 'logo.png' };
    function gameImg(appid, kind){
      return CDN + appid + '/' + (IMG_KIND[kind] || IMG_KIND.header);
    }
    // A ready <img> for 920x430 (~2.14:1) slots: header → otherwise capsule → otherwise hide.
    // `scale(1.03)`: the image is zoomed 3% inside the box - the thin gap at the edges
    // closes and the cover art looks fuller. It does not overflow because the box has overflow:hidden.
    function gameThumb(appid, extra){
      return '<img src="' + gameImg(appid) + '" loading="lazy" alt=""'
        + ' style="width:100%;height:100%;object-fit:cover;display:block;transform:scale(1.03)' + (extra || '') + '"'
        + ' onerror="if(!this.dataset.fb){this.dataset.fb=1;this.src=\'' + gameImg(appid, 'capsule') + '\';}'
        + 'else{this.style.display=\'none\';}">';
    }
    // Quotes are escaped too: the output of this function is used as an attribute value in many places
    // (src="'+esc(x)+'"), if the quote was not escaped the value could break out of the attribute.
    const ESC_CHAR = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
    function esc(s){ return (s == null ? '' : String(s)).replace(/[&<>"']/g, c => ESC_CHAR[c]); }

    // ================= FAVORITE GAMES =================
    // A star on a game in the Hour Booster, Realistic Mode and Achievements lists puts it at the top of those lists. The list
    // is an account setting (main.js: favoriteGames); the Set is rebuilt whenever appSettings carries a new array.
    let favSource = null, favSet = new Set();
    function favoriteSet(){
      const a = (typeof appSettings === 'object' && appSettings && appSettings.favoriteGames) || [];
      if (a !== favSource){ favSource = a; favSet = new Set(a.map(Number)); }
      return favSet;
    }
    const isFavorite = (appid) => favoriteSet().has(+appid);
    function favoritesFirst(list){
      return (featureOn('favorites') && favoriteSet().size) ? list.slice().sort((a, b) => (isFavorite(b.appid) ? 1 : 0) - (isFavorite(a.appid) ? 1 : 0)) : list;
    }
    function favStar(appid){
      const on = isFavorite(appid);
      return '<button data-fav="' + (+appid) + '" title="' + esc(t(on ? 'Favorilerden Çıkar' : 'Favorilere Ekle')) + '" style="width:24px;height:28px;flex-shrink:0;border-radius:999px;background:transparent;border:none;color:'
        + (on ? '#B37E24' : '#7F879B') + ';cursor:pointer;display:flex;align-items:center;justify-content:center"><svg width="14" height="14" viewBox="0 0 24 24" fill="' + (on ? 'currentColor' : 'none')
        + '" stroke="currentColor" stroke-width="2"><path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"></path></svg></button>';
    }
    async function toggleFavorite(appid){
      const next = new Set(favoriteSet());
      if (next.has(+appid)) next.delete(+appid); else next.add(+appid);
      const s = await window.imu.settings.set({ favoriteGames: [...next] }).catch(() => null);
      if (s && typeof appSettings !== 'undefined') appSettings = s;
    }

    // ================= THEMED CONFIRM MODAL =================
    // The native confirm() box opened Windows' grey window (outside the theme). This is the theme matching
    // counterpart that does the same job. It returns a Promise: true if confirmed.
    //   opts.askSetting → shows a "Don't ask again" checkbox. If it is ticked and confirmed this setting
    //   is written false (e.g. achConfirmSingle) and later calls return true WITHOUT asking. The user can turn
    //   the setting back on from Settings. A separate "dontAsk_" key used to be written and
    //   two settings held the same state.
    function edgeConfirm(opts){
      const o = opts || {};
      const key = o.askSetting || null;
      // If "Don't ask again" was said before, do not show at all
      if (key && typeof appSettings === 'object' && appSettings && appSettings[key] === false) return Promise.resolve(true);

      return new Promise((resolve)=>{
        const back = document.createElement('div');
        back.className = 'e-modal-back';
        const accent = o.danger ? '#B32453' : '#5624B3';
        // o.pageName: the window belongs to a page; if the user moves to another tab it closes
        // on its own (counts as cancelled). The Inventory "fetch prices now?" question used to open on top of
        // another page after the tab was changed.
        if (o.pageName) back.setAttribute('data-page', o.pageName);
        back.innerHTML =
          '<div class="e-modal" role="dialog" aria-modal="true">'
          + '<div class="e-modal-hd"><span class="dot" style="background:'+accent+'"></span>'
          + '<span class="ttl">'+esc(t(o.tag || (o.danger ? 'Dikkat' : 'Onay')))+'</span></div>'
          + '<div class="e-modal-body">'
            + '<span class="h">'+esc(t(o.title || 'Emin misin?'))+'</span>'
            + (o.body ? '<span class="p">'+esc(t(o.body))+'</span>' : '')
            // Red warning: for cases where one should not hurry (e.g. the price is below the 24 hour average)
            + (o.warningRed ? '<span class="warn" style="color:#E45A86;border-color:#B32453;background:rgba(179,36,83,.08)">'+esc(o.warningRed)+'</span>' : '')
            + (o.warn ? '<span class="warn">'+esc(t(o.warn))+'</span>' : '')
          + '</div>'
          + (key ? '<div class="e-modal-ask" data-ask><span class="box">'
              + '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="#DCE2FA" stroke-width="3.4"><path d="M5 13l4 4L19 7"></path></svg>'
              + '</span><span>Bir daha sorma</span></div>' : '')
          + '<div class="e-modal-ft">'
            // o.tekDugme: a window that only informs (like a result summary), there is nothing to cancel
            + (o.singleButton ? '' : '<button class="cancel" data-no>'+esc(t(o.cancelText || 'Vazgeç'))+'</button>')
            + (o.subText ? '<button class="alt" data-alt>'+esc(t(o.subText))+'</button>' : '')
            + '<button class="ok'+(o.danger?' danger':'')+'" data-yes>'+esc(t(o.confirmText || 'Devam Et'))+'</button>'
          + '</div></div>';
        document.body.appendChild(back);
        requestAnimationFrame(()=>back.classList.add('show'));

        const ask = back.querySelector('[data-ask]');
        if (ask) ask.addEventListener('click', ()=>ask.classList.toggle('on'));

        let done = false;
        async function close(result){
          if (done) return; done = true;
          if (result === true && ask && ask.classList.contains('on') && key){
            try { appSettings = await window.imu.settings.set({ [key]: false }); } catch(_){}
          }
          back.classList.remove('show');
          setTimeout(()=>back.remove(), 140);
          document.removeEventListener('keydown', onKey);
          resolve(result);
        }
        function onKey(e){
          if (e.key === 'Escape') close(false);
          else if (e.key === 'Enter') close(true);
        }
        document.addEventListener('keydown', onKey);
        back._shutdownInner = close;
        const isNo = back.querySelector('[data-no]');
        if (isNo) isNo.onclick = ()=>close(false);
        back.querySelector('[data-yes]').onclick = ()=>close(true);
        const lower = back.querySelector('[data-alt]');
        if (lower) lower.onclick = ()=>close('alt');
        back.addEventListener('mousedown', (e)=>{ if (e.target === back) close(false); });
        setTimeout(()=>{ const y = back.querySelector('[data-yes]'); if (y) y.focus(); }, 30);
      });
    }

    // ================= SHARED HELPERS TIED TO THE SETTINGS =================
    // (So that the preferences on the Settings screen have a counterpart in all pages, in one place.)

    // "Interface density" - in compact mode row heights and inner spacing shrink.
    // Automatic: compact while the window is short. A 768 line laptop at 125 % scaling leaves about 600 px, and the lists get squeezed to a few rows there.
    const DENSITY_AUTO_H = 720;
    function applyDensity(){
      const mode = (typeof appSettings==='object' && appSettings && appSettings.density) || 'auto';
      const compact = mode === 'compact' || (mode === 'auto' && window.innerHeight < DENSITY_AUTO_H);
      document.body.classList.toggle('e-compact', !!compact);
      if (typeof applyTheme === 'function' && appSettings) applyTheme(appSettings.theme || 'auto');
      if (typeof setRailTop === 'function') setRailTop(railTab);
    }

    // ================= WELCOME WINDOW (first start only) =================
    function showSetup(){
      if (document.getElementById('setupBack')) return;
      const names = { card:'Kart Düşür', inventory:'Envanter & Pazar', hours:'Saat Yükseltici', realistic:'Gerçekçi Mod', achievements:'Başarımlar', keys:'Anahtarlar', chat:'Sohbet' };
      const back = document.createElement('div');
      back.className = 'e-modal-back'; back.id = 'setupBack';
      back.innerHTML = '<div class="e-modal" role="dialog" aria-modal="true">'
        + '<div class="e-modal-hd"><span class="dot" style="background:#5624B3"></span><span class="ttl">'+esc(t('Kurulum'))+'</span></div>'
        + '<div class="e-modal-body"><span class="h">'+esc(t('SteamEdge\'e hoş geldin'))+'</span>'
        + '<span class="p">'+esc(t('Kullanacağın sayfaları seç. İstediğin zaman Ayarlar > Modüller\'den değiştirebilirsin.'))+'</span></div>'
        + Object.keys(names).map(k => '<div class="e-modal-ask on" data-sm="'+k+'"><span class="box"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="#DCE2FA" stroke-width="3.4"><path d="M5 13l4 4L19 7"></path></svg></span><span>'+esc(t(names[k]))+'</span></div>').join('')
        + '<div class="e-modal-ask" style="cursor:default;gap:12px"><span style="flex:1">'+esc(t('Performans modu'))+'</span>'
        + '<select id="setupPerf" style="height:36px;border-radius:10px;background:#090C12;border:1px solid #2B3345;color:#B9C0D6;font-size:12px;padding:0 10px;outline:none">'
        + '<option value="auto">'+esc(t('Otomatik'))+'</option><option value="full">'+esc(t('Tam'))+'</option><option value="light">'+esc(t('Hafif'))+'</option></select></div>'
        + '<div class="e-modal-ask" style="cursor:default;gap:12px"><span style="flex:1">'+esc(t('Arayüz ölçeği'))+'</span>'
        + '<select id="setupScale" style="height:36px;border-radius:10px;background:#090C12;border:1px solid #2B3345;color:#B9C0D6;font-size:12px;padding:0 10px;outline:none">'
        + [80, 90, 100, 110, 125, 150].map(v => '<option value="'+v+'"'+(v === 100 ? ' selected' : '')+'>'+v+'%</option>').join('') + '</select></div>'
        + '<div class="e-modal-ft"><button class="ok" data-yes>'+esc(t('Başla'))+'</button></div></div>';
      document.body.appendChild(back);
      requestAnimationFrame(() => back.classList.add('show'));
      back.querySelectorAll('[data-sm]').forEach(r => r.addEventListener('click', () => r.classList.toggle('on')));
      back.querySelector('[data-yes]').onclick = async () => {
        const patch = { setupDone: true, perfMode: back.querySelector('#setupPerf').value, uiScale: Number(back.querySelector('#setupScale').value) };
        back.querySelectorAll('[data-sm]').forEach(r => { patch[MODULES[r.getAttribute('data-sm')]] = r.classList.contains('on'); });
        try { appSettings = await window.imu.settings.set(patch); } catch (_) { Object.assign(appSettings || {}, patch); }
        back.classList.remove('show');
        setTimeout(() => back.remove(), 140);
        applyModules(); applyPerf();
        if (typeof paintAll === 'function') paintAll();
      };
    }

    // Resizing the window flips automatic density at the limit; the colours are only repainted when it really flips.
    window.addEventListener('resize', () => {
      if (!(typeof appSettings==='object' && appSettings && appSettings.density==='auto')) return;
      if (document.body.classList.contains('e-compact') !== (window.innerHeight < DENSITY_AUTO_H)) applyDensity();
    });

    // "Farm in the background" - when the window is not visible the per-second interface refreshes
    // are skipped; since the card farming/hour boosting engine is on the main side it is not affected.
    // The 1 s render loops in the page JS files pass through this gate.
    // G10: while the window is hidden/minimised per-second refreshes are ALWAYS skipped, the setting
    // is not looked at. Redrawing an invisible interface every second benefits nobody;
    // since the engine runs in the main process card farming, hour boosting and achievement jobs are
    // not affected - only drawing stops. When the window comes back the pages are refreshed once,
    // so the user never sees a stale counter.
    // LIGHT MODE.
    // Chromium only throttles drawing when the window is HIDDEN or OCCLUDED. When the window
    // is on screen but not focused nothing is throttled: per-second redraws and
    // endless CSS animations cause compositing on every frame. A full screen game
    // (measured: Dota 2, Vulkan) therefore loses "independent flip" presentation, falls to composite
    // mode and the frame rate drops. It happens even if SteamEdge's GPU use is 0%,
    // because the cost is not ours, it is the desktop compositor's.
    //
    // The fix: on losing focus stop the per-second drawing and pause the animations.
    let windowFocused = document.hasFocus();
    function lightModeOn(){
      return typeof appSettings !== 'object' || !appSettings || appSettings.lightMode !== false;
    }
    // THE BEAT. A dot that pulses is one CSS animation, and a CSS animation that never ends makes Chromium draw the window 30 to 60 times a second: measured, a 7 px
    // dot costs three quarters of a processor core when the processor composites the window (1.5.7 default) and a fifth of a core on the graphics card. So the dots do not
    // animate: one timer flips body.e-beat every 0.8 s and the dots follow it (0.5 % of a core). It only runs while the window is in use: focused, visible, not in light mode,
    // and there is a dot to flip.
    const BEAT_MS = 800;
    const BEAT_DOTS = '.e-pulse, .acct-row .run-dot, .drop-slot.current, .blive i, .panel-title .dot';
    let beatTimer = null;
    function beatWanted(){
      return !document.hidden && !document.documentElement.classList.contains('e-idle') && !document.body.classList.contains('e-light');
    }
    // a dot that is in the page but not on screen (a hidden page, a bar that is closed) needs no beat
    function beatDotShown(){ return [...document.querySelectorAll(BEAT_DOTS)].some(e => e.getClientRects().length > 0); }
    function runBeat(){
      if (beatWanted()){
        if (!beatTimer) beatTimer = setInterval(() => { if (beatDotShown()) document.body.classList.toggle('e-beat'); }, BEAT_MS);
      } else if (beatTimer){
        clearInterval(beatTimer); beatTimer = null;
        document.body.classList.remove('e-beat');
      }
    }
    function paintIdle(){
      const idle = lightModeOn() && !windowFocused;
      document.documentElement.classList.toggle('e-idle', idle);
      runBeat();
    }
    window.addEventListener('focus', () => { windowFocused = true; paintIdle(); });
    window.addEventListener('blur',  () => { windowFocused = false; paintIdle(); });
    // A window that starts without the focus (started with Windows while a game is open) gets no blur event: it must be calmed from the start, not only after a focus and a blur
    paintIdle();
    document.addEventListener('DOMContentLoaded', paintIdle);
    function uiTickAllowed(){
      if (document.hidden) return false;
      return !(lightModeOn() && !windowFocused);
    }
    document.addEventListener('visibilitychange', () => {
      runBeat();
      if (document.hidden){
        // When the window is hidden the list of the OPEN tab is also dropped from memory (it used to be a setting, now it is always so;
        // before, only the per-second drawing was skipped).
        flushHeavyLists(null);
        return;
      }
      // Came back: if there is a suspended list draw it, so the counters come to the fresh value.
      Object.keys(HEAVY_LISTS).forEach(t => {
        if (designed[t] && !designed[t].classList.contains('hidden')) redrawHeavyList(t);
      });
      try { if (typeof renderActiveBox === 'function' && !designed.hours.classList.contains('hidden')) renderActiveBox(); } catch (_) {}
      try { if (typeof renderOverviewStats === 'function' && !designed.overview.classList.contains('hidden')) renderOverviewStats(); } catch (_) {}
    });

    // "Session timeout" - report real user interaction to main (resets the counter)
    (function wireActivity(){
      let last = 0;
      const ping = () => { const t = Date.now(); if (t - last < 5000) return; last = t; window.imu.activity(); };
      ['mousedown','keydown','wheel'].forEach(ev=>document.addEventListener(ev, ping, { passive:true }));
      ping();
    })();

    // Shared empty-state component (item 10): icon + title + description + optional redirect button.
    const EB_ICON = {
      idle:'<path d="M3 7l9-4 9 4-9 4-9-4Z"/><path d="M3 7v10l9 4 9-4V7"/>',
      market:'<circle cx="9" cy="20" r="1.4"/><circle cx="18" cy="20" r="1.4"/><path d="M2 3h3l2.5 13h11"/><path d="M6 6h15l-2 7H7"/>',
      trophy:'<path d="M8 3h8v5a4 4 0 0 1-8 0Z"/><path d="M5 4h3M16 4h3M12 12v4M9 20h6M10 16h4"/>',
      box:'<path d="M3 7l9-4 9 4-9 4-9-4Z"/><path d="M3 7v10l9 4 9-4V7"/>',
      search:'<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>',
    };
    function emptyBox(icon, title, desc, btnText, btnAttr){
      return '<div class="emptybox"><div class="eb-ic"><svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6">'+(EB_ICON[icon]||EB_ICON.box)+'</svg></div>'
        + '<div class="eb-a">'+esc(title)+'</div>'
        + (desc?'<div class="eb-b">'+esc(desc)+'</div>':'')
        + (btnText?'<button class="eb-btn" '+(btnAttr||'')+'>'+esc(btnText)+'</button>':'')
        + '</div>';
    }

    // 16:9 - Library Logo (logo.png). contain: a transparent logo fits without being cropped.
    function imgTag(appid){ return '<img src="'+gameImg(appid)+'" class="gt" style="width:85px;height:40px;object-fit:cover;border-radius:7px" onerror="this.style.background=\'#26313f\';this.src=\'\'">'; }
    function fmtDur(pick){ const m=Math.floor(pick/60), s=pick%60; return String(m).padStart(2,'0')+':'+String(s).padStart(2,'0'); }
