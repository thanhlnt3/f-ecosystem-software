(() => {
  const A = window.VS_APPS, F = window.VS_FMT, GW = window.VS_GATEWAYS, ORD = window.VS_ORDERS;
  const qs = new URLSearchParams(location.search);
  const app = A[qs.get('app')] || A.mentor;
  const trial = qs.get('trial') === '1' && app.trial;
  const free = app.price === 0 || trial;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  document.title = `Checkout: ${app.name}, VietSoft`;
  $$('[data-f="name"]').forEach((e) => { e.textContent = app.name; });
  $$('[data-f="dev"]').forEach((e) => { e.textContent = app.dev; });
  $$('[data-app-link]').forEach((a) => { a.href = `product.html?app=${app.id}`; });
  const artEl = $('[data-sum-art]');
  artEl.classList.add(VS_STYLE.block(app));
  artEl.innerHTML = `<span class="shape shape--${VS_STYLE.shape(app)}" aria-hidden="true"></span>` + (app.icon ? `<img src="${app.icon}" alt="" width="40" height="40">` : `<span class="card__mono" aria-hidden="true">${app.mono}</span>`);
  $('[data-sample-note]').hidden = !app.sample || free;

  /* account */
  let user = null;
  try { user = JSON.parse(localStorage.getItem('vs-user') || 'null'); } catch (e) {}
  const here = encodeURIComponent(location.pathname.split('/').pop() + location.search);
  $$('[data-login-next], [data-switch]').forEach((a) => { a.href = `login.html?next=${here}`; });
  if (user) {
    $('[data-signed-in]').hidden = false; $('[data-guest]').hidden = true;
    $('[data-user-name]').textContent = user.name; $('[data-user-email]').textContent = user.email;
  }

  /* pricing */
  let seats = 1, disc = 0;
  const seatsEl = $('#seats');
  const total = () => free ? 0 : Math.round(app.price * seats * (1 - disc));
  const gateway = () => $('input[name="gateway"]:checked').value;
  const render = () => {
    const sub = free ? 0 : app.price * seats;
    $('[data-line-label]').textContent = trial ? 'Free trial' : seats > 1 ? `Team licence, ${seats} seats` : (free ? 'Free licence' : 'Personal licence');
    $('[data-subtotal]').textContent = F.vnd(sub);
    $('[data-disc-row]').hidden = !disc || free;
    $('[data-disc]').textContent = '−' + F.vnd(Math.round(sub * disc));
    $('[data-total]').textContent = F.vnd(total());
    $('[data-pay-label]').textContent = trial ? 'Start free trial' : free ? 'Get it free' : `Continue to ${GW[gateway()].name}`;
    $('[data-gw-name]').textContent = GW[gateway()].name;
    $('[data-gw-methods]').textContent = GW[gateway()].methods;
  };
  if (free) {
    ['[data-pay-section]', '[data-inv-section]', '[data-promo]'].forEach((s) => { $(s).hidden = true; });
    $('#h-lic').closest('.panel').hidden = true;
    if (trial) { $('[data-sample-note]').textContent = `You pay ${F.vnd(app.price)} only if you keep it after the trial.`; $('[data-sample-note]').hidden = false; }
    $$('[data-stepper] li b')[1].textContent = 'Confirm';
    $('.sandbox-badge').hidden = true;
  }
  $$('input[name="gateway"]').forEach((r) => r.addEventListener('change', render));

  $$('input[name="licence"]').forEach((r) => r.addEventListener('change', () => {
    const team = r.value === 'team' && r.checked;
    $('[data-seats]').hidden = !team;
    seats = team ? Math.max(2, +seatsEl.value || 2) : 1;
    render(); checkDuplicate();
  }));
  const clampSeats = () => { seats = Math.min(500, Math.max(2, Math.round(+seatsEl.value) || 2)); seatsEl.value = seats; render(); };
  seatsEl.addEventListener('change', clampSeats);
  $$('[data-qty]').forEach((b) => b.addEventListener('click', () => { seatsEl.value = (+seatsEl.value || 2) + +b.dataset.qty; clampSeats(); }));

  $('[data-promo]').addEventListener('submit', (e) => {
    e.preventDefault();
    const code = $('#promo').value.trim().toUpperCase(); const msg = $('#promo-msg');
    if (!code) { msg.textContent = 'Type a code first.'; return; }
    if (code === 'VIETSOFT10') { disc = 0.1; msg.textContent = 'VIETSOFT10 applied: 10% off.'; }
    else { disc = 0; msg.textContent = `${code} is not a valid code. Check the spelling, or leave it blank.`; }
    render();
  });

  /* invoice */
  const invOn = $('#inv-on');
  invOn.addEventListener('change', () => {
    $('[data-inv-fields]').hidden = !invOn.checked;
    if (invOn.checked && !$('#inv-email').value) $('#inv-email').value = user ? user.email : $('#email').value;
  });

  /* never charge twice: an open or paid order for this app blocks a new payment */
  const btn = $('[data-pay-btn]');
  const dup = $('[data-dup]');
  function checkDuplicate() {
    const o = ORD.blocking(app.id);
    const team = seats > 1;
    const block = o && !(o.status === 'paid' && team);
    dup.hidden = !block;
    btn.disabled = !!block;
    if (!block) return;
    const view = ORD.view(o);
    $('[data-dup-text]').innerHTML = o.status === 'pending'
      ? `Order <b>${o.id}</b> for ${app.name} is still ${view === 'checking' ? 'being checked with ' + GW[o.gateway].name : 'waiting for ' + GW[o.gateway].name}. To avoid paying twice, finish or cancel it first. <a href="payment-result.html?order=${o.id}">See that order</a>`
      : `You already own ${app.name} (order <b>${o.id}</b>). <a href="payments.html">See your payments</a>, or choose a team licence to add seats.`;
  }

  /* validation */
  const rules = {
    email: () => user || ($('#email').value && $('#email').checkValidity()) ? '' : $('#email').value ? 'That address looks incomplete. Write it as name@example.com.' : 'Enter the email for your licence.',
    'inv-tax': () => !invOn.checked || !$('#inv-tax').value || /^\d{10}(-\d{3})?$/.test($('#inv-tax').value.trim()) ? '' : 'A tax code has 10 digits, or 10 digits, a dash and 3 more.',
    'inv-address': () => !invOn.checked || !$('#inv-tax').value.trim() || $('#inv-address').value.trim().length > 5 ? '' : 'Enter the company address for the invoice.',
    'inv-email': () => !invOn.checked || ($('#inv-email').value && $('#inv-email').checkValidity()) ? '' : 'Enter the email that should receive the invoice.',
    terms: () => $('#terms').checked ? '' : 'Tick the box to accept the terms of sale.'
  };
  const check = (id) => {
    const msg = rules[id](); const el = document.getElementById(id);
    $('#' + id + '-err').textContent = msg;
    if (msg) el.setAttribute('aria-invalid', 'true'); else el.removeAttribute('aria-invalid');
    return msg;
  };
  Object.keys(rules).forEach((id) => {
    const el = document.getElementById(id);
    el.addEventListener('blur', () => { if (el.value || el.hasAttribute('aria-invalid')) check(id); });
    el.addEventListener(el.type === 'checkbox' ? 'change' : 'input', () => { if (el.hasAttribute('aria-invalid')) check(id); });
  });

  const form = $('[data-co-form]');
  const sum = $('[data-errsum]');
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (btn.disabled) return;
    const errs = Object.keys(rules).map((id) => [id, check(id)]).filter(([, m]) => m);
    if (errs.length) {
      sum.querySelector('ul').innerHTML = errs.map(([id, m]) => `<li><a href="#${id}">${m}</a></li>`).join('');
      sum.hidden = false; sum.focus();
      return;
    }
    sum.hidden = true;
    const order = {
      id: ORD.newId(), appId: app.id, licence: seats > 1 ? 'team' : 'personal', seats, amount: total(),
      gateway: free ? null : gateway(), status: free ? 'paid' : 'pending', createdAt: Date.now(), paidAt: free ? Date.now() : null,
      email: user ? user.email : $('#email').value.trim(), trial,
      invoice: invOn.checked && !free
        ? { requested: true, company: $('#inv-company').value.trim(), taxCode: $('#inv-tax').value.trim(), address: $('#inv-address').value.trim(), email: $('#inv-email').value.trim(), status: 'draft' }
        : { requested: false },
      refunds: []
    };
    ORD.save(order);
    btn.setAttribute('aria-busy', 'true'); btn.disabled = true;
    $('[data-pay-label]').textContent = free ? 'Adding to your account' : `Opening ${GW[order.gateway].name}`;
    setTimeout(() => location.assign(free ? `payment-result.html?order=${order.id}` : `pay-sandbox.html?order=${order.id}`), reduced ? 200 : 700);
  });
  sum.addEventListener('click', (e) => { const a = e.target.closest('a'); if (!a) return; e.preventDefault(); document.querySelector(a.hash)?.focus(); });

  render(); checkDuplicate();
})();
