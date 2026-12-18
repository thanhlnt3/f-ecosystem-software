/* Catalogue used by product.html and checkout.html.
 * Prices marked `sample: true` are placeholders for this preview: the developers have not set a price yet. */
window.VS_APPS = {
  thesisai: {
    id: 'thesisai', shots: ['assets/shots/thesisai-1.svg', 'assets/shots/thesisai-2.svg'], name: 'ThesisAI', dev: 'justAchillGuy8386', cat: 'Writing and research', catKey: 'write',
    icon: 'assets/thesisai.svg', block: 'b-sun', shape: 'circle',
    tagline: 'An AI assistant for thesis writers.',
    about: [
      'ThesisAI helps you plan, draft and check a thesis. Start from your topic, get a chapter outline, then work through each section with suggestions that cite the sources you upload.',
      'Your drafts stay in your VietSoft account. Nothing is used to train models.'
    ],
    features: ['Chapter outlines from a topic and a few notes', 'Citations from the PDFs you upload', 'Plagiarism-style overlap check before you submit', 'Export to Word and LaTeX'],
    platforms: ['web'], price: 149000, sample: true, trial: false,
    version: '1.3.0', size: 'Web app', updated: '2026-11-18', license: 'Proprietary', channel: 'Stable',
    perms: [['i-net', 'Internet', 'Sends your prompts to the ThesisAI service to generate text.'], ['i-folder', 'Files you pick', 'Reads the PDFs you choose to cite. It cannot browse your folders.']],
    changes: [['1.3.0', 'LaTeX export, faster outlines.'], ['1.2.0', 'Citations in APA 7 and IEEE.']]
  },
  mentor: {
    id: 'mentor', shots: ['assets/shots/mentor-1.svg', 'assets/shots/mentor-2.svg'], name: 'Mentor', dev: 'katD2707', cat: 'Learning', catKey: 'learn',
    icon: 'assets/mentor-256.png', block: 'b-violet', shape: 'square',
    tagline: 'Learning for students and teachers.',
    about: [
      'Mentor turns a syllabus into a study plan. Students get daily practice and explanations at their level; teachers see where the class is stuck and assign the next exercise in one click.',
      'Use it in the browser, or install the Windows app to study offline.'
    ],
    features: ['Study plans built from your syllabus', 'Practice that adapts to each student', 'Class dashboard for teachers', 'Works offline on Windows'],
    platforms: ['web', 'windows'], price: 199000, sample: true, trial: true,
    version: '0.2.4', size: '84 MB', updated: '2026-11-22', license: 'Proprietary', channel: 'Beta',
    perms: [['i-net', 'Internet', 'Syncs progress between the web and desktop apps.'], ['i-bell', 'Notifications', 'Reminds you when today’s practice is ready. You can turn this off.'], ['i-mic', 'Microphone, optional', 'Only for speaking practice, and only while you hold the record button.']],
    changes: [['0.2.4', 'Offline mode on Windows.'], ['0.2.0', 'Teacher dashboard.']]
  },
  binhai: {
    id: 'binhai', shots: ['assets/shots/binhai-1.svg'], name: 'BinhAI Office', dev: 'BinhAI', cat: 'AI agents', catKey: 'agent',
    mono: 'B', block: 'b-green', shape: 'ring',
    tagline: 'An AI room of 18 agents in a 3D office.',
    about: [
      'Walk into a 3D office where 18 AI agents each own a job: research, writing, slides, spreadsheets, email. Give the room a task and watch the agents hand work to each other.',
      'Runs in your browser. No sign-in needed to try it.'
    ],
    features: ['18 specialised agents that collaborate', 'See every hand-off in the 3D room', 'Export results as documents and slides', 'No sign-in to try'],
    platforms: ['web'], price: 0, sample: false, trial: false,
    version: '2.0.1', size: 'Web app', updated: '2026-11-10', license: 'Free', channel: 'Stable',
    perms: [['i-net', 'Internet', 'Runs the agents on BinhAI servers.']],
    changes: [['2.0.1', 'Smoother 3D room on laptops.'], ['2.0.0', 'Six new agents.']]
  },
  vpdf: {
    id: 'vpdf', shots: ['assets/shots/vpdf-1.svg'], name: 'VPdf', dev: 'Developer name', cat: 'Office', catKey: 'office',
    mono: 'PDF', block: 'b-pink', shape: 'tri',
    tagline: 'A PDF app for Windows desktops.',
    about: [
      'Open, annotate, merge and sign PDFs on Windows. Ask the built-in assistant to summarise a long document or find a clause.',
      'Everything runs on your machine except the assistant, which you can switch off.'
    ],
    features: ['Annotate, merge, split and sign', 'Summaries of long documents', 'Fill and save forms', 'Assistant can be switched off'],
    platforms: ['windows'], price: 99000, sample: true, trial: true,
    version: '1.0.0', size: '46 MB', updated: '2026-11-05', license: 'Proprietary', channel: 'Stable',
    perms: [['i-folder', 'Files you open', 'Opens and saves the PDFs you choose.'], ['i-net', 'Internet, optional', 'Only when you use the assistant.']],
    changes: [['1.0.0', 'First release.']]
  },
  kibi: {
    id: 'kibi', name: 'kibi', dev: 'Open source', cat: 'Developer tools', catKey: 'dev',
    icon: 'assets/kibi.svg', block: 'b-indigo', shape: 'square',
    tagline: 'A tiny text editor for the terminal.',
    about: ['kibi is a small, fast text editor that runs in your terminal, with syntax highlighting, search and UTF-8 support.', 'Free and open source.'],
    features: ['Starts instantly, tiny binary', 'Syntax highlighting', 'Incremental search', 'UTF-8 support'],
    platforms: ['windows', 'macos', 'linux'], price: 0, sample: false, trial: false, oss: true,
    version: '0.2.2', size: '1 MB', updated: '2026-10-02', license: 'MIT', channel: 'Stable',
    perms: [['i-folder', 'Files you open', 'Opens and saves the files you edit.']],
    changes: [['0.2.2', 'Packaged for VietSoft Launcher.']]
  },
  bottom: {
    id: 'bottom', name: 'bottom', dev: 'Open source', cat: 'Developer tools', catKey: 'dev',
    icon: 'assets/bottom.svg', block: 'b-green', shape: 'circle',
    tagline: 'A graphical system monitor for the terminal.',
    about: ['bottom shows CPU, memory, network, disk and process usage as live graphs in your terminal.', 'Free and open source.'],
    features: ['Live CPU, memory and network graphs', 'Search and kill processes', 'Disk and temperature widgets', 'Configurable layout'],
    platforms: ['windows', 'macos', 'linux'], price: 0, sample: false, trial: false, oss: true,
    version: '0.10.2', size: '4 MB', updated: '2026-09-20', license: 'MIT', channel: 'Stable',
    perms: [['i-info', 'System information', 'Reads CPU, memory and process data to draw the graphs.']],
    changes: [['0.10.2', 'Packaged for VietSoft Launcher.']]
  },
  notes: {
    id: 'notes', name: 'Notes', dev: 'VietSoft samples', cat: 'Office', catKey: 'office',
    icon: 'assets/f-notes.svg', block: 'b-sun', shape: 'ring',
    tagline: 'A sample notes app built with the VietSoft SDK.',
    about: ['A small notes app that shows how to build, sign and ship an app with the VietSoft SDK.', 'Read its source to start your own app.'],
    features: ['Plain-text notes', 'Sync through your VietSoft account', 'Full source in the SDK', 'Example f-app.toml'],
    platforms: ['web', 'windows', 'macos', 'linux'], price: 0, sample: false, trial: false, oss: true,
    version: '1.0.0', size: '3 MB', updated: '2026-11-01', license: 'MIT', channel: 'Stable',
    perms: [['i-net', 'Internet', 'Syncs notes to your account.']],
    changes: [['1.0.0', 'First release.']]
  },
  timer: {
    id: 'timer', name: 'Timer', dev: 'VietSoft samples', cat: 'Office', catKey: 'office',
    icon: 'assets/f-timer.svg', block: 'b-pink', shape: 'circle',
    tagline: 'A sample focus timer built with the VietSoft SDK.',
    about: ['A focus timer that shows notifications and offline use with the VietSoft SDK.', 'Read its source to start your own app.'],
    features: ['Focus and break timers', 'Desktop notifications', 'Works offline', 'Full source in the SDK'],
    platforms: ['windows', 'macos', 'linux'], price: 0, sample: false, trial: false, oss: true,
    version: '1.0.0', size: '2 MB', updated: '2026-11-01', license: 'MIT', channel: 'Stable',
    perms: [['i-bell', 'Notifications', 'Tells you when a timer ends.']],
    changes: [['1.0.0', 'First release.']]
  }
};

