(() => {
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const form = $('[data-up-form]');
  const ico = (n, s = 18) => `<svg width="${s}" height="${s}" aria-hidden="true"><use href="#${n}"/></svg>`;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const size = (b) => b > 1e9 ? (b / 1e9).toFixed(1) + ' GB' : b > 1e6 ? (b / 1e6).toFixed(1) + ' MB' : Math.max(1, Math.round(b / 1e3)) + ' KB';
  const vnd = (n) => new Intl.NumberFormat('vi-VN').format(n) + ' ₫';

  let user = null;
  try { user = JSON.parse(localStorage.getItem('vs-user') || 'null'); } catch (e) {}
  $('[data-guest-warn]').hidden = !!user;
  if (user && !form.elements.support.value) form.elements.support.value = user.email;

  /* permissions list */
  const PERMS = [
    ['net', 'i-net', 'Internet', 'Talk to your servers or an AI API'],
    ['files', 'i-folder', 'Files the user picks', 'Open or save files chosen in a dialog'],
    ['mic', 'i-mic', 'Microphone', 'Record audio while the user allows it'],
    ['camera', 'i-camera', 'Camera', 'Take photos or video'],
    ['notify', 'i-bell', 'Notifications', 'Show reminders and alerts']
  ];
  $('[data-perms]').innerHTML = PERMS.map(([id, i, n, d]) => `
    <li>
      <label class="check"><input type="checkbox" name="perm" value="${id}" aria-controls="why-${id}-wrap">${ico(i, 22)}<span><b>${n}</b><small>${d}</small></span></label>
      <div class="field" id="why-${id}-wrap" hidden>
        <label for="why-${id}">Why does the app need this?</label>
        <input class="input" id="why-${id}" name="why-${id}" maxlength="140" aria-describedby="why-${id}-err" placeholder="e.g. Sends your prompts to our server to generate text.">
        <p class="error" id="why-${id}-err"></p>
      </div>
    </li>`).join('');
  $$('input[name="perm"]').forEach((c) => c.addEventListener('change', () => {
    const wrap = document.getElementById(`why-${c.value}-wrap`);
    wrap.hidden = !c.checked;
    if (c.checked) wrap.querySelector('input').focus();
  }));

  /* app id follows the name until edited by hand */
  const nameEl = $('#name'), idEl = $('#appid');
  let idTouched = false;
  const slug = (s) => s.toLowerCase().normalize('NFD').replace(/\p{Diacritic}/gu, '').replace(/đ/g, 'd').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
  nameEl.addEventListener('input', () => { if (!idTouched) idEl.value = slug(nameEl.value); });
  idEl.addEventListener('input', () => { idTouched = idEl.value !== ''; idEl.value = idEl.value.toLowerCase().replace(/[^a-z0-9-]/g, ''); });

  /* counters */
  $$('[data-counter]').forEach((c) => {
    const el = document.getElementById(c.dataset.counter); const max = +el.maxLength;
    const upd = () => { c.textContent = `${el.value.length} / ${max}`; c.classList.toggle('is-over', el.value.length >= max); };
    el.addEventListener('input', upd); upd();
  });

  /* conditional fields */
  const platforms = () => $$('input[name="platform"]:checked').map((c) => c.value);
  const model = () => $('input[name="model"]:checked').value;
  const syncWhen = () => {
    const p = platforms();
    $('[data-when="web"]').hidden = !p.includes('web');
    $('[data-when="desktop"]').hidden = !p.some((x) => x !== 'web');
    $('[data-when="paid"]').hidden = model() !== 'paid';
  };
  form.addEventListener('change', syncWhen);

  /* price formatting */
  const priceEl = $('#price');
  const priceVal = () => +priceEl.value.replace(/\D/g, '') || 0;
  priceEl.addEventListener('input', () => {
    const n = priceVal();
    priceEl.value = n ? new Intl.NumberFormat('vi-VN').format(n) : '';
    $('[data-price-out]').textContent = n ? vnd(n) : '—';
  });

  /* files: drop zones (click and keyboard work through the native file input) */
  const files = { icon: null, shots: [], pkg: null };
  const iconPrev = $('[data-icon-prev]');
  const setIcon = (f) => {
    const err = !/^image\/(png|svg\+xml|jpeg|webp)$/.test(f.type) ? 'Use a PNG, SVG, JPG or WebP image.' : f.size > 1e6 ? `That icon is ${size(f.size)}. Keep it under 1 MB.` : '';
    showErr('icon', err);
    if (err) return;
    files.icon = f;
    const url = URL.createObjectURL(f); files.iconUrl = url; files.colour = null;
    iconPrev.innerHTML = `<img src="${url}" alt="Icon preview">`; iconPrev.classList.add('has-img');
    const img = new Image();
    img.onload = () => { files.colour = window.VS_STYLE?.fromImage(img) || null; refresh(); if (f.type !== 'image/svg+xml' && (img.naturalWidth !== img.naturalHeight || img.naturalWidth < 512)) showErr('icon', '', `Icon is ${img.naturalWidth}×${img.naturalHeight}. A square of at least 512 px looks sharpest.`); };
    img.src = url;
    dirty = true; refresh();
  };
  const shotsEl = $('[data-shots]');
  const renderShots = () => {
    shotsEl.innerHTML = files.shots.map((s, i) => `
      <li class="shot"><img src="${s.url}" alt="Screenshot ${i + 1}: ${esc(s.file.name)}"><span class="shot__n">${i === 0 ? 'Lead' : i + 1}</span>
        <div class="shot__tools">
          <span style="display:flex;gap:4px">
            <button type="button" data-move="${i}" data-dir="-1" aria-label="Move screenshot ${i + 1} earlier" ${i === 0 ? 'disabled' : ''}>${ico('i-left', 16)}</button>
            <button type="button" data-move="${i}" data-dir="1" aria-label="Move screenshot ${i + 1} later" ${i === files.shots.length - 1 ? 'disabled' : ''}>${ico('i-right', 16)}</button>
          </span>
          <button type="button" data-remove="${i}" aria-label="Remove screenshot ${i + 1}">${ico('i-trash', 16)}</button>
        </div>
      </li>`).join('');
  };
  shotsEl.addEventListener('click', (e) => {
    const m = e.target.closest('[data-move]'), r = e.target.closest('[data-remove]');
    if (m) { const i = +m.dataset.move, j = i + +m.dataset.dir; [files.shots[i], files.shots[j]] = [files.shots[j], files.shots[i]]; renderShots(); (shotsEl.querySelector(`[data-move="${j}"][data-dir="${m.dataset.dir}"]:not(:disabled)`) || shotsEl.querySelector(`[data-remove="${j}"]`)).focus(); }
    if (r) { const i = +r.dataset.remove; URL.revokeObjectURL(files.shots[i].url); files.shots.splice(i, 1); renderShots(); (shotsEl.querySelector(`[data-remove="${Math.min(i, files.shots.length - 1)}"]`) || $('#shots')).focus(); }
    refresh();
  });
  const addShots = (list) => {
    const skipped = [];
    [...list].forEach((f) => {
      if (files.shots.length >= 8) return skipped.push(`${f.name} (8 is the limit)`);
      if (!/^image\/(png|jpeg|webp)$/.test(f.type)) return skipped.push(`${f.name} (not PNG, JPG or WebP)`);
      if (f.size > 5e6) return skipped.push(`${f.name} (${size(f.size)}, over 5 MB)`);
      files.shots.push({ file: f, url: URL.createObjectURL(f) });
    });
    showErr('shots', skipped.length ? `Skipped: ${skipped.join(', ')}.` : '');
    renderShots(); dirty = true; refresh();
  };
  const setPkg = (f) => {
    files.pkg = f;
    $('[data-pkg-row]').innerHTML = `<div class="file-row">${ico('i-file', 22)}<div><b>${esc(f.name)}</b><span>${size(f.size)}, ready to upload</span></div><button class="btn btn--sm btn--danger-ghost" type="button" data-pkg-remove>${ico('i-trash', 16)}Remove</button></div>`;
    showErr('pkg', ''); dirty = true; refresh();
  };
  $('[data-pkg-row]').addEventListener('click', (e) => { if (e.target.closest('[data-pkg-remove]')) { files.pkg = null; $('#pkg').value = ''; $('[data-pkg-row]').innerHTML = ''; $('#pkg').focus(); refresh(); } });

  const handlers = { icon: (l) => l[0] && setIcon(l[0]), shots: addShots, pkg: (l) => l[0] && setPkg(l[0]) };
  $$('[data-drop]').forEach((zone) => {
    const key = zone.dataset.drop; const input = zone.querySelector('input');
    input.addEventListener('change', () => { handlers[key](input.files); if (key === 'shots') input.value = ''; });
    ['dragenter', 'dragover'].forEach((t) => zone.addEventListener(t, (e) => { e.preventDefault(); zone.classList.add('is-over'); }));
    ['dragleave', 'drop'].forEach((t) => zone.addEventListener(t, (e) => { e.preventDefault(); zone.classList.remove('is-over'); }));
    zone.addEventListener('drop', (e) => handlers[key](e.dataTransfer.files));
  });

  /* validation */
  const v = (id) => document.getElementById(id);
  const rules = {
    name: () => v('name').value.trim().length >= 2 ? '' : 'Enter the app name.',
    appid: () => !v('appid').value ? 'Enter an app ID.' : /^[a-z0-9]([a-z0-9-]{1,38})[a-z0-9]$/.test(v('appid').value) ? '' : 'Use 3 to 40 lowercase letters, numbers or hyphens, not starting or ending with a hyphen.',
    category: () => v('category').value ? '' : 'Choose a category.',
    support: () => v('support').value && v('support').checkValidity() ? '' : 'Enter a support email, like help@example.com.',
    tagline: () => v('tagline').value.trim().length >= 10 ? '' : 'Write a one-line description of at least 10 characters.',
    about: () => v('about').value.trim().length >= 50 ? '' : `Write at least 50 characters (${v('about').value.trim().length} so far).`,
    icon: () => files.icon ? '' : 'Add an app icon.',
    shots: () => files.shots.length ? '' : 'Add at least one screenshot. Listings without a preview are not approved.',
    platforms: () => platforms().length ? '' : 'Choose at least one platform.',
    weburl: () => !platforms().includes('web') ? '' : /^https:\/\/[^\s.]+\.[^\s]+$/.test(v('weburl').value) ? '' : 'Enter the web address, starting with https://',
    pkg: () => !platforms().some((p) => p !== 'web') || files.pkg ? '' : 'Add the installer or archive for desktop.',
    version: () => /^\d+\.\d+\.\d+(-[\w.]+)?$/.test(v('version').value.trim()) ? '' : 'Use a version like 1.0.0',
    price: () => model() !== 'paid' ? '' : priceVal() >= 10000 ? '' : 'Set a price of at least 10.000 ₫, or choose Free.',
    policy: () => v('policy').checked ? '' : 'Confirm the app follows the content policy.'
  };
  PERMS.forEach(([id, , n]) => { rules[`why-${id}`] = () => !$(`input[name="perm"][value="${id}"]`).checked || v(`why-${id}`).value.trim().length >= 10 ? '' : `Explain why the app needs ${n.toLowerCase()} (at least 10 characters).`; });
  const sectionOf = { 's-basics': ['name', 'appid', 'category', 'support', 'tagline', 'about'], 's-media': ['icon', 'shots'], 's-package': ['platforms', 'weburl', 'pkg', 'version'], 's-pricing': ['price'], 's-perms': PERMS.map(([id]) => `why-${id}`), 's-review': ['policy'] };

  function showErr(id, msg, warn) {
    const el = v(id); const out = v(id + '-err');
    out.textContent = msg || warn || '';
    out.style.color = !msg && warn ? 'var(--color-muted-foreground)' : '';
    const target = el.closest('.drop') || el;
    if (msg) target.setAttribute('aria-invalid', 'true'); else target.removeAttribute('aria-invalid');
    return msg;
  }
  const check = (id) => showErr(id, rules[id]());
  Object.keys(rules).forEach((id) => {
    const el = v(id); if (!el || el.type === 'file' || el.tagName === 'FIELDSET') return;
    el.addEventListener('blur', () => { if (el.value || el.getAttribute('aria-invalid')) check(id); });
    el.addEventListener(el.type === 'checkbox' || el.tagName === 'SELECT' ? 'change' : 'input', () => { if (el.getAttribute('aria-invalid')) check(id); });
  });
  form.addEventListener('change', (e) => { if (e.target.name === 'platform' && v('platforms-err').textContent) check('platforms'); });

  /* section progress + manifest */
  const navLinks = $$('[data-up-nav] a');
  const progress = $('[data-progress-text]');
  const toml = $('[data-toml]');
  const q = (s) => `<span class="s">"${esc(s.replace(/\\/g, '\\\\').replace(/"/g, '\\"'))}"</span>`;
  const line = (k, val) => `<span class="k">${k.padEnd(11)}</span>= ${val}`;
  /* live listing card, same markup and rules as the catalogue */
  const preview = $('[data-preview]');
  const renderPreview = () => {
    if (!preview || !window.VS_ART) return;
    const a = { id: v('appid').value || 'your-app', name: v('name').value.trim() || 'Your app', tagline: v('tagline').value.trim() || 'Your one-line description',
      cat: v('category').value || 'Category', dev: user ? user.name : 'you', icon: files.iconUrl, mono: (v('name').value.trim() || '?').slice(0, 2),
      shots: files.shots.map((s) => s.url), colour: files.colour };
    const art = window.VS_ART(a);
    const price = model() === 'paid' && priceVal() ? vnd(priceVal()) : 'Free';
    preview.innerHTML = `<li class="card" aria-label="Preview of your listing card">
      <div class="card__art ${art.cls}">${art.html}</div>
      <div class="card__body"><p class="card__cat">${esc(a.cat)}</p><h3>${esc(a.name)}</h3><p class="card__desc">${esc(a.tagline)}</p><p class="card__dev">by ${esc(a.dev)}</p></div>
      <div class="card__foot"><span class="price">${price}</span><span class="btn btn--soft btn--sm" aria-hidden="true">View app</span></div></li>`;
  };
  function refresh() {
    renderPreview();
    /* clear errors that are now fixed, including fields filled by script (app ID) */
    Object.keys(rules).forEach((id) => { const out = v(id + '-err'); if (out && out.textContent && !out.style.color && !rules[id]()) showErr(id, ''); });
    let done = 0;
    navLinks.forEach((a) => {
      const ok = sectionOf[a.hash.slice(1)].every((id) => !rules[id]());
      a.classList.toggle('is-done', ok); if (ok) done++;
      a.querySelector('.n-badge').setAttribute('aria-label', ok ? 'complete' : '');
    });
    progress.textContent = `${done} of 6 sections complete.`;
    const perms = $$('input[name="perm"]:checked').map((c) => c.value);
    const p = platforms();
    toml.innerHTML = [
      line('id', q(v('appid').value || 'your-app')),
      line('name', q(v('name').value || 'Your App')),
      line('category', q(v('category').value || '')),
      line('version', q(v('version').value || '0.1.0')),
      line('channel', q($('input[name="channel"]:checked').value)),
      line('platforms', `[${p.map(q).join(', ')}]`),
      ...(p.includes('web') ? [line('web_url', q(v('weburl').value))] : []),
      line('price_vnd', `<span class="n">${model() === 'paid' ? priceVal() : 0}</span>`),
      ...(model() === 'paid' && form.elements.trial.checked ? [line('trial', '<span class="n">true</span>')] : []),
      line('license', q(v('license').value)),
      '',
      ...perms.map((id) => `<span class="k">[permissions.${id}]</span>\n${line('reason', q(v(`why-${id}`).value))}`)
    ].join('\n');
  }
  let dirty = false;
  form.addEventListener('input', () => { dirty = true; refresh(); });
  form.addEventListener('change', () => { dirty = true; refresh(); });
  addEventListener('beforeunload', (e) => { if (dirty) { e.preventDefault(); e.returnValue = ''; } });

  $('[data-copy]').addEventListener('click', async (e) => {
    const b = e.currentTarget; const label = b.querySelector('span');
    try { await navigator.clipboard.writeText(toml.textContent); label.textContent = 'Copied'; }
    catch (err) { label.textContent = 'Copy failed: select the text instead'; }
    setTimeout(() => { label.textContent = 'Copy f-app.toml'; }, 2000);
  });

  /* nav: highlight the section in view */
  if ('IntersectionObserver' in window) {
    const io = new IntersectionObserver((es) => es.forEach((en) => {
      if (en.isIntersecting) navLinks.forEach((a) => a.setAttribute('aria-current', String(a.hash === '#' + en.target.id)));
    }), { rootMargin: '-120px 0px -55% 0px' });
    $$('[data-sec]').forEach((s) => io.observe(s));
  }

  /* submit */
  const sum = $('[data-errsum]');
  const focusField = (id) => {
    const el = v(id);
    (el.type === 'file' ? el : el.tagName === 'FIELDSET' ? el.querySelector('input') : el).focus();
    el.closest('.field, .panel').scrollIntoView({ block: 'center', behavior: reduced ? 'auto' : 'smooth' });
  };
  sum.addEventListener('click', (e) => { const a = e.target.closest('a'); if (!a) return; e.preventDefault(); focusField(a.hash.slice(1)); });
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const errs = Object.keys(rules).map((id) => [id, check(id)]).filter(([, m]) => m);
    if (!user) errs.unshift(['policy', 'Sign in before you submit. Your answers stay on this page.']);
    if (errs.length) {
      sum.querySelector('ul').innerHTML = errs.map(([id, m]) => `<li><a href="#${id}">${esc(m)}</a></li>`).join('');
      if (!user) sum.querySelector('li a').outerHTML = `<a href="login.html?next=upload.html">Sign in before you submit.</a> Your answers stay on this page until you leave it.`;
      sum.hidden = false; sum.focus(); sum.scrollIntoView({ block: 'start', behavior: reduced ? 'auto' : 'smooth' });
      return;
    }
    sum.hidden = true;
    const btn = $('[data-submit]'); btn.disabled = true; btn.setAttribute('aria-busy', 'true'); btn.lastElementChild.textContent = 'Uploading';
    setTimeout(() => {
      dirty = false;
      $('[data-up]').hidden = true; $('[data-guest-warn]').hidden = true; $('.page__head').hidden = true;
      $('[data-sent-name]').textContent = v('name').value.trim();
      $('[data-sent-email]').textContent = v('support').value;
      $('[data-sent-channel]').textContent = $('input[name="channel"]:checked').value === 'beta' ? 'beta testers' : 'everyone';
      const sent = $('[data-sent]'); sent.hidden = false; sent.focus();
      scrollTo({ top: 0, behavior: reduced ? 'auto' : 'smooth' });
      const steps = $$('[data-sent-steps] li'); const live = $('[data-sent-live]');
      const msgs = ['Upload received.', 'Scan finished: no malware, no known vulnerable libraries.', 'Release signed.', 'Waiting for a reviewer. You will get an email.'];
      let i = 0;
      const tick = () => {
        if (i > 0) { steps[i - 1].classList.remove('is-run'); steps[i - 1].classList.add('is-on'); live.textContent = msgs[i - 1]; }
        if (i < steps.length - 1) { steps[i].classList.add('is-run'); i++; setTimeout(tick, reduced ? 300 : 1200); }
        else { steps[i].classList.add('is-run'); live.textContent = msgs[3]; }
      };
      tick();
    }, reduced ? 400 : 1400);
  });

  syncWhen(); renderShots(); refresh();
})();
