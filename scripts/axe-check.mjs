// Kiểm tra trợ năng bằng axe-core trên các trang HTML đã lưu (WCAG 2.x A/AA).
//
// Dùng cho E2E của hộp thoại "Nộp app" (thay đổi repo-linked-submission, task 3.2):
//
//   FECO_E2E=1 FECO_E2E_AXE_DIR=/tmp/axe cargo test -p feco-server --test e2e_repo_link
//   npm install --prefix /tmp/axe-tools axe-core puppeteer-core     # MPL-2.0, Apache-2.0; chỉ để kiểm thử
//   AXE_NODE_MODULES=/tmp/axe-tools node scripts/axe-check.mjs /tmp/axe
//
// Trình duyệt: Chrome hoặc Edge có sẵn trên máy (`BROWSER=<đường dẫn>` để chỉ định).
// Mã thoát khác 0 khi có vi phạm mức `critical`; các mức khác được in ra để xem.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const modules = process.env.AXE_NODE_MODULES;
const require = createRequire(
  modules ? path.join(path.resolve(modules), 'package.json') : import.meta.url,
);
const axeSource = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');
const puppeteer = require('puppeteer-core');

const dir = process.argv[2];
if (!dir) {
  console.error('cách dùng: node scripts/axe-check.mjs <thư mục HTML>');
  process.exit(2);
}

const candidates = [
  process.env.BROWSER,
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
  '/usr/bin/chromium-browser',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
].filter(Boolean);
const executablePath = candidates.find((p) => existsSync(p));
if (!executablePath) {
  console.error('không tìm thấy Chrome/Edge; đặt BROWSER=<đường dẫn>');
  process.exit(2);
}

const browser = await puppeteer.launch({ executablePath, headless: true });
let critical = 0;
try {
  for (const file of readdirSync(dir).filter((f) => f.endsWith('.html')).sort()) {
    const page = await browser.newPage();
    await page.goto(pathToFileURL(path.resolve(dir, file)).href, { waitUntil: 'load' });
    await page.addScriptTag({ content: axeSource });
    const result = await page.evaluate(() =>
      // eslint-disable-next-line no-undef
      axe.run(document, {
        runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
      }),
    );
    for (const v of result.violations) {
      console.log(`${file}: [${v.impact}] ${v.id}: ${v.help} (${v.nodes.length} chỗ)`);
      for (const n of v.nodes.slice(0, 5)) console.log(`    ${n.target.join(' ')}`);
      if (v.impact === 'critical') critical += 1;
    }
    console.log(`${file}: ${result.violations.length} vi phạm, ${result.passes.length} quy tắc đạt`);
    await page.close();
  }
} finally {
  await browser.close();
}
process.exit(critical > 0 ? 1 : 0);
