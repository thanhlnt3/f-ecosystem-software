/* Payment history: orders, invoice status and refund requests. */
(() => {
  const A = window.VS_APPS, F = window.VS_FMT, GW = window.VS_GATEWAYS, ORD = window.VS_ORDERS;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const date = (t) => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

  const STATUS = {
    paid: ['ok', 'Paid'], pending: ['wait', 'Waiting for gateway'], checking: ['wait', 'Checking with gateway'],
    failed: ['bad', 'Failed'], cancelled: ['muted', 'Cancelled']
  };
  const REFUND = {
    requested: ['info', 'Refund requested'],
    awaiting_approval: ['info', 'Refund waiting for approval'],
    awaiting_second: ['info', 'Refund waiting for 2nd approval'],
    refunded: ['ok', 'Refunded'], rejected: ['bad', 'Refund declined']
  };
  const chip = ([cls, text]) => `<span class="chip-s chip-s--${cls}">${text}</span>`;

  const render = () => {
    const list = ORD.list();
    $('[data-empty]').hidden = list.length > 0;
    $('.pay-table').hidden = !list.length;
    $('[data-sample-note]').hidden = !list.some((o) => o.sample);
    $('[data-rows]').innerHTML = list.map((o) => {
      const app = A[o.appId]; const view = ORD.view(o);
      const refunds = (o.refunds || []).map((r) => {
        const label = r.status === 'awaiting_second' ? `${REFUND[r.status][1]} (1 of 2)` : r.status === 'awaiting_approval' && r.amount >= ORD.TWO_APPROVALS_FROM ? `${REFUND[r.status][1]} (0 of 2)` : REFUND[r.status][1];
        return `<span class="pay-refund">${chip([REFUND[r.status][0], label])} <span class="pay-sub">${F.vnd(r.amount)}</span></span>`;
      }).join('');
      const inv = o.status !== 'paid' ? '<span class="pay-sub">None</span>'
        : !o.invoice || !o.invoice.requested ? '<span class="pay-sub">Not requested</span>'
        : o.invoice.status === 'issued' ? chip(['ok', 'Issued']) : `${chip(['muted', 'Draft'])}<span class="pay-sub" style="display:block;margin-top:4px">Waiting for the e-invoice provider</span>`;
      const open = (o.refunds || []).some((r) => !['refunded', 'rejected'].includes(r.status));
      const canRefund = ORD.refundable(o) > 0 && !open && o.amount > 0;
      const icon = app.icon ? `<img src="${app.icon}" alt="">` : app.mono;
      return `<tr>
        <td class="td-app" data-label="App"><div class="pay-app"><span class="pay-app__ico ${app.icon ? '' : VS_STYLE.block(app)}">${icon}</span><div><b>${app.name}${o.sample ? '<span class="sample-tag">Sample</span>' : ''}</b><span>${o.seats > 1 ? `Team licence, ${o.seats} seats` : o.trial ? 'Free trial' : 'Personal licence'}</span></div></div></td>
        <td data-label="Date">${date(o.createdAt)}</td>
        <td data-label="Order"><span class="pay-id">${o.id}</span></td>
        <td data-label="Paid with">${o.gateway ? GW[o.gateway].name : '<span class="pay-sub">Free</span>'}${o.method ? `<span class="pay-sub" style="display:block">${o.method}</span>` : ''}</td>
        <td class="num" data-label="Amount">${F.vnd(o.amount)}</td>
        <td data-label="Status"><div>${chip(STATUS[view])}${refunds}</div></td>
        <td data-label="Invoice"><div>${inv}</div></td>
        <td class="td-actions"><div class="pay-actions">
          <a class="btn btn--soft btn--sm" href="payment-result.html?order=${o.id}">Details<span class="sr-only"> for order ${o.id}</span></a>
          ${canRefund ? `<button class="btn btn--ghost btn--sm" type="button" data-refund="${o.id}">Request refund<span class="sr-only"> for order ${o.id}</span></button>` : ''}
        </div></td>
      </tr>`;
    }).join('');
  };

  /* refund dialog */
  const dlg = $('[data-dlg]'); const form = $('[data-rf]');
  const amountEl = $('#rf-amount');
  let current = null, opener = null;
  const amountVal = () => +amountEl.value.replace(/\D/g, '') || 0;
  const MIN = 10000;
  const asked = () => $('input[name="rf-kind"]:checked').value === 'full' ? ORD.refundable(current) : amountVal();
  const syncDlg = () => {
    const part = $('input[name="rf-kind"]:checked').value === 'part';
    $('[data-rf-part]').hidden = !part;
    $('[data-rf-two]').hidden = asked() < ORD.TWO_APPROVALS_FROM;
  };
  amountEl.addEventListener('input', () => { const n = amountVal(); amountEl.value = n ? new Intl.NumberFormat('vi-VN').format(n) : ''; syncDlg(); if (amountEl.hasAttribute('aria-invalid')) checkAmount(); });
  form.addEventListener('change', syncDlg);
  const err = (id, msg) => { const el = $('#' + id); $('#' + id + '-err').textContent = msg; msg ? el.setAttribute('aria-invalid', 'true') : el.removeAttribute('aria-invalid'); return msg; };
  const checkAmount = () => {
    if ($('input[name="rf-kind"]:checked').value !== 'part') return err('rf-amount', '');
    const n = amountVal(), max = ORD.refundable(current);
    return err('rf-amount', !n ? 'Enter how much you want back.' : n < MIN ? `The smallest refund is ${F.vnd(MIN)}.` : n > max ? `You can get back at most ${F.vnd(max)}.` : '');
  };

  $('[data-rows]').addEventListener('click', (e) => {
    const b = e.target.closest('[data-refund]'); if (!b) return;
    current = ORD.get(b.dataset.refund); opener = b;
    const app = A[current.appId]; const max = ORD.refundable(current);
    $('[data-rf-sub]').textContent = `${app.name}, order ${current.id}`;
    $('[data-rf-full]').textContent = F.vnd(max);
    $('[data-rf-range]').textContent = `From ${F.vnd(MIN)} to ${F.vnd(max)}`;
    $('[data-rf-how]').textContent = `The money goes back through ${GW[current.gateway].name} to the method you paid with.`;
    form.reset(); err('rf-amount', ''); err('rf-reason', '');
    syncDlg(); dlg.showModal(); $('input[name="rf-kind"]').focus();
  });
  $$('[data-rf-close]').forEach((b) => b.addEventListener('click', () => dlg.close()));
  dlg.addEventListener('close', () => opener?.focus());
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const bad = [checkAmount(), err('rf-reason', $('#rf-reason').value ? '' : 'Choose a reason.')].filter(Boolean);
    if (bad.length) { (amountEl.getAttribute('aria-invalid') ? amountEl : $('#rf-reason')).focus(); return; }
    const amount = asked();
    current.refunds = [...(current.refunds || []), { amount, reason: $('#rf-reason').value, note: $('#rf-note').value.trim(), status: amount >= ORD.TWO_APPROVALS_FROM ? 'awaiting_approval' : 'requested', approvals: 0, createdAt: Date.now() }];
    ORD.save(current); dlg.close(); render();
    const say = document.querySelector('.toast');
    if (say) { say.textContent = `Refund of ${F.vnd(amount)} requested for order ${current.id}`; say.classList.add('is-on'); setTimeout(() => say.classList.remove('is-on'), 2800); }
  });

  $('[data-reset]').addEventListener('click', () => { ORD.reset(); render(); });
  render();
})();
