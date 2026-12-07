    // Telling the user: the small toast in the corner and the desktop notification (with the quiet hours).
    // Loaded right after common.js (main.html), so every page can call them.

    // Quick action toast - it should give feedback the moment it is clicked, not make you wait for the result.
    function toast(text){
      const box = document.getElementById('toastBox');
      const el = document.createElement('div');
      el.className = 'toast';
      el.innerHTML = '<span class="tspin"></span><span class="tt">'+esc(text)+'</span>';
      box.appendChild(el);
      requestAnimationFrame(()=>el.classList.add('show'));
      return {
        done(text2){
          el.innerHTML = '<span class="tick">✓</span><span class="tt">'+esc(text2)+'</span>';
          el.classList.remove('err'); el.classList.add('ok');
          setTimeout(()=>{ el.classList.remove('show'); setTimeout(()=>el.remove(),200); }, 2200);
        },
        fail(text2){
          el.innerHTML = '<span class="terr">✕</span><span class="tt">'+esc(text2)+'</span>';
          el.classList.add('err');
          setTimeout(()=>{ el.classList.remove('show'); setTimeout(()=>el.remove(),200); }, 2800);
        },
      };
    }

    // Quiet hours: it handles ranges that wrap around midnight like "23:00"→"08:00" correctly too.
    // source: which settings object to look at (the test notification looks at the draft).
    function inQuietHours(source){
      const a = source || appSettings;
      if (!a.quietHoursEnabled) return false;
      const [fh,fm] = (a.quietFrom||'23:00').split(':').map(Number);
      const [th,tm] = (a.quietTo||'08:00').split(':').map(Number);
      const now = new Date(), cur = now.getHours()*60+now.getMinutes();
      const f = fh*60+(fm||0), to = th*60+(tm||0);
      return f <= to ? (cur>=f && cur<to) : (cur>=f || cur<to);
    }
    function notify(kind, title, body){
      if (!appSettings.notifications) return;
      if (kind==='farm'  && !appSettings.notifyFarm)  return;
      if (kind==='boost' && !appSettings.notifyBoost) return;
      if (kind==='error' && !appSettings.notifyError) return;
      if (kind==='ach'   && !appSettings.notifyAch)   return;
      // The price drop is tied to its own key; it does not go quiet when the error notification is turned off.
      if (kind==='price' && !appSettings.notifyPriceDrop) return;
      if (inQuietHours()) return;
      // Sent through the main process; Windows toasts were silently dropped from the renderer.
      window.imu.notify(t(title), t(body||'')).catch(()=>{});
      if (typeof playNotifSound === 'function') playNotifSound();
    }
