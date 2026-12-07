    // Reaching the switches and the side menu with the keyboard and a screen reader. Loaded right after common.js (main.html).

    // ================= KEYBOARD =================
    // The switches (<span>/<div>) and the side menu items (<a> without an href) are not reachable with Tab and say nothing to a screen reader.
    // They get a tab stop, a role and, for the switches, aria-checked that follows their look; Enter and Space press them.
    // New ones (pages are filled later) are picked up by the observer.
    const KB_SELECTOR = '.e-toggle, #tab-settings div[data-set], .e-nav-item';
    function switchOn(el){
      if (el.classList.contains('on')) return true;
      const knob = el.firstElementChild;
      return !!(knob && knob.style && knob.style.marginLeft === '16px');
    }
    function makeReachable(el){
      if (el.getAttribute('data-kb')) return;
      el.setAttribute('data-kb', '1');
      el.setAttribute('tabindex', '0');
      const isSwitch = !el.classList.contains('e-nav-item');
      el.setAttribute('role', isSwitch ? 'switch' : 'button');
      const sync = () => {
        if (isSwitch) el.setAttribute('aria-checked', String(switchOn(el)));
        else if (el.classList.contains('active')) el.setAttribute('aria-current', 'page'); else el.removeAttribute('aria-current');
      };
      sync();
      new MutationObserver(sync).observe(el, { attributes: true, attributeFilter: ['class', 'style'], subtree: isSwitch });
      el.addEventListener('keydown', (e) => {
        if (e.target !== el || (e.key !== 'Enter' && e.key !== ' ')) return;
        e.preventDefault();
        el.click();
      });
    }
    // The "?" notes were hover-only: they get a tab stop and show the same bubble on focus (see initTips).
    // An icon-only button has just a title: the same text is its accessible name (read again when it takes focus, so the translated title is the one used).
    function reachTip(el){
      if (el.getAttribute('data-kb')) return;
      el.setAttribute('data-kb', 'tip');
      el.setAttribute('tabindex', '0');
      el.setAttribute('role', 'note');
    }
    function nameIcon(el){
      if (el && el.tagName === 'BUTTON' && el.title && !(el.textContent || '').trim()) el.setAttribute('aria-label', el.title);
    }
    function reachAll(root){
      if (!root || root.nodeType !== 1) return;
      if (root.matches && root.matches(KB_SELECTOR)) makeReachable(root);
      root.querySelectorAll(KB_SELECTOR).forEach(makeReachable);
      if (root.matches && root.matches('[data-tip]')) reachTip(root);
      root.querySelectorAll('[data-tip]').forEach(reachTip);
      nameIcon(root);
      root.querySelectorAll('button[title]').forEach(nameIcon);
    }
    document.addEventListener('focusin', (e) => nameIcon(e.target.closest ? e.target.closest('button') : null));
    function startKeyboard(){
      reachAll(document.body);
      new MutationObserver((ms) => ms.forEach(m => m.addedNodes.forEach(reachAll))).observe(document.body, { childList: true, subtree: true });
    }
    if (document.body) startKeyboard(); else document.addEventListener('DOMContentLoaded', startKeyboard);