/* Card colours. Developers never pick one: the platform derives it from the uploaded icon
 * and snaps it to one of the five block colours, which all have a tested text colour
 * (see --on-* in styles.css). Icons without a clear colour fall back to a hash of the app ID,
 * so the same app always gets the same colour. Where cards sit side by side (hero bento),
 * `distinct` swaps repeats for unused colours for display only. */
window.VS_STYLE = (() => {
  const PALETTE = [['sun', 45], ['green', 140], ['indigo', 238], ['violet', 268], ['pink', 330]];
  const SHAPES = ['circle', 'square', 'ring', 'tri'];
  const hash = (s) => [...String(s)].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
  const byHash = (id) => PALETTE[hash(id) % PALETTE.length][0];
  const nearest = (hue) => PALETTE.reduce((best, [k, h]) => {
    const d = Math.min(Math.abs(hue - h), 360 - Math.abs(hue - h));
    return d < best[1] ? [k, d] : best;
  }, ['sun', 999])[0];
  /* dominant hue of an image: 24 hue bins over saturated, visible pixels, weighted by saturation */
  const fromImage = (img) => {
    try {
      const c = document.createElement('canvas'); c.width = c.height = 40;
      const x = c.getContext('2d', { willReadFrequently: true }); x.drawImage(img, 0, 0, 40, 40);
      const d = x.getImageData(0, 0, 40, 40).data; const bins = new Array(24).fill(0); let colourful = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (d[i + 3] < 128) continue;
        const r = d[i] / 255, g = d[i + 1] / 255, b = d[i + 2] / 255;
        const max = Math.max(r, g, b), min = Math.min(r, g, b), s = max ? (max - min) / max : 0;
        if (s < 0.35 || max < 0.25) continue;
        const dlt = max - min;
        let h = max === r ? ((g - b) / dlt) % 6 : max === g ? (b - r) / dlt + 2 : (r - g) / dlt + 4;
        h = (h * 60 + 360) % 360;
        bins[Math.floor(h / 15)] += s; colourful++;
      }
      if (colourful < 40) return null; /* mostly grey, black or white */
      const top = bins.indexOf(Math.max(...bins));
      return nearest(top * 15 + 7.5);
    } catch (e) { return null; }
  };
  return {
    PALETTE: PALETTE.map((p) => p[0]),
    fromImage,
    /* colour stored for an app at upload time, else the hash fallback */
    colour: (app) => app.colour || byHash(app.id),
    shape: (app) => app.shape || SHAPES[hash(app.id + ':shape') % SHAPES.length],
    block: (app) => app.block || 'b-' + (app.colour || byHash(app.id)),
    /* display-only: no two items in `colours` repeat while unused colours remain */
    distinct(colours) {
      const used = new Set(); const keys = PALETTE.map((p) => p[0]);
      const free = () => keys.find((k) => !used.has(k) && !colours.includes(k)) || keys.find((k) => !used.has(k));
      return colours.map((k) => { const out = used.has(k) ? (free() || k) : k; used.add(out); return out; });
    }
  };
})();

