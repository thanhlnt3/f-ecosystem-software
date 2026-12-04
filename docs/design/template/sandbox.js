/* Sandbox stand-in for the gateway page. Each button applies what the gateway's signed callback
 * (or its silence) would do to the order, then returns to VietSoft's result page. */
(() => {
  const A = window.VS_APPS, F = window.VS_FMT, GW = window.VS_GATEWAYS, ORD = window.VS_ORDERS;
  const $ = (s, r = document) => r.querySelector(s);
  const o = ORD.get(new URLSearchParams(location.search).get('order'));
  if (!o || o.status !== 'pending') { location.replace(o ? `payment-result.html?order=${o.id}` : 'payments.html'); return; }
  const app = A[o.appId];
  const methods = {
    zalopay: ['VietQR', 'ATM card', 'ZaloPay wallet', 'International card'],
    vnpay: ['VNPAY QR', 'ATM card', 'International card'],
    momo: ['MoMo wallet']
  }[o.gateway];

  document.querySelectorAll('[data-gw]').forEach((e) => { e.textContent = GW[o.gateway].name; });
  $('[data-amount]').textContent = F.vnd(o.amount);
  $('[data-order]').textContent = o.id;
  $('[data-app]').textContent = `${app.name}, ${o.seats > 1 ? `team licence, ${o.seats} seats` : 'personal licence'}`;
  $('[data-methods]').innerHTML = methods.map((m, i) => `<label class="check"><input type="radio" name="m" value="${m}" ${i === 0 ? 'checked' : ''}><span>${m}</span></label>`).join('');

  const FAIL = { zalopay: 'The bank declined the payment.', vnpay: 'The card was declined by the issuing bank.', momo: 'The MoMo wallet did not have enough balance.' };
  document.querySelectorAll('[data-out]').forEach((b) => b.addEventListener('click', () => {
    const out = b.dataset.out;
    if (out === 'paid') Object.assign(o, { status: 'paid', paidAt: Date.now(), method: $('input[name="m"]:checked').value, callback: 'signature valid' });
    if (out === 'failed') Object.assign(o, { status: 'failed', failReason: FAIL[o.gateway], callback: 'signature valid' });
    if (out === 'cancelled') Object.assign(o, { status: 'cancelled', callback: 'signature valid' });
    if (out === 'timeout') o.createdAt = Date.now() - ORD.PENDING_CHECK_AFTER - 60e3; /* no callback yet */
    ORD.save(o);
    location.assign(`payment-result.html?order=${o.id}`);
  }));
})();
