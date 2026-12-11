// BoxStreamz — script injecté dans la page principale de chaque app.
(() => {
  if (window.__bx) return;
  // Le canal window.ipc peut arriver juste après ce script : file d'attente jusqu'à ce qu'il soit prêt.
  const outbox = [];
  const flushOut = () => {
    if (!(window.ipc && window.ipc.postMessage)) { setTimeout(flushOut, 15); return; }
    while (outbox.length) { try { window.ipc.postMessage(outbox.shift()); } catch (_) {} }
  };
  const send = (o) => { o.url = o.url || location.href; outbox.push(JSON.stringify(o)); if (outbox.length === 1) flushOut(); };

  // ---------- CSS de masquage (envoyé par Rust) ----------
  const pendingCss = [];
  const addCss = (text) => {
    const root = document.head || document.documentElement;
    if (!root) { pendingCss.push(text); return; }
    const st = document.createElement('style');
    st.setAttribute('data-boxstreamz', '');
    st.textContent = text;
    root.appendChild(st);
  };

  // ---------- Règles cosmétiques génériques (classes / ids de la page) ----------
  const seenC = new Set(), seenI = new Set();
  let qC = [], qI = [], timer = 0;
  const flush = () => {
    timer = 0;
    if (qC.length || qI.length) send({ t: 'cosm', classes: qC, ids: qI, url: location.href });
    qC = []; qI = [];
  };
  const scan = (node) => {
    if (!node || node.nodeType !== 1) return;
    const list = [node, ...node.querySelectorAll('[class],[id]')];
    for (const el of list) {
      if (el.id && !seenI.has(el.id)) { seenI.add(el.id); qI.push(el.id); }
      const cl = el.classList;
      if (cl) for (const c of cl) if (!seenC.has(c)) { seenC.add(c); qC.push(c); }
    }
    if (!timer) timer = setTimeout(flush, 120);
  };

  // ---------- Anti pop-up / anti nouvelle page ----------
  // 1) window.open ne fait plus rien (about:blank compris) : renvoie null comme un bloqueur de navigateur.
  const sameSite = (href) => {
    try {
      const u = new URL(href, location.href);
      const a = u.hostname.split('.').slice(-2).join('.'), b = location.hostname.split('.').slice(-2).join('.');
      return (u.protocol === 'http:' || u.protocol === 'https:') && a === b;
    } catch (_) { return false; }
  };
  try {
    const blockedOpen = function (url) { send({ t: 'popup', url: url ? String(new URL(url, location.href)) : '' }); return null; };
    Object.defineProperty(window, 'open', { value: blockedOpen, writable: false, configurable: false });
  } catch (_) {}
  // 2) Liens / formulaires « nouvel onglet » :
  //    - faux clic déclenché par un script -> annulé ;
  //    - vrai clic sur un lien du même site -> ouvert dans la même fenêtre ;
  //    - vrai clic vers un autre site -> bloqué (notification avec « Autoriser »).
  const onClick = (e) => {
    const a = e.target && e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    const newTab = (a.target && a.target !== '_self' && a.target !== '_top' && a.target !== '_parent') || e.ctrlKey || e.shiftKey || e.metaKey || e.button === 1;
    if (!newTab) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (!e.isTrusted) { send({ t: 'popup', url: a.href }); return; }
    if (sameSite(a.href)) location.assign(a.href);
    else send({ t: 'popup', url: a.href });
  };
  addEventListener('click', onClick, true);
  addEventListener('auxclick', onClick, true);
  addEventListener('submit', (e) => {
    const f = e.target;
    if (f && f.target && f.target !== '_self' && f.target !== '_top') f.target = '_self';
  }, true);

  window.__bx = { css: addCss };
  send({ t: 'hello', url: location.href });

  const start = () => {
    while (pendingCss.length) addCss(pendingCss.shift());
    scan(document.documentElement);
    new MutationObserver((muts) => {
      for (const m of muts) {
        if (m.type === 'attributes') scan(m.target);
        else for (const n of m.addedNodes) scan(n);
      }
    }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'id'] });
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();

  // ---------- Raccourcis clavier ----------
  addEventListener('keydown', (e) => {
    if (e.altKey && e.key === 'ArrowLeft') { history.back(); e.preventDefault(); }
    else if (e.altKey && e.key === 'ArrowRight') { history.forward(); e.preventDefault(); }
    else if (e.altKey && e.key === 'Home') { send({ t: 'home' }); e.preventDefault(); }
    else if (e.key === 'F5' || (e.ctrlKey && e.key.toLowerCase() === 'r')) { location.reload(); e.preventDefault(); }
    else if (e.key === 'F11') { send({ t: 'fullscreen' }); e.preventDefault(); }
  }, true);
  // Boutons « précédent / suivant » de la souris
  addEventListener('mouseup', (e) => {
    if (e.button === 3) { history.back(); e.preventDefault(); }
    if (e.button === 4) { history.forward(); e.preventDefault(); }
  }, true);
})();