/* Card artwork, shared by every list of apps.
 * 1. The lead screenshot the developer uploaded fills the art area, with the icon on top.
 * 2. No screenshot yet: a colour block (colour from the icon, see VS_STYLE) with the icon centred.
 * Text never sits on the screenshot, so contrast does not depend on what developers upload. */
window.VS_ART = (a) => {
  const icon = a.icon ? `<img src="${a.icon}" alt="" width="72" height="72" loading="lazy">` : `<span class="card__mono" aria-hidden="true">${a.mono || a.name.slice(0, 2)}</span>`;
  if (a.shots && a.shots.length) {
    return { cls: 'card__art--shot', html: `<img class="card__shot" src="${a.shots[0]}" alt="" loading="lazy"><span class="card__icon">${icon}</span>` };
  }
  return { cls: VS_STYLE.block(a), html: `<span class="shape shape--${VS_STYLE.shape(a)}" aria-hidden="true"></span>${icon}` };
};

/* Payment gateways. VietSoft never takes card numbers: the buyer picks the method on the gateway's page. */
window.VS_GATEWAYS = {
  zalopay: { name: 'ZaloPay', methods: 'VietQR, an ATM card, the ZaloPay wallet or an international card' },
  vnpay: { name: 'VNPAY', methods: 'VNPAY QR, an ATM card or an international card' },
  momo: { name: 'MoMo', methods: 'the MoMo wallet' }
};

