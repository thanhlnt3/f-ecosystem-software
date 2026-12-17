(() => {
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const qs = new URLSearchParams(location.search);
  /* only same-site pages, never an external URL */
  const rawNext = qs.get('next') || '';
  const next = /^[a-z]+\.html(\?[\w=&%.-]*)?(#[\w-]*)?$/i.test(rawNext) ? rawNext : 'index.html';

  const getUser = () => { try { return JSON.parse(localStorage.getItem('vs-user') || 'null'); } catch (e) { return null; } };
  const setUser = (u) => { try { u ? localStorage.setItem('vs-user', JSON.stringify(u)) : localStorage.removeItem('vs-user'); } catch (e) {} };

  /* signed-in view */
  const showAccount = (u) => {
    $('[data-account]').hidden = !u; $('[data-auth]').hidden = !!u;
    if (u) { $('[data-acc-name]').textContent = u.name; $('[data-acc-email]').textContent = u.email; $('[data-continue]').href = next; }
  };
  showAccount(getUser());
  $('[data-signout]').addEventListener('click', () => { setUser(null); location.replace('login.html'); });

  /* tabs (arrow keys move between them) */
  const tabs = $$('[role="tab"]');
  const copy = { 'tab-in': ['Welcome back', 'Sign in to open your apps on any device.'], 'tab-up': ['Create your account', 'Free. Buy, install and sell AI apps with one account.'] };
  const select = (t, focus) => {
    tabs.forEach((x) => {
      const on = x === t;
      x.setAttribute('aria-selected', String(on)); x.tabIndex = on ? 0 : -1;
      document.getElementById(x.getAttribute('aria-controls')).hidden = !on;
    });
    $('[data-auth-title]').textContent = copy[t.id][0]; $('[data-auth-sub]').textContent = copy[t.id][1];
    if (focus) t.focus();
    history.replaceState(null, '', t.id === 'tab-up' ? '#register' : location.pathname + location.search);
  };
  tabs.forEach((t, i) => {
    t.addEventListener('click', () => select(t));
    t.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') { e.preventDefault(); select(tabs[(i + (e.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length], true); }
    });
  });
  if (location.hash === '#register') select(tabs[1]);

  /* show / hide password (paste and password managers stay allowed) */
  $$('[data-reveal-pass]').forEach((b) => b.addEventListener('click', () => {
    const inp = b.previousElementSibling; const show = inp.type === 'password';
    inp.type = show ? 'text' : 'password';
    b.setAttribute('aria-pressed', String(show)); b.setAttribute('aria-label', show ? 'Hide password' : 'Show password');
    b.querySelector('use').setAttribute('href', `#${show ? 'i-eye-off' : 'i-eye'}`);
  }));

  /* password strength */
  const pass = $('#up-pass');
  const meter = $('[data-strength]'); const meterText = $('[data-strength-text]');
  pass.addEventListener('input', () => {
    const v = pass.value;
    let s = 0;
    if (v.length >= 8) s++;
    if (v.length >= 12) s++;
    if (/[a-z]/.test(v) && /[A-Z0-9]/.test(v)) s++;
    if (v.length >= 16 || /[^\w\s]/.test(v) && v.length >= 10) s++;
    meter.dataset.s = v ? Math.max(1, s) : '';
    meterText.textContent = !v ? 'At least 8 characters. A longer phrase is stronger than symbols.' : ['Too short: at least 8 characters.', 'Too short: at least 8 characters.', 'Fair. A few more characters make it stronger.', 'Good password.', 'Strong password.'][s];
  });

  /* validation */
  const emailOk = (el) => el.value && el.checkValidity();
  const rules = {
    'in-email': (el) => !el.value ? 'Enter your email.' : !emailOk(el) ? 'That address looks incomplete. Write it as name@example.com.' : '',
    'in-pass': (el) => el.value ? '' : 'Enter your password.',
    'up-name': (el) => el.value.trim().length > 1 ? '' : 'Enter your name, so developers know who bought their app.',
    'up-email': (el) => !el.value ? 'Enter your email.' : !emailOk(el) ? 'That address looks incomplete. Write it as name@example.com.' : '',
    'up-pass': (el) => el.value.length >= 8 ? '' : 'Use at least 8 characters.',
    'up-terms': (el) => el.checked ? '' : 'Tick the box to accept the terms.'
  };
  const check = (id) => {
    const el = document.getElementById(id); const msg = rules[id](el);
    $('#' + id + '-err').textContent = msg;
    if (msg) el.setAttribute('aria-invalid', 'true'); else el.removeAttribute('aria-invalid');
    return msg;
  };
  Object.keys(rules).forEach((id) => {
    const el = document.getElementById(id);
    el.addEventListener('blur', () => { if (el.value && el.type !== 'checkbox') check(id); });
    el.addEventListener(el.type === 'checkbox' ? 'change' : 'input', () => { if (el.hasAttribute('aria-invalid')) check(id); });
  });

  const busy = (form, on, label) => {
    const b = form.querySelector('button[type="submit"]');
    b.toggleAttribute('disabled', on); on ? b.setAttribute('aria-busy', 'true') : b.removeAttribute('aria-busy');
    if (label) b.lastElementChild.textContent = label;
  };
  const say = (form, text, ok) => { const m = form.querySelector('[data-msg]'); m.textContent = text; m.className = 'form-msg ' + (ok ? 'is-ok' : 'is-err'); };

  $$('[data-form]').forEach((form) => form.addEventListener('submit', (e) => {
    e.preventDefault();
    const ids = Object.keys(rules).filter((id) => form.contains(document.getElementById(id)));
    const bad = ids.filter((id) => check(id));
    if (bad.length) { say(form, bad.length > 1 ? `${bad.length} fields need attention.` : 'One field needs attention.', false); document.getElementById(bad[0]).focus(); return; }
    const isUp = form.dataset.form === 'up';
    const email = form.elements.email.value.trim();
    const name = isUp ? form.elements.name.value.trim() : email.split('@')[0];
    busy(form, true, isUp ? 'Creating account' : 'Signing in');
    say(form, '', true);
    setTimeout(() => {
      setUser({ name, email, role: isUp ? form.elements.role.value : 'buyer' });
      busy(form, false, isUp ? 'Create account' : 'Sign in');
      say(form, isUp ? `Account created. Taking you on, ${name}.` : 'Signed in. Taking you back.', true);
      setTimeout(() => location.assign(next), reduced ? 200 : 800);
    }, reduced ? 300 : 900);
  }));

  const inForm = $('[data-form="in"]');
  $('[data-forgot]').addEventListener('click', () => {
    const el = $('#in-email');
    if (check('in-email')) { el.focus(); return; }
    say(inForm, `If ${el.value} has an account, a reset link is on its way. (Preview: nothing was sent.)`, true);
  });
  $('[data-magic]').addEventListener('click', () => {
    const el = $('#in-email');
    if (check('in-email')) { el.focus(); return; }
    say(inForm, `Check ${el.value} for a sign-in link. (Preview: nothing was sent.)`, true);
  });
})();
