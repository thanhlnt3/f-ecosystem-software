/* Trang chào "Bản sắc Việt" (openspec landing-bronze-chapters).
   1. Carousel ứng dụng nổi bật: tự chuyển mỗi 2 giây và chạy thành vòng; dừng khi rê chuột vào dải
      slide hoặc tiêu điểm ở trong carousel, khi ra khỏi màn hình hay tab ẩn; nút tạm dừng/trước/sau,
      phím mũi tên, hàng logo. Vòng tròn: dải slide được nhân thêm một bản phía trước và một bản phía
      sau; trượt sang bản sao xong thì nhảy tức thì về slide thật cùng vị trí.
   2. Mở đầu: tiêu đề gõ từng chữ, gõ xong các phần dưới của màn đầu mới hiện.
   3. Hiệu ứng khi cuộn tới từng chương.
   Cả hai tắt khi trình duyệt đặt prefers-reduced-motion: reduce; không có JS thì trang vẫn đọc và
   bấm được (dải slide cuộn tay, mọi chương hiện sẵn). */
(function () {
  'use strict';
  var reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // ---------- mở đầu: gõ tiêu đề, xong thì hiện các phần dưới ----------
  (function () {
    var html = document.documentElement;
    var h = document.getElementById('landing-title');
    if (!h || !html.classList.contains('lp-intro')) return;
    function done() { html.classList.add('lp-intro-done'); }
    // Trình đọc màn hình đọc nguyên câu; chữ giữ chỗ sẵn (visibility) nên bố cục không xô.
    h.setAttribute('aria-label', h.textContent.replace(/\s+/g, ' ').trim());
    var chars = [];
    (function wrap(node) {
      Array.prototype.slice.call(node.childNodes).forEach(function (n) {
        if (n.nodeType === 1) { n.setAttribute('aria-hidden', 'true'); wrap(n); return; }
        if (n.nodeType !== 3) return;
        var frag = document.createDocumentFragment();
        Array.from(n.textContent.normalize('NFC')).forEach(function (ch) {
          if (/\s/.test(ch)) { frag.appendChild(document.createTextNode(ch)); return; }
          var sp = document.createElement('span');
          sp.className = 'tw'; sp.setAttribute('aria-hidden', 'true'); sp.textContent = ch;
          frag.appendChild(sp); chars.push(sp);
        });
        n.parentNode.replaceChild(frag, n);
      });
    })(h);
    var caret = document.createElement('span');
    caret.className = 'tw-caret'; caret.setAttribute('aria-hidden', 'true');
    h.classList.add('is-typing');
    var i = 0;
    function tick() {
      if (i >= chars.length) {
        h.classList.add('is-typed');
        setTimeout(done, 250);
        setTimeout(function () { caret.remove(); }, 2600);
        return;
      }
      var c = chars[i++];
      c.classList.add('on');
      c.parentNode.insertBefore(caret, c.nextSibling);
      setTimeout(tick, /[,.。、]/.test(c.textContent) ? 280 : 55);
    }
    setTimeout(tick, 300);
  })();

  // ---------- carousel ----------
  (function () {
    var root = document.querySelector('.lp-carousel');
    if (!root) return;
    var track = root.querySelector('.lp-carousel__track');
    var real = Array.prototype.slice.call(track.querySelectorAll('.lp-slide'));
    var N = real.length;
    if (N < 2) return;
    real.forEach(function (s, i) { s.dataset.i = i; });
    function clone(s) {
      var c = s.cloneNode(true);
      c.setAttribute('aria-hidden', 'true');
      c.classList.add('is-clone');
      c.removeAttribute('role'); c.removeAttribute('aria-roledescription'); c.removeAttribute('aria-label');
      c.querySelectorAll('a, button').forEach(function (el) { el.tabIndex = -1; });
      return c;
    }
    real.slice().reverse().forEach(function (s) { track.insertBefore(clone(s), track.firstChild); });
    real.forEach(function (s) { track.appendChild(clone(s)); });
    var all = Array.prototype.slice.call(track.querySelectorAll('.lp-slide'));   // [bản sao | thật | bản sao]
    var thumbs = Array.prototype.slice.call(root.querySelectorAll('.lp-thumb'));
    var count = root.querySelector('.lp-carousel__count b');
    var pauseBtn = root.querySelector('[data-pause]');
    var INTERVAL = 2000, cur = 0, pos = N, timer = null, moving = false, settleT = null;
    var userPaused = false, hover = false, focus = false, visible = true;
    function x(k) { return all[k].offsetLeft - track.offsetLeft; }
    function jump(k) {   // tới vị trí k ngay, không hiệu ứng
      track.style.scrollBehavior = 'auto'; track.style.scrollSnapType = 'none';
      track.scrollLeft = x(k); pos = k;
      void track.offsetWidth;
      track.style.scrollBehavior = ''; track.style.scrollSnapType = '';
    }
    function mark(i) {
      cur = i;
      all.forEach(function (s) {
        var on = +s.dataset.i === i;
        s.classList.toggle('is-current', on);
        if (!s.classList.contains('is-clone')) s.querySelector('a').tabIndex = on ? 0 : -1;
      });
      thumbs.forEach(function (t, k) { t.setAttribute('aria-current', k === i ? 'true' : 'false'); });
      count.textContent = String(i + 1).padStart(2, '0');
    }
    function settle() {   // đang ở bản sao thì về slide thật tương ứng
      moving = false;
      if (pos < N || pos >= 2 * N) jump(N + ((pos - N) % N + N) % N);
    }
    function to(k) {   // trượt tới vị trí k trong dải đầy đủ
      if (moving) settle();
      k = Math.max(0, Math.min(all.length - 1, k));
      moving = true; pos = k;
      track.scrollTo({ left: x(k), behavior: reduce ? 'auto' : 'smooth' });
      mark(((k - N) % N + N) % N);
      clearTimeout(settleT); settleT = setTimeout(settle, reduce ? 0 : 900);
      restart();
    }
    function go(i) { to(N + i); }
    function step(d) { to(pos + d); }
    function running() { return !reduce && !userPaused && !hover && !focus && visible && !document.hidden; }
    function restart() {
      clearTimeout(timer);
      if (running()) timer = setTimeout(function () { step(1); }, INTERVAL);
    }
    root.querySelector('[data-prev]').addEventListener('click', function () { step(-1); });
    root.querySelector('[data-next]').addEventListener('click', function () { step(1); });
    thumbs.forEach(function (t) { t.addEventListener('click', function () { go(+t.dataset.go); }); });
    track.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowRight') { e.preventDefault(); step(1); }
      if (e.key === 'ArrowLeft') { e.preventDefault(); step(-1); }
    });
    function setPaused(p) {
      userPaused = p;
      root.classList.toggle('is-paused', p);
      pauseBtn.setAttribute('aria-label', p ? pauseBtn.dataset.labelPlay : pauseBtn.dataset.labelPause);
      restart();
    }
    pauseBtn.addEventListener('click', function () { setPaused(!userPaused); });
    track.addEventListener('mouseenter', function () { hover = true; restart(); });
    track.addEventListener('mouseleave', function () { hover = false; restart(); });
    root.addEventListener('focusin', function () { focus = true; restart(); });
    root.addEventListener('focusout', function (e) { if (!root.contains(e.relatedTarget)) { focus = false; restart(); } });
    document.addEventListener('visibilitychange', restart);
    if ('IntersectionObserver' in window) {
      new IntersectionObserver(function (es) { visible = es[0].isIntersecting; restart(); }, { threshold: 0.3 }).observe(root);
    }
    // Vuốt hoặc cuộn tay: dừng ở đâu thì slide gần mép trái nhất là slide hiện tại; quá hai đầu thì vòng lại.
    var t2;
    track.addEventListener('scrollend', function () { if (moving) { clearTimeout(settleT); settle(); } });
    track.addEventListener('scroll', function () {
      if (moving) return;
      clearTimeout(t2);
      t2 = setTimeout(function () {
        var best = 0, d = Infinity;
        all.forEach(function (s, k) { var dx = Math.abs(x(k) - track.scrollLeft); if (dx < d) { d = dx; best = k; } });
        pos = best; mark(((best - N) % N + N) % N); settle(); restart();
      }, 140);
    }, { passive: true });
    // Bấm vào slide đang ló ra thì chuyển tới nó thay vì mở trang app.
    all.forEach(function (s, k) {
      s.addEventListener('click', function (e) { if (+s.dataset.i !== cur) { e.preventDefault(); to(k); } });
    });
    root.classList.add('is-ready');
    if (reduce) setPaused(true);
    jump(N); mark(0); restart();
    addEventListener('resize', function () { jump(pos); });
  })();

  // ---------- hiệu ứng khi cuộn tới chương ----------
  (function () {
    if (reduce || !('IntersectionObserver' in window)) return;
    var secs = Array.prototype.slice.call(document.querySelectorAll('.lp-chapter, .lp-dev'));
    if (!secs.length) return;
    document.documentElement.classList.add('lp-reveal');
    function tag(sec, sel, kind, start) {
      Array.prototype.forEach.call(sec.querySelectorAll(sel), function (el, i) {
        el.setAttribute('data-reveal', kind || '');
        el.style.setProperty('--d', (start || 0) + i);
      });
    }
    secs.forEach(function (sec) {
      tag(sec, '.lp-chapter__no', '', 0);
      tag(sec, 'h2', '', 1);
      tag(sec, '.lp-chapter__lede, .lp-chapter__titles--row > .btn, .lp-order__fig, .lp-order .btn', '', 2);
      tag(sec, '.lp-points li, .lp-eco li, .lp-order li', '', 3);
      tag(sec, '.lp-steps li', 'big', 2);
      tag(sec, '.lp-carousel', 'right', 3);
      tag(sec, '.lp-dev h2 ~ *, .lp-dev .code', '', 2);
    });
    // Số chương "01" đếm từ 00, "30%" đếm từ 0.
    function countUp(el) {
      var m = el.textContent.match(/^(\d+)(.*)$/);
      if (!m) return;
      var to = +m[1], pad = m[1].length, rest = m[2], t0 = null;
      el.setAttribute('aria-label', el.textContent);
      function f(t) {
        if (t0 === null) t0 = t;
        var k = Math.min(1, (t - t0) / 700);
        el.textContent = String(Math.round(to * (1 - Math.pow(1 - k, 3)))).padStart(pad, '0') + rest;
        if (k < 1) requestAnimationFrame(f);
      }
      el.textContent = '0'.repeat(pad) + rest;
      requestAnimationFrame(f);
    }
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) {
        if (!e.isIntersecting) return;
        e.target.classList.add('is-in');
        io.unobserve(e.target);
        e.target.querySelectorAll('.lp-chapter__no b, .lp-order__fig b').forEach(countUp);
      });
    }, { threshold: 0.12, rootMargin: '0px 0px -8% 0px' });
    secs.concat(Array.prototype.slice.call(document.querySelectorAll('.lp-rim'))).forEach(function (el) { io.observe(el); });
  })();
})();
