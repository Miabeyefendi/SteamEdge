    // The floating note bubble of every [data-tip]. Loaded right after common.js (main.html).

    // ---- tooltips ----
    // One floating bubble for every [data-tip] (the text is translated by i18n like any other attribute). It lives on <body>, so a scrolling panel
    // cannot clip it; it stays inside the window and turns below the element when there is no room above.
    (function initTips(){
      const bubble = document.createElement('div');
      bubble.className = 'e-tipbox';
      bubble.setAttribute('role', 'tooltip');
      document.body.appendChild(bubble);
      let host = null;
      function place(){
        if (!host) return;
        const r = host.getBoundingClientRect();
        const vw = document.documentElement.clientWidth, vh = document.documentElement.clientHeight;
        const w = Math.min(264, vw - 16);
        bubble.style.width = w + 'px';
        const h = bubble.offsetHeight;
        const left = Math.max(8, Math.min(r.left + r.width / 2 - w / 2, vw - w - 8));
        let top = r.top - h - 7;
        if (top < 8) top = Math.min(r.bottom + 7, vh - h - 8);
        bubble.style.left = left + 'px';
        bubble.style.top = Math.max(8, top) + 'px';
      }
      function hide(){ host = null; bubble.classList.remove('on'); }
      document.addEventListener('mouseover', (e) => {
        const el = e.target.closest ? e.target.closest('[data-tip]') : null;
        if (el === host) return;
        if (!el) { hide(); return; }
        host = el;
        bubble.textContent = el.getAttribute('data-tip') || '';
        bubble.classList.add('on');
        place();
      });
      // the keyboard gets the same bubble (and the screen reader the same text as the note's name)
      document.addEventListener('focusin', (e) => {
        const el = e.target.closest ? e.target.closest('[data-tip]') : null;
        if (!el) { hide(); return; }
        el.setAttribute('aria-label', el.getAttribute('data-tip') || '');
        host = el;
        bubble.textContent = el.getAttribute('data-tip') || '';
        bubble.classList.add('on');
        place();
      });
      document.addEventListener('keydown', (e) => { if (e.key === 'Escape') hide(); });
      document.addEventListener('scroll', hide, true);
      window.addEventListener('blur', hide);
      window.addEventListener('resize', hide);
    })();
