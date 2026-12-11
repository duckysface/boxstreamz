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

  // ---------- Notification « bloqué » ----------
  let toastBox = null;
  const toast = (kind, host, url) => {
    if (!document.body) return;
    if (!toastBox) {
      toastBox = document.createElement('div');
      const sh = toastBox.attachShadow({ mode: 'closed' });
      sh.innerHTML = `<style>
        :host{all:initial}
        .wrap{position:fixed;right:18px;bottom:18px;z-index:2147483647;display:flex;flex-direction:column;gap:8px;
          font:13px/1.35 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
        .t{display:flex;align-items:center;gap:12px;min-width:300px;max-width:420px;padding:12px 14px;border-radius:12px;
          background:rgba(20,22,44,.94);color:#e8eaf6;border:1px solid rgba(255,255,255,.08);
          box-shadow:0 10px 30px rgba(0,0,0,.45);backdrop-filter:blur(14px);animation:in .22s ease-out}
        .ic{flex:none;width:30px;height:30px;border-radius:9px;display:grid;place-items:center;background:rgba(3,206,164,.14);color:#03CEA4}
        .tx{flex:1;min-width:0}
        .h{font-weight:600}
        .s{color:#8b90b5;font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
        button{flex:none;border:0;border-radius:8px;padding:6px 10px;font:inherit;font-size:12px;cursor:pointer;
          background:rgba(255,255,255,.07);color:#c9cdf0}
        button:hover{background:rgba(255,255,255,.13)}
        @keyframes in{from{opacity:0;transform:translateY(8px)}to{opacity:1;transform:none}}
      </style><div class="wrap"></div>`;
      toastBox._wrap = sh.querySelector('.wrap');
      document.documentElement.appendChild(toastBox);
    }
    const label = kind === 'popup' ? 'Pop-up bloquée' : 'Redirection bloquée';
    const el = document.createElement('div');
    el.className = 't';
    el.innerHTML = `<div class="ic"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z"/><path d="M9 12l2 2 4-4"/></svg></div>
      <div class="tx"><div class="h"></div><div class="s"></div></div><button type="button">Autoriser</button>`;
    el.querySelector('.h').textContent = label;
    el.querySelector('.s').textContent = host;
    // « Autoriser » seulement pour une page d'un autre site (pas pour about:blank ni le site lui-même).
    if (url) el.querySelector('button').onclick = () => { send({ t: 'allow', host, url }); el.remove(); };
    else el.querySelector('button').remove();
    const w = toastBox._wrap;
    while (w.children.length >= 3) w.firstChild.remove();
    w.appendChild(el);
    setTimeout(() => el.remove(), 5000);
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

  window.__bx = { css: addCss, toast };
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
