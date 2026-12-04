(() => {
  const A = window.VS_APPS, F = window.VS_FMT;
  const id = new URLSearchParams(location.search).get('app');
  const app = A[id] || A.mentor;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const ico = (n, s = 16) => `<svg width="${s}" height="${s}" aria-hidden="true"><use href="#${n}"/></svg>`;
  const art = (a, size) => `<span class="shape shape--${a.shape}" aria-hidden="true"></span>` +
    (a.icon ? `<img src="${a.icon}" alt="" width="${size}" height="${size}">` : `<span class="card__mono" aria-hidden="true">${a.mono}</span>`);
  const date = (d) => new Date(d + 'T00:00:00').toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

  document.title = `${app.name} by ${app.dev}, VietSoft`;
  document.querySelector('meta[name="description"]').content = `${app.name}: ${app.tagline} Permissions, security checks and releases on VietSoft.`;

  const val = { name: app.name, dev: app.dev, cat: app.cat, tagline: app.tagline, price: F.vnd(app.price), version: app.version, channel: app.channel, size: app.size, updated: date(app.updated), license: app.license };
  document.querySelectorAll('[data-f]').forEach((el) => { el.textContent = val[el.dataset.f] ?? ''; });

  document.querySelector('.crumbs a[data-f="cat"]').href = `apps.html?cat=${app.catKey}`;
  const artEl = document.querySelector('[data-art]');
  artEl.classList.add(VS_STYLE.block(app)); artEl.innerHTML = art({ ...app, shape: VS_STYLE.shape(app) }, 76);

  /* platform + check tags */
  document.querySelector('[data-tags]').innerHTML =
    app.platforms.map((p) => `<li>${ico(F.platform[p][0], 14)}${F.platform[p][1]}</li>`).join('') +
    `<li class="is-ok">${ico('i-check', 14)}Signature verified</li>` +
    (app.trial ? `<li>${ico('i-clock', 14)}Free trial</li>` : '');

  /* price + actions */
  const sample = document.querySelector('[data-sample]');
  const help = document.querySelector('[data-price-help]');
  const actions = document.querySelector('[data-actions]');
  const buyHref = `checkout.html?app=${app.id}`;
  if (app.price === 0) {
    help.textContent = 'Free for everyone. Add it to your account to open it from any device.';
    actions.innerHTML = `<a class="btn btn--cta btn--lg" href="${buyHref}">${ico('i-play', 14)}Get it free</a>`;
  } else {
    sample.hidden = !app.sample;
    help.textContent = app.sample ? 'The developer has not set a price yet. This one is a placeholder.' : 'One payment, every device on your account. VAT included.';
    actions.innerHTML = `<a class="btn btn--cta btn--lg" href="${buyHref}">Buy for ${F.vnd(app.price)}</a>` +
      (app.trial ? `<a class="btn btn--soft btn--lg" href="${buyHref}&trial=1">${ico('i-clock', 18)}Start a free trial</a>` : '');
  }
  actions.insertAdjacentHTML('beforeend', `<button type="button" class="btn btn--ghost heart" data-fav="${app.id}" data-fav-label="1">${ico('i-heart', 18)}<span data-fav-text>Add to favorites</span></button>`);

  /* gallery: three layout previews tinted with the app colour */
  const acc = getComputedStyle(artEl).backgroundColor;
  const mocks = [
    ['split', 'Main workspace', `<div class="mock__col"><i class="sk sk--line sk--acc"></i><i class="sk sk--line"></i><i class="sk sk--line"></i><i class="sk sk--line"></i></div><div class="mock__col"><i class="sk sk--hero sk--acc" style="height:46%"></i><i class="sk sk--line"></i><i class="sk sk--line" style="width:70%"></i><i class="sk sk--line" style="width:85%"></i></div>`],
    ['grid', 'Library', `<div class="mock__title"><i class="sk sk--line sk--acc" style="width:30%"></i></div>${'<i class="sk"></i>'.repeat(5)}<i class="sk sk--acc"></i>`],
    ['chat', 'Assistant', '<i class="bubble"></i><i class="bubble bubble--me"></i><i class="bubble" style="max-width:48%"></i><i class="bubble bubble--me" style="max-width:40%"></i><i class="sk" style="height:14%"></i>']
  ];
  const mockHtml = ([kind, , body]) => `<div class="mock mock--${kind}" style="--mock-acc:${acc}"><div class="mock__bar"><i></i><i></i><i></i></div><div class="mock__body">${body}</div></div>`;
  const main = document.querySelector('[data-gallery-main]');
  const thumbs = document.querySelector('[data-gallery-thumbs]');
  /* real screenshots from the developer when there are any; layout previews otherwise */
  const shots = app.shots || [];
  if (shots.length) {
    main.querySelector('.gallery__cap')?.remove();
    mocks.length = 0;
    shots.forEach((src, i) => mocks.push(['shot', `Screenshot ${i + 1} of ${shots.length}`, src]));
  }
  const frameHtml = (m) => m[0] === 'shot' ? `<img class="mock shot-frame" src="${m[2]}" alt="">` : mockHtml(m);
  main.insertAdjacentHTML('afterbegin', mocks.map(frameHtml).join(''));
  const frames = main.querySelectorAll('.mock');
  thumbs.innerHTML = mocks.map((m, i) => `<button type="button" aria-pressed="${i === 0}" aria-label="${m[1]}">${frameHtml(m)}</button>`).join('');
  const show = (i) => {
    frames.forEach((f, j) => { f.hidden = j !== i; });
    thumbs.querySelectorAll('button').forEach((b, j) => b.setAttribute('aria-pressed', String(j === i)));
    main.setAttribute('aria-label', `App preview: ${mocks[i][1]}`);
  };
  thumbs.querySelectorAll('button').forEach((b, i) => b.addEventListener('click', () => show(i)));
  show(0);

  /* sections */
  document.querySelector('[data-about]').innerHTML = app.about.map((p) => `<p>${p}</p>`).join('');
  document.querySelector('[data-features]').innerHTML = app.features.map((f) => `<li>${ico('i-check', 16)}${f}</li>`).join('');
  document.querySelector('[data-perms]').innerHTML = app.perms.map(([i, n, w]) => `<li>${ico(i, 22)}<div><b>${n}</b><span>${w}</span></div></li>`).join('');
  document.querySelector('[data-changes]').innerHTML = app.changes.map(([v, t]) => `<li><b>${v}</b><p>${t}</p></li>`).join('');

  /* more apps */
  document.querySelector('[data-more]').innerHTML = Object.values(A).filter((a) => a.id !== app.id).map((a) => `
    <li class="card">
      <div class="card__art ${VS_ART(a).cls}">${VS_ART(a).html}</div>
      <div class="card__body">
        <p class="card__cat">${a.cat}</p><h3>${a.name}</h3>
        <p class="card__desc">${a.tagline}</p><p class="card__dev">by ${a.dev}</p>
      </div>
      <div class="card__foot"><span class="price">${F.vnd(a.price)}</span><a class="btn btn--soft btn--sm" href="product.html?app=${a.id}">View app<span class="sr-only">: ${a.name}</span></a></div>
    </li>`).join('');
  window.VS_FAV?.decorate(document.querySelector('[data-more]'));

  /* subnav: highlight the section in view */
  const links = [...document.querySelectorAll('[data-subnav] a')];
  if ('IntersectionObserver' in window) {
    const io = new IntersectionObserver((es) => es.forEach((e) => {
      if (!e.isIntersecting) return;
      links.forEach((l) => l.setAttribute('aria-current', String(l.hash === '#' + e.target.id)));
    }), { rootMargin: '-160px 0px -60% 0px' });
    document.querySelectorAll('.pd-sec').forEach((s) => io.observe(s));
  }
  links.forEach((l) => l.addEventListener('click', (e) => {
    e.preventDefault();
    document.querySelector(l.hash).scrollIntoView({ behavior: reduced ? 'auto' : 'smooth' });
    history.replaceState(null, '', l.hash);
  }));
})();
