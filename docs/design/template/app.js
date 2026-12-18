(() => {
  const root = document.documentElement;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const smooth = reduced ? 'auto' : 'smooth';
  const norm = (s) => s.toLowerCase().normalize('NFD').replace(/\p{Diacritic}/gu, '').replace(/đ/g, 'd');

  /* ---------- theme toggle (light default) ---------- */
  const themeBtn = document.querySelector('[data-theme-toggle]');
  const syncTheme = () => themeBtn?.setAttribute('aria-label', root.dataset.theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme');
  syncTheme();
  themeBtn?.addEventListener('click', () => {
    root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark';
    try { localStorage.setItem('vs-theme', root.dataset.theme); } catch (e) {}
    syncTheme();
  });

  /* ---------- favorites (kept in this browser; shared by every page) ---------- */
  const FAV_KEY = 'vs-wish';
  const icoHref = document.getElementById('i-heart') ? '#i-heart' : 'assets/icons.svg#i-heart';
  const favRead = () => { try { const v = JSON.parse(localStorage.getItem(FAV_KEY) || '[]'); return Array.isArray(v) ? v : []; } catch (e) { return []; } };
  let favs = favRead();
  const appName = (id) => (window.VS_APPS && window.VS_APPS[id] && window.VS_APPS[id].name) || document.querySelector(`[data-fav="${id}"][data-fav-name]`)?.dataset.favName || id;
  /* one polite live region + a small visual toast */
  const toast = document.createElement('div');
  toast.className = 'toast'; toast.setAttribute('role', 'status'); toast.setAttribute('aria-live', 'polite');
  document.body.append(toast);
  let toastT;
  const say = (msg) => { toast.textContent = msg; toast.classList.add('is-on'); clearTimeout(toastT); toastT = setTimeout(() => toast.classList.remove('is-on'), 2600); };
  const syncFavUI = () => {
    document.querySelectorAll('[data-fav]').forEach((b) => {
      const on = favs.includes(b.dataset.fav); const n = appName(b.dataset.fav);
      b.setAttribute('aria-pressed', String(on));
      if (b.dataset.favLabel) b.querySelector('[data-fav-text]').textContent = on ? 'In your favorites' : 'Add to favorites';
      else b.setAttribute('aria-label', on ? `Remove ${n} from favorites` : `Add ${n} to favorites`);
    });
    document.querySelectorAll('[data-fav-count]').forEach((c) => { c.textContent = favs.length; c.hidden = !favs.length; });
    document.querySelectorAll('[data-fav-link]').forEach((a) => a.setAttribute('aria-label', `Favorites, ${favs.length} ${favs.length === 1 ? 'app' : 'apps'}`));
  };
  const VS_FAV = window.VS_FAV = {
    list: () => [...favs],
    has: (id) => favs.includes(id),
    toggle(id) {
      const on = !favs.includes(id);
      favs = on ? [...favs, id] : favs.filter((x) => x !== id);
      try { localStorage.setItem(FAV_KEY, JSON.stringify(favs)); } catch (e) {}
      syncFavUI();
      say(on ? `${appName(id)} added to favorites` : `${appName(id)} removed from favorites`);
      dispatchEvent(new CustomEvent('vs-fav', { detail: { id, on } }));
    },
    /* adds a heart to every card that links to a product page */
    decorate(root = document) {
      root.querySelectorAll('.card').forEach((card) => {
        const link = card.querySelector('a[href*="product.html?app="]'); const art = card.querySelector('.card__art');
        if (!link || !art || art.querySelector('[data-fav]')) return;
        const id = new URL(link.href, location.href).searchParams.get('app');
        const name = (card.querySelector('h3')?.textContent || id).replace(/"/g, '');
        art.insertAdjacentHTML('beforeend', `<button class="fav" type="button" data-fav="${id}" data-fav-name="${name}"><svg width="20" height="20" aria-hidden="true"><use href="${icoHref}"/></svg></button>`);
      });
      syncFavUI();
    }
  };
  document.addEventListener('click', (e) => { const b = e.target.closest('[data-fav]'); if (b) { e.preventDefault(); VS_FAV.toggle(b.dataset.fav); } });
  /* other tabs stay in sync */
  addEventListener('storage', (e) => { if (e.key === FAV_KEY) { favs = favRead(); syncFavUI(); dispatchEvent(new CustomEvent('vs-fav', { detail: {} })); } });
  /* nav: heart with count, links to the filtered list */
  document.querySelector('[data-theme-toggle]')?.insertAdjacentHTML('beforebegin', `<a class="icon-btn nav-fav" href="apps.html?fav=1" data-fav-link><svg width="20" height="20" aria-hidden="true"><use href="${icoHref}"/></svg><span class="nav-fav__n" data-fav-count hidden></span></a>`);
  VS_FAV.decorate();

  /* ---------- signed-in name in the nav (preview accounts live in localStorage) ---------- */
  try {
    const u = JSON.parse(localStorage.getItem('vs-user') || 'null');
    if (u && u.name) document.querySelectorAll('[data-signin]').forEach((a) => { a.textContent = u.name.split(' ')[0]; a.href = 'login.html'; a.setAttribute('aria-label', `Account: ${u.name}`); });
  } catch (e) {}

  /* ---------- nav: border on scroll, mobile menu ---------- */
  const nav = document.querySelector('[data-nav]');
  const onScroll = () => nav.classList.toggle('is-stuck', scrollY > 8);
  addEventListener('scroll', onScroll, { passive: true }); onScroll();
  const menuBtn = document.querySelector('[data-menu]');
  const menu = document.getElementById('mobile-menu');
  const closeMenu = () => { menu.hidden = true; menuBtn.setAttribute('aria-expanded', 'false'); menuBtn.setAttribute('aria-label', 'Open menu'); };
  menuBtn?.addEventListener('click', () => {
    const open = menuBtn.getAttribute('aria-expanded') === 'true';
    if (open) return closeMenu();
    menu.hidden = false; menuBtn.setAttribute('aria-expanded', 'true'); menuBtn.setAttribute('aria-label', 'Close menu');
  });
  menu?.querySelectorAll('a').forEach((a) => a.addEventListener('click', closeMenu));
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !menu.hidden) { closeMenu(); menuBtn.focus(); } });

  /* ---------- featured: filters + search ---------- */
  const chips = document.querySelectorAll('[data-filter]');
  const cards = document.querySelectorAll('.rail .card:not(.card--open)');
  const count = document.querySelector('[data-count]');
  const empty = document.querySelector('[data-empty]');
  const rail = document.querySelector('[data-rail]');
  const setChip = (f) => chips.forEach((c) => c.setAttribute('aria-pressed', String(c.dataset.filter === f)));
  const apply = (f = 'all', q = '') => {
    let n = 0;
    cards.forEach((c) => {
      const tags = (c.dataset.tags || '').split(' ');
      const ok = (f === 'all' || tags.includes(f)) && (!q || norm(c.textContent).includes(q));
      c.hidden = !ok; if (ok) n++;
    });
    count.textContent = n; empty.hidden = n > 0;
    /* scroll-snap re-snaps to the previously snapped card after a layout change, so reset after layout */
    rail.style.scrollSnapType = 'none'; /* stop the browser re-snapping to the old card */
    rail.scrollLeft = 0;
    updateArrows();
    setTimeout(() => { rail.style.scrollSnapType = ''; updateArrows(); }, 60);
  };
  chips.forEach((c) => c.addEventListener('click', () => { setChip(c.dataset.filter); apply(c.dataset.filter); }));

  const goFeatured = () => document.getElementById('featured').scrollIntoView({ behavior: smooth });
  document.querySelectorAll('[data-jump]').forEach((b) => b.addEventListener('click', () => {
    const f = b.dataset.jump;
    setChip([...chips].some((c) => c.dataset.filter === f) ? f : 'all');
    apply(f); goFeatured();
  }));

  const input = document.getElementById('q');
  const select = document.getElementById('cat-select');
  const search = (raw, f = 'all') => {
    const words = norm(raw.trim()).split(/\s+/).filter((w) => w.length > 2);
    setChip([...chips].some((c) => c.dataset.filter === f) ? f : 'all');
    apply(f, words[0] || ''); goFeatured();
  };
  document.querySelector('[data-search]')?.addEventListener('submit', (e) => { e.preventDefault(); search(input.value, select.value); });
  document.querySelectorAll('[data-q]').forEach((b) => b.addEventListener('click', () => { input.value = b.dataset.q; select.value = 'all'; search(b.dataset.q); }));
  document.querySelectorAll('[data-focus-search]').forEach((a) => a.addEventListener('click', (e) => { e.preventDefault(); scrollTo({ top: 0, behavior: smooth }); input.focus({ preventScroll: true }); }));
  addEventListener('keydown', (e) => { if (input && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); scrollTo({ top: 0, behavior: smooth }); input.focus({ preventScroll: true }); } });

  /* ---------- rail: prev/next buttons + arrow keys (no auto-rotation) ---------- */
  const prev = document.querySelector('[data-prev]');
  const next = document.querySelector('[data-next]');
  const step = () => { const first = rail.querySelector('li:not([hidden])'); return first ? first.getBoundingClientRect().width + 24 : 300; };
  function updateArrows() {
    if (!rail) return;
    const max = rail.scrollWidth - rail.clientWidth - 24;
    prev.disabled = rail.scrollLeft <= 4;
    next.disabled = rail.scrollLeft >= max;
  }
  prev?.addEventListener('click', () => rail.scrollBy({ left: -step(), behavior: smooth }));
  next?.addEventListener('click', () => rail.scrollBy({ left: step(), behavior: smooth }));
  rail?.addEventListener('scroll', updateArrows, { passive: true });
  rail?.addEventListener('keydown', (e) => {
    if (e.target !== rail) return;
    if (e.key === 'ArrowRight') { e.preventDefault(); rail.scrollBy({ left: step(), behavior: smooth }); }
    if (e.key === 'ArrowLeft') { e.preventDefault(); rail.scrollBy({ left: -step(), behavior: smooth }); }
  });
  addEventListener('resize', updateArrows);
  updateArrows();

  /* ---------- install demo ---------- */
  const row = document.querySelector('[data-install]');
  if (row) {
    const btn = row.querySelector('[data-install-btn]');
    const label = btn.querySelector('span');
    const status = row.querySelector('[data-install-status]');
    const fill = row.querySelector('[data-install-fill]');
    const live = document.querySelector('[data-install-live]');
    const stepEls = document.querySelectorAll('[data-steps] li');
    const steps = [
      ['Downloading 0.2.4', 0.3, 'Downloading the Mentor 0.2.4 package.'],
      ['Checking signature', 0.65, 'Checking the TUF signature: the package must match the approved release and must not be revoked.'],
      ['Installing', 0.92, 'Signature matches. Installing on this machine.'],
    ];
    let busy = false;
    btn.addEventListener('click', () => {
      if (busy) return;
      if (btn.dataset.done) { stepEls[3].classList.add('is-on'); live.textContent = 'Mentor opens with a one-time launch code, no second sign-in.'; return; }
      busy = true; btn.setAttribute('aria-busy', 'true'); label.textContent = 'Installing'; row.classList.add('is-installing');
      stepEls.forEach((s) => s.classList.remove('is-on'));
      let i = 0;
      const tick = () => {
        if (i < steps.length) {
          const [s, lvl, msg] = steps[i];
          stepEls[i].classList.add('is-on'); i++;
          status.textContent = s; fill.style.transform = `scaleX(${lvl})`; live.textContent = msg;
          setTimeout(tick, reduced ? 300 : 1100);
        } else {
          fill.style.transform = 'scaleX(1)';
          status.textContent = 'Windows, 0.2.4 installed';
          live.textContent = 'Installed and verified. Press Open to launch, or roll back any time.';
          btn.removeAttribute('aria-busy'); label.textContent = 'Open'; btn.querySelector('svg').style.display = 'none'; btn.dataset.done = '1'; busy = false;
          setTimeout(() => row.classList.remove('is-installing'), 900);
        }
      };
      tick();
    });
  }

  /* ---------- newsletter: inline validation, error near field ---------- */
  document.querySelectorAll('form[data-endpoint]').forEach((f) => {
    const inp = f.querySelector('input'); const help = f.querySelector('[aria-live]');
    const original = help.textContent;
    inp.addEventListener('input', () => { if (inp.hasAttribute('aria-invalid') && inp.checkValidity()) { inp.removeAttribute('aria-invalid'); help.classList.remove('is-error'); help.textContent = original; } });
    f.addEventListener('submit', (e) => {
      e.preventDefault();
      if (!inp.checkValidity()) { inp.setAttribute('aria-invalid', 'true'); help.classList.add('is-error'); help.textContent = 'That address looks incomplete. Write it as name@example.com.'; inp.focus(); return; }
      help.classList.remove('is-error');
      help.textContent = 'Nothing was sent: this form is not connected yet.';
    });
  });

  /* ---------- stagger reveal (content visible without JS / reduced motion) ---------- */
  const groups = ['.bento > *', '.cats > li', '.rail > li', '.funnel > li', '.trust > li', '.perks > li', '.build__steps > li'];
  if (!reduced && 'IntersectionObserver' in window) {
    const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add('is-in'); io.unobserve(e.target); } }), { rootMargin: '0px 0px -6% 0px' });
    groups.forEach((sel) => document.querySelectorAll(sel).forEach((el, i) => { el.dataset.reveal = ''; el.style.setProperty('--i', i % 6); io.observe(el); }));
  }
})();