/* Orders, kept in this browser for the design preview (the real system keeps them server-side).
 * status: pending | paid | failed | cancelled
 * A pending order older than 15 minutes is shown as "checking with the gateway" (active query).
 * Refunds can be partial; from 10,000,000 VND they need two staff approvals.
 * Invoices are drafts until the e-invoice provider (MISA meInvoice) is connected. */
window.VS_ORDERS = (() => {
  const KEY = 'vs-orders';
  const TWO_APPROVALS_FROM = 10000000;
  const PENDING_CHECK_AFTER = 15 * 60 * 1000;
  const now = Date.now(), day = 864e5;
  const SAMPLES = [
    { id: 'VS-8K2Q7MD', appId: 'mentor', licence: 'team', seats: 60, amount: 11940000, gateway: 'vnpay', status: 'paid', createdAt: now - 9 * day, paidAt: now - 9 * day + 95e3, sample: true,
      invoice: { requested: true, company: 'Truong THPT Nguyen Du', taxCode: '0312345678', address: '12 Le Loi, District 1, Ho Chi Minh City', email: 'ketoan@nguyendu.edu.vn', status: 'draft' },
      refunds: [{ amount: 10149000, reason: 'Bought too many seats', note: 'We only need 9 seats.', status: 'awaiting_second', approvals: 1, createdAt: now - 2 * day }] },
    { id: 'VS-7FJ3P0A', appId: 'thesisai', licence: 'personal', seats: 1, amount: 149000, gateway: 'zalopay', status: 'paid', createdAt: now - 21 * day, paidAt: now - 21 * day + 40e3, sample: true,
      invoice: { requested: true, company: '', taxCode: '', address: '', email: 'lan@example.com', status: 'draft' }, refunds: [] },
    { id: 'VS-6TZ9W1C', appId: 'vpdf', licence: 'personal', seats: 1, amount: 99000, gateway: 'momo', status: 'failed', createdAt: now - 30 * day, sample: true,
      invoice: { requested: false }, refunds: [], failReason: 'The MoMo wallet did not have enough balance.' }
  ];
  const read = () => {
    try { const v = JSON.parse(localStorage.getItem(KEY) || 'null'); if (Array.isArray(v)) return v; } catch (e) {}
    return SAMPLES.map((o) => JSON.parse(JSON.stringify(o)));
  };
  const write = (list) => { try { localStorage.setItem(KEY, JSON.stringify(list)); } catch (e) {} };
  const api = {
    TWO_APPROVALS_FROM, PENDING_CHECK_AFTER,
    list: () => read().sort((a, b) => b.createdAt - a.createdAt),
    get: (id) => read().find((o) => o.id === id) || null,
    save(order) { const list = read().filter((o) => o.id !== order.id); list.push(order); write(list); return order; },
    newId: () => 'VS-' + (Date.now().toString(36) + Math.random().toString(36).slice(2, 4)).toUpperCase().slice(-7),
    /* what the buyer should see for an order */
    view(o) {
      if (o.status === 'pending') return Date.now() - o.createdAt >= PENDING_CHECK_AFTER ? 'checking' : 'pending';
      return o.status;
    },
    refunded: (o) => (o.refunds || []).filter((r) => r.status === 'refunded').reduce((s, r) => s + r.amount, 0),
    refundable: (o) => o.status === 'paid' ? o.amount - (o.refunds || []).filter((r) => r.status !== 'rejected').reduce((s, r) => s + r.amount, 0) : 0,
    /* an unfinished or paid order for the same app blocks a second payment */
    blocking(appId) { return api.list().find((o) => o.appId === appId && (o.status === 'pending' || (o.status === 'paid' && o.licence === 'personal' && api.refundable(o) > 0))) || null; },
    reset() { try { localStorage.removeItem(KEY); } catch (e) {} }
  };
  return api;
})();

window.VS_FMT = {
  vnd: (n) => n === 0 ? 'Free' : new Intl.NumberFormat('vi-VN').format(n) + ' ₫',
  platform: { web: ['i-web', 'Web'], windows: ['i-win', 'Windows'], macos: ['i-apple', 'macOS'], linux: ['i-linux', 'Linux'] }
};
