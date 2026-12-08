    // Pages that can be switched off, optional features, the side menu order and the performance mode (Settings > Modules).
    // Loaded right after common.js (main.html).

    // ================= MODULES =================
    // A page that is switched off leaves the side menu, the overview and the top bar, and is never opened, so it asks Steam for nothing.
    // The overview and Settings are always there. The side menu order is the setting navOrder.
    const MODULES = { card:'moduleCard', inventory:'moduleInventory', hours:'moduleHours', realistic:'moduleRealistic', achievements:'moduleAchievements', keys:'moduleKeys', chat:'moduleChat' };
    const NAV_ITEMS = ['overview', 'card', 'inventory', 'hours', 'realistic', 'achievements', 'keys'];
    function moduleOn(tab){
      const k = MODULES[tab];
      return !k || !(typeof appSettings === 'object' && appSettings && appSettings[k] === false);
    }
    // Small features and top bar items that can be switched off too. The side menu, Settings and the account button are not on the list:
    // without them the app could not be steered. A switched-off one is hidden by a body class (edge.css .opt-off-*), nothing else changes.
    const FEATURES = { feed:'featFeed', favorites:'featFavorites', listings:'featListings', csv:'featCsv', games:'featOtherGames', search:'topSearch', notif:'topNotif', update:'topUpdate' };
    function featureOn(name){
      return !(typeof appSettings === 'object' && appSettings && appSettings[FEATURES[name]] === false);
    }
    // Saved order first (unknown names dropped), whatever it does not mention follows in the default order.
    function navOrderList(raw){
      const saved = String(raw == null ? ((typeof appSettings === 'object' && appSettings && appSettings.navOrder) || '') : raw).split(',').filter(x => NAV_ITEMS.includes(x));
      return [...new Set([...saved, ...NAV_ITEMS])];
    }
    function applyModules(){
      const nav = document.getElementById('mainNav');
      if (!nav) return;
      const sep = nav.querySelector('.e-nav-sep');
      navOrderList().forEach(tab => { const a = nav.querySelector('a[data-tab="'+tab+'"]'); if (a) nav.insertBefore(a, sep); });
      Object.keys(MODULES).forEach(tab => {
        const off = !moduleOn(tab);
        const a = nav.querySelector('a[data-tab="'+tab+'"]');
        if (a) a.style.display = off ? 'none' : '';
        document.body.classList.toggle('mod-off-' + tab, off);
      });
      const chat = document.getElementById('tbChat');
      if (chat) chat.style.display = moduleOn('chat') ? '' : 'none';
      Object.keys(FEATURES).forEach(name => document.body.classList.toggle('opt-off-' + name, !featureOn(name)));
      if (typeof syncOtherGames === 'function') syncOtherGames();
      // switched off while it is on screen: back to the overview
      const shown = Object.keys(designed).find(k => !designed[k].classList.contains('hidden'));
      if (shown && !moduleOn(shown)) openTab('overview', nav.querySelector('a[data-tab="overview"]'));
      setRailTop(railTab);
    }

    // ================= PERFORMANCE MODE =================
    // Light: no animations, transitions, blur or shadows (edge.css .e-light). Automatic follows the system's "reduce motion" setting
    // and switches on for a weak machine (2 cores or 2 GB, or 4 cores and 4 GB at most).
    function weakMachine(cores, memGB){ return cores <= 2 || memGB <= 2 || (cores <= 4 && memGB <= 4); }
    function perfLight(){
      const mode = (typeof appSettings === 'object' && appSettings && appSettings.perfMode) || 'auto';
      if (mode === 'light') return true;
      if (mode === 'full') return false;
      return window.matchMedia('(prefers-reduced-motion: reduce)').matches || weakMachine(navigator.hardwareConcurrency || 8, navigator.deviceMemory || 8);
    }
    function applyPerf(){ document.body.classList.toggle('e-light', perfLight()); if (typeof runBeat === 'function') runBeat(); }
    try { window.matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', applyPerf); } catch (_) {}
