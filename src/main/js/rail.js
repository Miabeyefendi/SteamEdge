    // The side menu: the rail mark next to the open page, and collapsing (by hand, or by itself in a narrow window). Loaded right after common.js (main.html).

    // ---- sidebar expand/collapse (< / > ) ----
    const sideNav = document.getElementById('sideNav');
    const SIDE_COLLAPSE_KEY = 'imu_side_collapsed';
    // The rail tab stays aligned with the active nav item, wherever it is now (a page can be switched off or moved). Measured, not assumed.
    // Settings is not in the sidebar: its slot is the one after the last item.
    let railTab = 'overview';
    function setRailTop(tab) {
      const btn = document.getElementById('sideCollapseBtn');
      if (!btn) return;
      const items = [...document.querySelectorAll('.nav a[data-tab]:not(.e-logout)')].filter(a => a.style.display !== 'none');
      if (!items.length) return;
      let at;
      if (tab === 'settings') {
        const step = items.length > 1 ? items[1].offsetTop - items[0].offsetTop : 44;
        at = items[items.length - 1].offsetTop + step;
        railTab = tab;
        btn.style.top = (at + (items[0].offsetHeight - btn.offsetHeight) / 2) + 'px';
        return;
      }
      const a = items.find(x => x.getAttribute('data-tab') === tab);
      if (!a) return;
      railTab = tab;
      btn.style.top = (a.offsetTop + (a.offsetHeight - btn.offsetHeight) / 2) + 'px';
    }
    // railChevronPath: to the right when closed (open), to the left when open (close)
    function setRailChevron() {
      const p = document.getElementById('railChev');
      if (p) p.setAttribute('d', sideNav.classList.contains('collapsed') ? 'M10 8l4 4-4 4' : 'M14 8l-4 4 4 4');
    }
    // Below this width the rail closes by itself (a 1366x768 laptop at 150 % scaling has 911 px). It acts only when the width crosses the limit,
    // so the < button still wins until then, and the choice saved by the button (or the setting) is what comes back on a wide window.
    const RAIL_AUTO_W = 1000;
    let railNarrow = null;
    function railNarrowNow(){ return window.innerWidth < RAIL_AUTO_W; }
    function syncRailToWidth(){
      const narrow = railNarrowNow();
      if (narrow === railNarrow) return;
      railNarrow = narrow;
      sideNav.classList.toggle('collapsed', narrow || localStorage.getItem(SIDE_COLLAPSE_KEY) === '1');
      setRailChevron();
    }
    syncRailToWidth();
    window.addEventListener('resize', syncRailToWidth);
    document.getElementById('sideCollapseBtn').onclick = () => {
      const on = sideNav.classList.toggle('collapsed');
      localStorage.setItem(SIDE_COLLAPSE_KEY, on ? '1' : '0');
      setRailChevron();
    };
