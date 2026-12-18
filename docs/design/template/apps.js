(() => {
  const A = Object.values(window.VS_APPS), F = window.VS_FMT;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const norm = (s) => s.toLowerCase().normalize('NFD').replace(/\p{Diacritic}/gu, '').replace(/đ/g, 'd');
  const ico = (n, s = 16) => `<svg width="${s}" height="${s}" aria-hidden="true"><use href="#${n}"/></svg>`;
  const form = $('[data-flt]');
  const grid = $('[data-grid]');

  /* facet options, built from the catalogue */
  const CATS = []; A.forEach((a) => { if (!CATS.some((c) => c[0] === a.catKey)) CATS.push([a.catKey, a.cat]); });
  const PLATS = ['web', 'windows', 'macos', 'linux'].filter((p) => A.some((a) => a.platforms.includes(p)));
  $('[data-opts="cat"]').innerHTML = CATS.map(([k, n]) => `<li><label class="fopt"><input type="checkbox" name="cat" value="${k}"><span>${n}</span><span class="fopt__n" data-n="cat-${k}"></span></label></li>`).join('');
  $('[data-opts="platform"]').innerHTML = PLATS.map((p) => `<li><label class="fopt"><input type="checkbox" name="platform" value="${p}">${ico(F.platform[p][0], 16)}<span>${F.platform[p][1]}</span><span class="fopt__n" data-n="platform-${p}"></span></label></li>`).join('');

  const maxEl = $('#fmax');
  const top = Math.ceil(Math.max(...A.map((a) => a.price)) / 10000) * 10000;
  maxEl.max = top; maxEl.value = top;
  const searchIndex = new Map(A.map((a) => [a.id, norm([a.name, a.tagline, a.cat, a.dev, ...a.features].join(' '))]));

  /* state <-> form <-> URL */
  const DEFAULT = { q: '', cat: [], platform: [], price: 'any', max: top, trial: false, oss: false, fav: false, sort: 'rec' };
  const read = () => ({
    q: $('#fq').value.trim(),
    cat: $$('input[name="cat"]:checked').map((i) => i.value),
    platform: $$('input[name="platform"]:checked').map((i) => i.value),
    price: $('input[name="price"]:checked').value,
    max: +maxEl.value,
    trial: $('input[name="trial"]').checked,
    oss: $('input[name="oss"]').checked,
    fav: $('input[name="fav"]').checked,
    sort: $('#sort').value
  });
  const write = (s) => {
    $('#fq').value = s.q;
    $$('input[name="cat"]').forEach((i) => { i.checked = s.cat.includes(i.value); });
    $$('input[name="platform"]').forEach((i) => { i.checked = s.platform.includes(i.value); });
    $$('input[name="price"]').forEach((i) => { i.checked = i.value === s.price; });
    maxEl.value = s.max; $('input[name="trial"]').checked = s.trial; $('input[name="oss"]').checked = s.oss; $('input[name="fav"]').checked = s.fav;
    $('#sort').value = s.sort;
  };
  const fromURL = () => {
    const p = new URLSearchParams(location.search);
    const list = (k, ok) => (p.get(k) || '').split(',').filter((v) => ok.includes(v));
    const price = ['free', 'paid'].includes(p.get('price')) ? p.get('price') : 'any';
    const max = Math.min(top, Math.max(+maxEl.min, +p.get('max') || top));
    const sort = [...$('#sort').options].some((o) => o.value === p.get('sort')) ? p.get('sort') : 'rec';
    return { q: p.get('q') || '', cat: list('cat', CATS.map((c) => c[0])), platform: list('platform', PLATS), price, max, trial: p.get('trial') === '1', oss: p.get('oss') === '1', fav: p.get('fav') === '1', sort };
  };
  const toURL = (s) => {
    const p = new URLSearchParams();
    if (s.q) p.set('q', s.q);
    if (s.cat.length) p.set('cat', s.cat.join(','));
    if (s.platform.length) p.set('platform', s.platform.join(','));
    if (s.price !== 'any') p.set('price', s.price);
    if (s.max < top && s.price !== 'free') p.set('max', s.max);
    if (s.trial) p.set('trial', '1');
    if (s.oss) p.set('oss', '1');
    if (s.fav) p.set('fav', '1');
    if (s.sort !== 'rec') p.set('sort', s.sort);
    const qs = p.toString().replace(/%2C/g, ',');
    history.replaceState(null, '', qs ? `?${qs}` : location.pathname);
  };

  /* filtering; `skip` leaves one facet out so its counts show what you would get */
  const isFav = (id) => !!window.VS_FAV?.has(id);
  const match = (a, s, skip) => {
    if (s.q && !norm(s.q).split(/\s+/).every((w) => searchIndex.get(a.id).includes(w))) return false;
    if (skip !== 'cat' && s.cat.length && !s.cat.includes(a.catKey)) return false;
    if (skip !== 'platform' && s.platform.length && !s.platform.some((p) => a.platforms.includes(p))) return false;
    if (skip !== 'price') {
      if (s.price === 'free' && a.price !== 0) return false;
      if (s.price === 'paid' && a.price === 0) return false;
      if (s.price !== 'free' && a.price > s.max) return false;
    }
    if (skip !== 'trial' && s.trial && !a.trial) return false;
    if (skip !== 'oss' && s.oss && !a.oss) return false;
    if (skip !== 'fav' && s.fav && !isFav(a.id)) return false;
    return true;
  };
  const sorters = {
    rec: () => 0,
    new: (a, b) => b.updated.localeCompare(a.updated),
    'price-asc': (a, b) => a.price - b.price,
    'price-desc': (a, b) => b.price - a.price,
    name: (a, b) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' })
  };

  const card = (a) => { const art = window.VS_ART(a); return `
    <li class="card">
      <div class="card__art ${art.cls}">${art.html}${a.oss ? '<span class="badge badge--light">Open source</span>' : a.trial ? '<span class="badge badge--dark">Free trial</span>' : ''}</div>
      <div class="card__body">
        <p class="card__cat">${a.cat}</p><h3>${a.name}</h3>
        <p class="card__desc">${a.tagline}</p><p class="card__dev">by ${a.dev}</p>
        <ul class="card__meta" aria-label="Platforms">${a.platforms.map((p) => `<li>${ico(F.platform[p][0], 13)}${F.platform[p][1]}</li>`).join('')}</ul>
      </div>
      <div class="card__foot">
        <span class="price">${F.vnd(a.price)}${a.sample ? '<small class="price__note">sample price</small>' : ''}</span>
        <a class="btn btn--soft btn--sm" href="product.html?app=${a.id}">View app<span class="sr-only">: ${a.name}</span></a>
      </div>
    </li>`; };

  const LABEL = { free: 'Free', paid: 'Paid', trial: 'Free trial', oss: 'Open source' };
  const chips = (s) => [
    ...(s.q ? [[`“${s.q}”`, () => { $('#fq').value = ''; }]] : []),
    ...s.cat.map((k) => [CATS.find((c) => c[0] === k)[1], () => { $(`input[name="cat"][value="${k}"]`).checked = false; }]),
    ...s.platform.map((p) => [F.platform[p][1], () => { $(`input[name="platform"][value="${p}"]`).checked = false; }]),
    ...(s.price !== 'any' ? [[LABEL[s.price], () => { $('input[name="price"][value="any"]').checked = true; }]] : []),
    ...(s.max < top && s.price !== 'free' ? [[`Up to ${F.vnd(s.max)}`, () => { maxEl.value = top; }]] : []),
    ...(s.trial ? [[LABEL.trial, () => { $('input[name="trial"]').checked = false; }]] : []),
    ...(s.oss ? [[LABEL.oss, () => { $('input[name="oss"]').checked = false; }]] : []),
    ...(s.fav ? [['My favorites', () => { $('input[name="fav"]').checked = false; }]] : [])
  ];
  let chipActions = [];

  let first = true;
  const apply = () => {
    const s = read();
    const list = A.filter((a) => match(a, s)).sort(sorters[s.sort]);

    /* facet counts; options that would give nothing are disabled unless already ticked */
    const count = (skip, test) => A.filter((a) => match(a, s, skip) && test(a)).length;
    const setN = (key, n, input) => { $(`[data-n="${key}"]`).textContent = n; if (input) input.disabled = n === 0 && !input.checked; };
    CATS.forEach(([k]) => setN(`cat-${k}`, count('cat', (a) => a.catKey === k), $(`input[name="cat"][value="${k}"]`)));
    PLATS.forEach((p) => setN(`platform-${p}`, count('platform', (a) => a.platforms.includes(p)), $(`input[name="platform"][value="${p}"]`)));
    setN('free', count('price', (a) => a.price === 0), $('input[name="price"][value="free"]'));
    setN('paid', count('price', (a) => a.price > 0), $('input[name="price"][value="paid"]'));
    setN('trial', count('trial', (a) => a.trial), $('input[name="trial"]'));
    setN('oss', count('oss', (a) => a.oss), $('input[name="oss"]'));
    setN('fav', count('fav', (a) => isFav(a.id)), $('input[name="fav"]'));
    maxEl.disabled = s.price === 'free';
    $('[data-max-out]').textContent = s.max >= top ? 'Any' : F.vnd(s.max);

    /* results */
    const paint = () => {
      grid.innerHTML = list.map(card).join('');
      window.VS_FAV?.decorate(grid);
      $('[data-empty]').hidden = list.length > 0;
      $('[data-empty-hint]').textContent = s.fav && !window.VS_FAV?.list().length ? 'You have no favorites yet. Press the heart on any app to keep it here.' : s.q ? `Nothing matches “${s.q}” with these filters. Check the spelling, or remove a filter.` : 'Try removing a filter, or search for a different job.';
    };
    if (first || reduced) paint();
    else { grid.classList.add('is-updating'); setTimeout(() => { paint(); requestAnimationFrame(() => grid.classList.remove('is-updating')); }, 120); }
    first = false;

    $('[data-count-text]').textContent = list.length === A.length ? `${A.length} apps, all scanned and signed` : `${list.length} of ${A.length} apps`;
    $('[data-done-n]').textContent = list.length;

    const cs = chips(s); chipActions = cs.map((c) => c[1]);
    $('[data-chips]').innerHTML = cs.map(([t], i) => `<li><button type="button" data-chip="${i}" aria-label="Remove filter: ${t}">${t}${ico('i-x', 16)}</button></li>`).join('');
    const n = cs.length - (s.q ? 1 : 0);
    $('[data-flt-n]').hidden = !n; $('[data-flt-n]').textContent = n;
    $$('[data-clear]').forEach((b) => { b.hidden = b.closest('.flt__head') ? !cs.length : false; });

    toURL(s);
  };

  /* events */
  let t;
  $('#fq').addEventListener('input', () => { clearTimeout(t); t = setTimeout(apply, 180); });
  form.addEventListener('change', (e) => { if (e.target.id !== 'fq') apply(); });
  maxEl.addEventListener('input', () => { $('[data-max-out]').textContent = +maxEl.value >= top ? 'Any' : F.vnd(+maxEl.value); });
  form.addEventListener('submit', (e) => e.preventDefault());
  $('#sort').addEventListener('change', apply);
  const clearAll = () => { write({ ...DEFAULT, sort: $('#sort').value }); apply(); };
  form.addEventListener('reset', (e) => { e.preventDefault(); clearAll(); $('#fq').focus(); });
  $('[data-empty] [data-clear]').addEventListener('click', () => { clearAll(); $('#fq').focus(); });
  $('[data-chips]').addEventListener('click', (e) => {
    const b = e.target.closest('[data-chip]'); if (!b) return;
    const i = +b.dataset.chip; chipActions[i](); apply();
    const next = $(`[data-chip="${Math.min(i, chipActions.length - 2)}"]`);
    (next || $('#fq')).focus();
  });

  /* phone: collapsible filter block above the results */
  const panel = $('.filters-panel'); const toggle = $('[data-flt-toggle]');
  const setOpen = (open) => { panel.classList.toggle('is-open', open); toggle.setAttribute('aria-expanded', String(open)); };
  toggle.addEventListener('click', () => setOpen(!panel.classList.contains('is-open')));
  $('[data-flt-done]').addEventListener('click', () => {
    setOpen(false); toggle.focus();
    $('.results').scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
  });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && panel.classList.contains('is-open') && getComputedStyle(toggle).display !== 'none') { setOpen(false); toggle.focus(); } });

  /* hearts change the favorites filter and counts */
  addEventListener('vs-fav', () => { const s = read(); if (s.fav) apply(); else setTimeout(() => { const f = $('input[name="fav"]'); const n = A.filter((a) => match(a, s, 'fav') && isFav(a.id)).length; $('[data-n="fav"]').textContent = n; f.disabled = n === 0 && !f.checked; }); });

  write(fromURL());
  apply();
})();
