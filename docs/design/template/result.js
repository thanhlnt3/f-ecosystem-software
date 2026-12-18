/* Result page after the gateway sends the buyer back. Shows one of five states:
 * paid, pending (waiting for the callback), checking (over 15 min: VietSoft queries the gateway),
 * failed, cancelled. A design-only switcher previews each state without changing the order. */
(() => {
  const A = window.VS_APPS, F = window.VS_FMT, GW = window.VS_GATEWAYS, ORD = window.VS_ORDERS;
  const $ = (s, r = document) => r.querySelector(s);
  const qs = new URLSearchParams(location.search);
  const o = ORD.get(qs.get('order')) || ORD.list()[0];
  if (!o) { location.replace('payments.html'); return; }
  const app = A[o.appId];
  const gw = o.gateway ? GW[o.gateway].name : 'VietSoft';
  const ico = (n) => `<svg width="34" height="34" aria-hidden="true"><use href="#${n}"/></svg>`;
  const date = (t) => new Date(t).toLocaleString('en-GB', { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });

  $('[data-order-id]').textContent = o.id;
  const preview = qs.get('state');
  const state = ['paid', 'pending', 'checking', 'failed', 'cancelled'].includes(preview) ? preview : ORD.view(o);
  document.querySelectorAll('[data-state]').forEach((a) => {
    a.href = `payment-result.html?order=${o.id}&state=${a.dataset.state}`;
    a.setAttribute('aria-current', String(a.dataset.state === state));
  });
  const retry = `checkout.html?app=${app.id}`;
  const invoice = !o.invoice || !o.invoice.requested ? 'Not requested'
    : o.invoice.status === 'issued' ? 'Issued' : 'Draft, issued once our e-invoice provider is connected';

  const S = {
    paid: { cls: 'ok', icon: ico('i-check'), title: o.amount ? 'Payment received' : `${app.name} is on your account`,
      text: `${app.name} is on your account. Open VietSoft Launcher on any device to install it.`,
      actions: `<a class="btn btn--cta btn--lg" href="index.html#launcher">${ico('i-download').replace(/34/g, '18')}Install with the launcher</a><a class="btn btn--soft btn--lg" href="payments.html">Payment history</a>` },
    pending: { cls: 'wait', icon: '<span class="spin"></span>', title: `Waiting for ${gw} to confirm`,
      text: `This usually takes under a minute, and this page updates by itself. Please don’t pay again: you will never be charged twice for this order.`,
      actions: `<button class="btn btn--indigo btn--lg" type="button" data-check>Check now</button><a class="btn btn--soft btn--lg" href="payments.html">Payment history</a>` },
    checking: { cls: 'wait', icon: ico('i-clock'), title: `Still waiting, so we’re asking ${gw} directly`,
      text: `${gw} hasn’t confirmed for more than 15 minutes. VietSoft is checking with ${gw} itself. If money left your account, the order completes on its own; if not, nothing is charged. Please don’t pay again.`,
      actions: `<button class="btn btn--indigo btn--lg" type="button" data-check>Check now</button><a class="btn btn--soft btn--lg" href="payments.html">Payment history</a>` },
    failed: { cls: 'bad', icon: ico('i-x'), title: 'The payment didn’t go through',
      text: `${o.failReason || `${gw} declined the payment.`} No money was taken. You can try again, or choose another way to pay.`,
      actions: `<a class="btn btn--cta btn--lg" href="${retry}">Try again</a><a class="btn btn--soft btn--lg" href="product.html?app=${app.id}">Back to ${app.name}</a>` },
    cancelled: { cls: 'muted', icon: ico('i-undo'), title: 'You cancelled the payment',
      text: 'Nothing was charged. Your order is closed, so you can start a new one any time.',
      actions: `<a class="btn btn--cta btn--lg" href="${retry}">Try again</a><a class="btn btn--soft btn--lg" href="product.html?app=${app.id}">Back to ${app.name}</a>` }
  }[state];

  $('[data-res-ico]').className = `res__ico res__ico--${S.cls}`;
  $('[data-res-ico]').innerHTML = S.icon;
  $('[data-res-title]').textContent = S.title;
  $('[data-res-text]').textContent = S.text;
  $('[data-res-actions]').innerHTML = S.actions;
  const rows = [
    ['Order', `<span class="pay-id">${o.id}</span>`],
    ['App', `${app.name}, ${o.seats > 1 ? `team licence, ${o.seats} seats` : o.trial ? 'free trial' : 'personal licence'}`],
    ['Amount', F.vnd(o.amount)],
    ...(o.gateway ? [['Paid with', gw + (o.method ? `, ${o.method}` : '')]] : []),
    ['Started', date(o.createdAt)],
    ...(state === 'paid' && o.paidAt ? [['Paid', date(o.paidAt)]] : []),
    ...(o.amount ? [['Invoice', invoice]] : [])
  ];
  $('[data-res-dl]').innerHTML = rows.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join('');

  const pay = $('[data-step-pay]'), inst = $('[data-step-install]');
  if (state === 'paid') { pay.classList.add('is-done'); inst.setAttribute('aria-current', 'step'); }
  else pay.setAttribute('aria-current', 'step');

  /* "Check now" stands for the active query to the gateway; in the sandbox it confirms the payment */
  $('[data-check]')?.addEventListener('click', (e) => {
    const b = e.currentTarget; b.disabled = true; b.textContent = `Asking ${gw}`;
    setTimeout(() => {
      if (!preview) { Object.assign(o, { status: 'paid', paidAt: Date.now(), callback: 'confirmed by query' }); ORD.save(o); }
      location.replace(`payment-result.html?order=${o.id}${preview ? '&state=paid' : ''}`);
    }, 900);
  });
  $('[data-res]').focus();
})();
