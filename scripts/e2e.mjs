// Uji ujung-ke-ujung dengan fixture sintetis: mock Luna, backend, server dev Vite dari repo ini,
// lalu pemeriksaan HTTP, chat Sales, DOM kantor satu ruang, dan tes kontrak.
//
//   npm run e2e                                              → backend lokal (server/) + mock Luna, port bebas
//   E2E_BACKEND=rust GRUN_CORE_DIR=~/src/grun-ai-office npm run e2e   → opsional: backend Rust dari checkout repo inti
//
// Backend dijalankan dari direktori kerja sementara tanpa .env, tanpa kunci Luna, dengan kode akses acak.
// Tidak ada kredensial, Drive, atau data bisnis yang dibaca.
// CHROME (opsional) menunjuk ke Chrome/Chromium untuk uji DOM headless; tanpa itu uji DOM dilewati.
import assert from 'node:assert/strict';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { randomBytes } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { AGENTS, DIVISIONS } from '../shared/roster.js';
import { createMockLuna, MOCK_REPLY } from '../server/mock-luna.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(root, '.e2e');
const mode = process.env.E2E_BACKEND || 'local';
if (!['local', 'rust'].includes(mode)) {
  console.error('E2E_BACKEND harus "local" (bawaan) atau "rust".');
  process.exit(2);
}
let core = null;
if (mode === 'rust') {
  core = process.env.GRUN_CORE_DIR && path.resolve(process.env.GRUN_CORE_DIR.replace(/^~(?=\/)/, os.homedir()));
  if (!core || !existsSync(path.join(core, 'backend/Cargo.toml'))) {
    console.error('E2E_BACKEND=rust: isi GRUN_CORE_DIR dengan checkout geestg/grun-ai-office (berisi backend/Cargo.toml).');
    process.exit(2);
  }
}
const opsFixture = path.join(root, 'test/fixtures/operations-lengkap.json');
const AGENT_COUNT = AGENTS.length;
const children = [];
const results = [];
const step = async (name, fn) => {
  try {
    const note = await fn();
    results.push({ name, status: note?.skipped ? 'dilewati' : 'lulus', note: note?.skipped || note || '' });
    console.log(`${note?.skipped ? '﹣' : '✔'} ${name}${note ? ` — ${note.skipped || note}` : ''}`);
  } catch (error) {
    results.push({ name, status: 'gagal', note: error.message });
    console.log(`✖ ${name} — ${error.message}`);
  }
};

const git = (dir, ...args) => execFileSync('git', ['-C', dir, ...args], { encoding: 'utf8' }).trim();
const freePort = async () => {
  const server = http.createServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
};
const waitFor = async (url, label) => {
  for (let i = 0; i < 200; i++) {
    if (await fetch(url).then((r) => r.ok, () => false)) return;
    await sleep(100);
  }
  throw new Error(`${label} tidak siap di ${url}`);
};
function run(cmd, args, options) {
  const child = spawn(cmd, args, { stdio: ['ignore', 'ignore', 'pipe'], ...options });
  child.stderrText = '';
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (chunk) => { child.stderrText = (child.stderrText + chunk).slice(-4000); });
  children.push(child);
  return child;
}
async function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const closed = new Promise((resolve) => child.once('close', resolve));
  child.kill();
  await closed;
}

// ---------- mock Luna (loopback) ----------
const mock = createMockLuna();

async function startBackend(binary, { accessCode, vitePort }) {
  const port = await freePort();
  const work = await mkdtemp(path.join(os.tmpdir(), 'grun-visual-e2e-'));
  const origins = `http://127.0.0.1:${vitePort},http://localhost:${vitePort}`;
  const env = mode === 'rust' ? {
    PATH: process.env.PATH,
    HOME: work,
    PORT: String(port),
    TASK_DATA_DIR: path.join(work, 'tasks'),
    ACCESS_CODE: accessCode,
    ALLOWED_ORIGINS: origins,
    GRUN_HERMES_FIXTURE: '1',
    GRUN_HERMES_OPERATIONS_FIXTURE_FILE: opsFixture,
    GRUN_HERMES_SALES_TOKEN: 'sales-' + randomBytes(24).toString('hex'),
    GRUN_HERMES_OPERATIONS_TOKEN: 'ops-' + randomBytes(24).toString('hex'),
    GRUN_RUST_OPENAI_MOCK_URL: `${mockUrl}/chat/completions`,
  } : {
    PATH: process.env.PATH,
    HOME: work,
    GRUN_NO_DOTENV: '1',
    PORT: String(port),
    ACCESS_CODE: accessCode,
    ALLOWED_ORIGINS: origins,
    OPS_FIXTURE: 'operations-lengkap',
    LUNA_BASE_URL: mockUrl,
    RATE_PER_MINUTE: '120',
  };
  const [cmd, args] = mode === 'rust' ? [binary, []] : [process.execPath, [path.join(root, 'server/index.mjs')]];
  const child = run(cmd, args, { cwd: work, env });
  child.work = work;
  child.url = `http://127.0.0.1:${port}`;
  await waitFor(`${child.url}/api/config`, mode === 'rust' ? 'Backend Rust' : 'Backend lokal');
  return child;
}

async function startVite(port, backendUrl) {
  const child = run(path.join(root, 'node_modules/.bin/vite'), ['--port', String(port), '--strictPort'], {
    cwd: root, env: { ...process.env, GRUN_BACKEND_URL: backendUrl },
  });
  child.url = `http://127.0.0.1:${port}`;
  await waitFor(child.url, 'Vite');
  return child;
}

async function chat(base, agentId, code) {
  const response = await fetch(`${base}/api/chat`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Origin: base, 'x-access-code': code },
    body: JSON.stringify({ agentId, messages: [{ role: 'user', content: 'Ringkas laporan demo Sales.' }] }),
  });
  assert.equal(response.status, 200, `chat ${agentId} HTTP ${response.status}`);
  const events = (await response.text()).split('\n\n').filter((line) => line.startsWith('data:'))
    .map((line) => JSON.parse(line.slice(5)));
  const text = events.map((event) => event.t || '').join('');
  assert.ok(!events.some((event) => event.error), `chat ${agentId}: ${events.find((e) => e.error)?.error}`);
  assert.ok(events.some((event) => event.done), `chat ${agentId} tidak selesai`);
  assert.match(text, new RegExp(MOCK_REPLY.replace('.', '\\.')));
}

// ---------- Chrome headless ----------
function findChrome() {
  const candidates = [process.env.CHROME, 'google-chrome', 'chromium', 'chromium-browser',
    '/mnt/c/Program Files/Google/Chrome/Application/chrome.exe'].filter(Boolean);
  return candidates.find((c) => c.includes('/') ? existsSync(c) : spawnSync('which', [c]).status === 0);
}
const windowsPath = (p) => execFileSync('wslpath', ['-w', p], { encoding: 'utf8' }).trim();
function chrome(bin, url, extra = []) {
  const isWin = bin.endsWith('.exe');
  const profile = isWin ? 'C:\\Windows\\Temp\\grun-visual-e2e' : path.join(os.tmpdir(), 'grun-visual-e2e-chrome');
  const result = spawnSync(bin, ['--headless=new', '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
    '--window-size=1440,900', '--virtual-time-budget=8000', `--user-data-dir=${profile}`, ...extra, url],
  { encoding: 'utf8', timeout: 90_000, maxBuffer: 16 * 1024 * 1024, cwd: isWin ? '/mnt/c' : undefined });
  if (result.status !== 0 && !result.stdout) throw new Error(`Chrome gagal: ${result.stderr?.slice(-300)}`);
  return result.stdout;
}
const textOf = (html, id) => {
  const m = new RegExp(`id="${id}"[^>]*>([\\s\\S]*?)</`).exec(html);
  return m ? m[1].replace(/<[^>]+>/g, '').replace(/&amp;/g, '&').trim() : null;
};
const bodyAttr = (html, attr) => new RegExp(`<body[^>]*${attr}="([^"]*)"`).exec(html)?.[1];

// ---------- langkah interaktif (klik, keyboard, ketik) lewat CDP ----------
// Di WSL, Chrome Windows dikendalikan oleh scripts/cdp-runner.ps1 di Windows; port debug hanya di 127.0.0.1 Windows.
const powershell = '/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe';
const canInteract = (bin) => bin?.endsWith('.exe') && existsSync(powershell);
let runCount = 0;
async function interact(steps) {
  runCount += 1;
  const stepsFile = path.join(out, `cdp-steps-${runCount}.json`);
  const outFile = path.join(out, `cdp-result-${runCount}.json`);
  await writeFile(stepsFile, JSON.stringify(steps));
  // Async: mock Luna berjalan di proses ini dan harus tetap melayani backend selama runner bekerja.
  const runner = spawn(powershell, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
    windowsPath(path.join(root, 'scripts/cdp-runner.ps1')), '-Steps', windowsPath(stepsFile), '-Out', windowsPath(outFile)],
  { cwd: '/mnt/c', stdio: ['ignore', 'pipe', 'pipe'] });
  let log = '';
  runner.stdout.on('data', (chunk) => { log = (log + chunk).slice(-2000); });
  runner.stderr.on('data', (chunk) => { log = (log + chunk).slice(-2000); });
  const timer = setTimeout(() => runner.kill(), 420_000);
  await new Promise((resolve) => runner.once('close', resolve));
  clearTimeout(timer);
  if (!existsSync(outFile)) throw new Error(`runner CDP tidak menulis hasil: ${log.slice(-400)}`);
  const results = JSON.parse((await readFile(outFile, 'utf8')).replace(/^\uFEFF/, ''));
  const broken = results.find((r) => r.error);
  if (broken) throw new Error(`langkah ${broken.step} (${JSON.stringify(steps[broken.step - 1] ?? {}).slice(0, 80)}): ${broken.error}`);
  // Hasil per langkah; langkah dengan "as" juga tersedia lewat namanya.
  const values = results.map((r) => r.value);
  values.named = Object.fromEntries(steps.map((st, i) => [st.as, values[i]]).filter(([name]) => name));
  return values;
}
const center = (selector) => `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`;
// Tunggu sampai elemen benar-benar menerima klik di titik tengahnya (tidak tertutup overlay atau animasi).
const hittable = (selector) => `(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; const r = el.getBoundingClientRect(); if (!r.width) return false; const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return Boolean(hit && (hit === el || el.contains(hit))); })()`;
const clickOn = (selector) => [{ waitFor: hittable(selector) }, { clickAt: center(selector) }];
const $text = (id) => `document.getElementById(${JSON.stringify(id)}).textContent.trim()`;

// ---------- jalankan ----------
await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });
const info = {
  visual: { sha: git(root, 'rev-parse', 'HEAD'), dirty: git(root, 'status', '--porcelain') !== '' },
  backend: mode === 'rust'
    ? { mode, dir: core, sha: git(core, 'rev-parse', 'HEAD'), dirty: git(core, 'status', '--porcelain', '--untracked-files=no') !== '' }
    : { mode, server: 'server/ (Node)', contract: '220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a', luna: 'mock lokal' },
  node: process.version,
};
console.log(`Visual ${info.visual.sha}${info.visual.dirty ? ' (ada perubahan lokal)' : ''}`);
console.log(mode === 'rust'
  ? `Backend Rust ${info.backend.sha}${info.backend.dirty ? ' (ada perubahan lokal)' : ''} dari ${core}`
  : `Backend lokal server/ (kontrak 220b58e), mock Luna, Node ${process.version}`);
let mockUrl = '';

try {
  let binary = null;
  if (mode === 'rust') {
    const build = spawnSync('cargo', ['build', '--locked', '--manifest-path', path.join(core, 'backend/Cargo.toml')],
      { stdio: ['ignore', 'ignore', 'pipe'], encoding: 'utf8', env: { ...process.env, CARGO_TARGET_DIR: path.join(core, 'backend/target') } });
    if (build.status !== 0) throw new Error(`cargo build gagal:\n${build.stderr.slice(-2000)}`);
    binary = path.join(core, 'backend/target/debug', process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');
  }
  mockUrl = await mock.listen();
  const code = randomBytes(12).toString('hex');
  const vitePort = await freePort();

  // Tahap 1: backend dengan kode akses, untuk HTTP lewat proxy Vite, chat, dan tes kontrak.
  let backend = await startBackend(binary, { accessCode: code, vitePort });
  let vite = await startVite(vitePort, backend.url);
  const fixture = async (name) => JSON.parse(await readFile(path.join(root, `test/fixtures/${name}.json`), 'utf8'));

  await step('Proxy Vite meneruskan laporan Sales & Marketing dan Operations & Performance', async () => {
    const get = (room, headers) => fetch(`${vite.url}/api/office/rooms/${room}/report`, { headers });
    const sales = await get('sales-marketing', { 'x-access-code': code });
    assert.equal(sales.status, 200, `HTTP ${sales.status}: endpoint laporan kantor belum ada di backend ini?`);
    assert.deepEqual(await sales.json(), await fixture('sales-marketing'));
    assert.deepEqual(await (await get('operations-performance', { 'x-access-code': code })).json(), await fixture('operations-lengkap'));
    assert.equal((await get('sales-marketing', {})).status, 401);
  });
  await step('Chat Sales: Koordinator dan Social Media menjawab lewat proxy (mock Luna)', async () => {
    await chat(vite.url, 'coordinator', code);
    await chat(vite.url, 'social-media', code);
  });
  await step('Gerbang kode akses di browser: kode dimasukkan, laporan Sales terbaca', async () => {
    const bin = findChrome();
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const v = (await interact([
      { nav: `${vite.url}/` },
      { as: 'gate', waitFor: `!document.getElementById('gate').hidden`, timeout: 20000 },
      { as: 'before', eval: $text('report-title') },
      ...clickOn('#gate-input'),
      { type: code },
      { key: 'Enter' },
      { as: 'opened', waitFor: `document.getElementById('gate').hidden && ${$text('report-title')} === 'Laporan demo Sales & Marketing'`, timeout: 20000 },
      { as: 'state', eval: `({ gate: document.getElementById('gate').hidden, error: ${$text('gate-error')}, title: ${$text('report-title')} })` },
    ])).named;
    assert.equal(v.gate, true, 'gerbang kode tidak muncul');
    assert.match(v.before, /kode akses/i, 'laporan seharusnya tertahan sebelum kode dimasukkan');
    assert.equal(v.opened, true, `setelah kode benar, gerbang tertutup dan laporan Sales tampil: ${JSON.stringify(v.state)}`);
  });
  await step('Tes frontend dan kontrak terhadap backend ini', async () => {
    // Async: mock Luna berjalan di proses ini dan harus tetap melayani backend selama tes berjalan.
    const child = spawn(process.execPath, ['--test', 'test/*.test.js'], {
      cwd: root, stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, GRUN_BACKEND_URL: backend.url, GRUN_OFFICE_ACCESS_CODE: code, GRUN_OPS_FIXTURE: 'operations-lengkap' },
    });
    const test = { stdout: '' };
    child.stdout.setEncoding('utf8').on('data', (chunk) => { test.stdout += chunk; });
    child.stderr.resume();
    test.status = await new Promise((resolve) => child.once('close', resolve));
    const summary = (key) => Number(new RegExp(`ℹ ${key} (\\d+)`).exec(test.stdout)?.[1] ?? NaN);
    assert.equal(test.status, 0, test.stdout.split('\n').filter((l) => l.includes('✖') || l.includes('Error')).slice(0, 6).join(' | '));
    return `${summary('pass')} lulus, ${summary('skipped')} dilewati`;
  });
  await stop(vite);
  await stop(backend);

  // Tahap 2: backend tanpa kode akses supaya halaman headless tidak berhenti di gerbang kode.
  const bin = findChrome();
  backend = await startBackend(binary, { accessCode: '', vitePort });
  vite = await startVite(vitePort, backend.url);
  // Satu kali ulang bila halaman belum selesai dimuat (misalnya Vite memuat ulang setelah optimasi dependensi).
  const dom = (hash) => {
    const ready = (html) => bodyAttr(html, 'data-view') && /id="report-title"[^>]*>Laporan demo/.test(html);
    const html = chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
    return ready(html) ? html : chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
  };
  await step('Kantor satu ruang: 9 agen Sales + Operations, tanpa tampilan lantai, laporan lewat tombol', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const html = dom('');
    assert.equal(bodyAttr(html, 'data-view'), 'office');
    assert.equal(bodyAttr(html, 'data-panel'), '', 'tidak ada panel yang terbuka saat awal');
    assert.equal(bodyAttr(html, 'data-floor'), undefined, 'tidak ada lantai');
    for (const gone of ['floor-focus', 'floor-label', 'room-label', 'chip-group', 'Fokus lantai', 'Lantai 1', 'Lantai 2', 'floor-report', 'report-open']) {
      assert.ok(!html.includes(gone), `sisa tampilan dua lantai: ${gone}`);
    }
    // Tab: Kantor + 9 agen Sales + Operations; menu "Lainnya" untuk tab yang tidak muat.
    assert.equal((html.match(/class="chip"[^>]*data-key=/g) || []).length, 10, 'tombol Kantor + 9 agen Sales');
    assert.match(html, /class="chip ops-chip"[^>]*>Operations</);
    assert.match(html, /id="chips-more"/);
    // Tag nama: satu per karakter (9 agen + Operations), tanpa label ruang.
    assert.equal(new Set(html.match(/data-agent="[^"]+"/g) || []).size, 10);
    // Kartu laporan tidak tampil terus: panel tersembunyi, isi siap dibuka lewat tombol "Laporan".
    assert.match(html, /<section id="report-panel"[^>]*hidden/);
    assert.match(html, /id="report-btn"[^>]*>[\s\S]*?Laporan/);
    assert.equal(textOf(html, 'report-title'), 'Laporan demo Sales & Marketing');
    assert.match(textOf(html, 'report-text'), /Merek A 12, Merek B 8/);
    assert.match(html, /<aside id="ops-panel"[^>]*hidden/);
  });
  await step('Navigasi: #lantai-2 dialihkan ke tampilan biasa, #coordinator membuka chat Sales', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const lift = dom('#lantai-2');
    assert.equal(bodyAttr(lift, 'data-panel'), '', '#lantai-2 tidak membuka panel apa pun');
    assert.match(lift, /<aside id="ops-panel"[^>]*hidden/);
    const html = dom('#coordinator');
    assert.equal(bodyAttr(html, 'data-panel'), 'chat');
    assert.equal(textOf(html, 'who-name'), 'Koordinator');
  });
  await step('Karakter: klik Operations membuka briefing, klik agen Sales membuka chat dan melambai, panel tertutup, chat menjawab', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const ops = await fixture('operations-lengkap');
    const panelState = `(() => { const p = document.getElementById('ops-panel'); return { open: !p.hidden, focus: document.activeElement?.id || '',
      expanded: document.getElementById('ops-tag').getAttribute('aria-expanded'), panel: document.body.dataset.panel,
      title: ${$text('ops-title')}, source: ${$text('ops-source')}, date: ${$text('ops-date')}, rules: ${$text('ops-rules')},
      priorities: [...p.querySelectorAll('#ops-priority li')].map((li) => li.firstChild.textContent.trim()),
      note: p.querySelector('.ops-note').textContent, inputs: p.querySelectorAll('input,textarea').length,
      reportHidden: document.getElementById('report-panel').hidden, chatHidden: document.getElementById('panel').getAttribute('aria-hidden') === 'true' }; })()`;
    const opened = `!document.getElementById('ops-panel').hidden && ${$text('ops-title')}.startsWith('Briefing')`;
    const closed = `document.getElementById('ops-panel').hidden`;
    // teks peran di kepala chat utuh: tidak terpotong mendatar/menurun dan tanpa elipsis
    const roleState = `(() => { const el = document.getElementById('who-role'), cs = getComputedStyle(el); return { text: el.textContent, cut: el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight + 1 || (cs.textOverflow === 'ellipsis' && cs.whiteSpace === 'nowrap' && cs.overflow !== 'visible'), lines: Math.round(el.getBoundingClientRect().height / parseFloat(cs.lineHeight)) }; })()`;
    const body = (id) => `(() => { const t = document.querySelector('[data-agent="${id}"]'); return { x: +t.dataset.bodyX, y: +t.dataset.bodyY }; })()`;
    const waves = (id) => `Number(document.querySelector('[data-agent="${id}"]').dataset.waves || 0)`;
    // karakter duduk di mejanya dan kamera tidak sedang beranimasi, supaya titik klik tepat
    const still = (id) => `['seated', 'stretch'].includes(document.querySelector('[data-agent="${id}"]').dataset.action) && document.getElementById('stage').dataset.settled === '1'`;
    const v = (await interact([
      { viewport: { w: 1440, h: 900 } },
      { nav: `${vite.url}/#lantai-2` },
      { as: 'ready', waitFor: `!document.getElementById('loading') && document.getElementById('ops-tag').dataset.bodyX && document.querySelector('#stage').dataset.roomFit`, timeout: 20000 },
      { as: 'hash', eval: 'location.hash' },
      // tunggu sampai Operations duduk di mejanya (bisa sedang berjalan ke coffee bar)
      { waitFor: still('operations-desk'), timeout: 60000 },
      { as: 'opsWaves0', eval: waves('operations-desk') },
      { as: 'tag', eval: `(() => { const t = document.getElementById('ops-tag'), r = t.getBoundingClientRect(); return { name: t.querySelector('.n').textContent, inView: r.width > 0 && r.top > 0 && r.left > 0 && r.right < innerWidth && r.bottom < innerHeight, canvasHit: document.elementFromPoint(+t.dataset.bodyX, +t.dataset.bodyY)?.id }; })()` },
      { clickAt: body('operations-desk') },
      { as: 'clickOpened', waitFor: opened },
      { as: 'panel', eval: panelState },
      { as: 'opsWaved', waitFor: `${waves('operations-desk')} >= 1`, timeout: 8000 },
      { as: 'opsWaves1', eval: waves('operations-desk') },
      ...clickOn('#ops-close'),
      { as: 'closeClosed', waitFor: closed },
      { as: 'afterClose', eval: panelState },
      { key: 'Enter' },
      { as: 'enterOpened', waitFor: opened },
      { as: 'enterPanel', eval: panelState },
      { key: 'Escape' },
      { as: 'escClosed', waitFor: closed },
      { as: 'afterEsc', eval: panelState },
      { key: 'Space' },
      { as: 'spaceOpened', waitFor: opened },
      { key: 'Escape' },
      { as: 'spaceClosed', waitFor: closed },
      // Klik karakter Social Media di kanvas: chat terbuka dan karakter melambai.
      // Setelah panel Operations tertutup kanvas melebar lagi; tunggu kamera tenang dan titik klik jatuh di kanvas.
      { wait: 800 },
      { waitFor: `${still('social-media')} && document.elementFromPoint(+document.querySelector('[data-agent="social-media"]').dataset.bodyX, +document.querySelector('[data-agent="social-media"]').dataset.bodyY)?.id === 'scene'`, timeout: 60000 },
      { as: 'salesWaves0', eval: waves('social-media') },
      { clickAt: body('social-media') },
      { as: 'salesClick', waitFor: `document.body.dataset.panel === 'chat' && ${$text('who-name')} === 'Social Media'`, timeout: 8000 },
      { as: 'salesWaved', waitFor: `${waves('social-media')} >= 1`, timeout: 8000 },
      { as: 'salesWaves1', eval: waves('social-media') },
      { as: 'roleSocial', eval: roleState },
      { as: 'salesSelected', eval: `document.querySelector('[data-agent="social-media"]').classList.contains('selected')` },
      ...clickOn('#chips button[data-key="coordinator"]'),
      { as: 'chatOpen', waitFor: `document.body.dataset.panel === 'chat' && ${$text('who-name')} === 'Koordinator'` },
      { as: 'roleCoord', eval: roleState },
      ...clickOn('#input'),
      { type: 'Ringkas laporan demo Sales.' },
      { key: 'Enter' },
      { as: 'reply', waitFor: `document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)})`, timeout: 30000 },
      { as: 'chatState', eval: `({ user: document.getElementById('messages').textContent.includes('Ringkas laporan demo Sales.'), panel: document.body.dataset.panel })` },
      { as: 'chatText', eval: `document.getElementById('messages').textContent.slice(-300)` },
      { screenshot: windowsPath(path.join(out, 'sesudah-chat.png')) },
      ...clickOn('#btn-close'),
      { as: 'chatClosed', waitFor: `document.body.dataset.panel === '' && document.getElementById('panel').getAttribute('aria-hidden') === 'true'` },
      // Karakter sesekali berjalan ke coffee bar atau meja rapat lalu kembali.
      { as: 'walking', waitFor: `[...document.querySelectorAll('[data-agent]')].some((t) => ['out', 'pause', 'back'].includes(t.dataset.action))`, timeout: 60000 },
      { as: 'awayMax', eval: `[...document.querySelectorAll('[data-agent]')].filter((t) => ['rising', 'out', 'pause', 'back', 'sitting'].includes(t.dataset.action)).length` },
    ])).named;
    assert.equal(v.ready, true, 'kantor tidak siap');
    assert.equal(v.hash, '', '#lantai-2 dialihkan ke tampilan biasa');
    assert.equal(v.tag.name, 'Operations');
    assert.ok(v.tag.inView, 'tag nama Operations berada di dalam layar');
    assert.equal(v.tag.canvasHit, 'scene', 'titik klik karakter jatuh di kanvas 3D');
    assert.equal(v.clickOpened, true, 'klik karakter Operations membuka briefing');
    const p = v.panel;
    assert.equal(p.title, ops.title);
    assert.equal(p.source, 'Fixture sintetis');
    assert.equal(p.source, ops.source);
    assert.equal(p.date, ops.business_date);
    assert.deepEqual(p.priorities, ops.derived.priority.slice(0, 3));
    assert.match(p.rules, /usulan/i);
    assert.match(p.note, /Chat Operations belum tersedia/);
    assert.equal(p.inputs, 0, 'tidak ada input chat di panel Operations');
    assert.equal(p.focus, 'ops-close');
    assert.equal(p.expanded, 'true');
    assert.equal(p.panel, 'ops');
    assert.equal(p.reportHidden, true, 'hanya satu panel: laporan tertutup');
    assert.equal(p.chatHidden, true, 'hanya satu panel: chat tertutup');
    assert.equal(v.opsWaves1, v.opsWaves0 + 1, 'Operations melambai saat diklik');
    assert.equal(v.closeClosed, true, 'tombol tutup menutup panel');
    assert.equal(v.afterClose.focus, 'ops-tag', 'fokus kembali ke tag karakter');
    assert.equal(v.enterOpened, true, 'Enter pada tag karakter membuka panel');
    assert.deepEqual(v.enterPanel.priorities, ops.derived.priority.slice(0, 3));
    assert.equal(v.escClosed, true, 'Escape menutup panel');
    assert.equal(v.afterEsc.focus, 'ops-tag');
    assert.equal(v.spaceOpened, true, 'Space pada tag karakter membuka panel');
    assert.equal(v.spaceClosed, true);
    assert.equal(v.salesClick, true, 'klik karakter Sales membuka chat');
    assert.equal(v.salesWaves1, v.salesWaves0 + 1, 'karakter Sales melambai saat diklik');
    assert.equal(v.salesSelected, true);
    assert.equal(v.chatOpen, true, 'chip Koordinator membuka chat');
    for (const r of [v.roleSocial, v.roleCoord]) {
      assert.ok(r.text.length > 0, 'peran tampil');
      assert.equal(r.cut, false, `teks peran terpotong: ${JSON.stringify(r)}`);
    }
    assert.equal(v.reply, true, `balasan chat Sales tampil di UI: ${JSON.stringify(v.chatText)}`);
    assert.deepEqual(v.chatState, { user: true, panel: 'chat' });
    assert.equal(v.chatClosed, true);
    assert.equal(v.walking, true, 'tidak ada karakter yang berjalan dalam 60 detik');
    assert.ok(v.awayMax <= 2, `terlalu banyak karakter meninggalkan meja: ${v.awayMax}`);
    return '.e2e/sesudah-chat.png';
  });
  await step('Satu layar 1366/1440/1920: ruang utuh, tidak bertumpuk, tab tidak terpotong, panel tidak menutupi area kerja', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const sizes = [[1366, 768], [1440, 900], [1920, 1080]];
    // Kotak elemen (viewport px), tumpang-tindih, teks terpotong, dan ruang kantor di dalam kanvas.
    const layout = `(() => {
      const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return r.width && r.height ? { l: r.left, t: r.top, r: r.right, b: r.bottom } : null; };
      const q = (s) => document.querySelector(s), all = (s) => [...document.querySelectorAll(s)];
      const hit = (a, b) => Boolean(a && b && a.l < b.r - 0.5 && b.l < a.r - 0.5 && a.t < b.b - 0.5 && b.t < a.b - 0.5);
      const inside = (a, c) => Boolean(a && c && a.l >= c.l - 1 && a.r <= c.r + 1 && a.t >= c.t - 1 && a.b <= c.b + 1);
      const stage = box(q('#stage'));
      // elemen halaman yang terlihat; tidak boleh ada pasangan yang saling menutupi
      const named = { brand: '.brand', chips: '#chips', more: '#chips-more', report: '#report-btn', conn: '#connection', h1: '#welcome h1', intro: '#welcome p',
        start: '#start-chat', links: '.pilot-links', stage: '#stage', panel: '#panel', ops: '#ops-panel', rep: '#report-panel' };
      const boxes = Object.entries(named).map(([k, s]) => { const el = q(s); const vis = el && getComputedStyle(el).visibility !== 'hidden' && !(k === 'panel' && el.getAttribute('aria-hidden') === 'true'); return [k, vis ? box(el) : null]; }).filter(([, b]) => b);
      const pairs = [];
      boxes.forEach(([ka, a], i) => boxes.slice(i + 1).forEach(([kb, b]) => { if (hit(a, b)) pairs.push(ka + '/' + kb); }));
      // tab: tidak ada yang terpotong; yang tidak muat ada di menu "Lainnya"
      const rail = q('#chips'), chips = all('#chips .chip');
      const shown = chips.filter((b) => !b.hidden);
      const cut = shown.filter((b) => b.scrollWidth > b.clientWidth || !inside(box(b), box(rail))).map((b) => b.textContent);
      // tab ruang di panel laporan juga tidak boleh terpotong
      const seg = all('#report-tabs button').filter((b) => b.offsetParent);
      cut.push(...seg.filter((b) => b.scrollWidth > b.clientWidth || !inside(box(b), box(q('#report-tabs')))).map((b) => b.textContent));
      // tag nama karakter yang sedang duduk: tidak saling menutupi, semuanya di dalam kanvas
      const tags = all('[data-agent]').filter((t) => t.classList.contains('on'));
      const seated = tags.filter((t) => ['seated', 'stretch', 'wave'].includes(t.dataset.action)).map((t) => [t.dataset.agent, box(t)]);
      const tagHits = [];
      seated.forEach(([ia, a], i) => seated.slice(i + 1).forEach(([ib, b]) => { if (hit(a, b)) tagHits.push(ia + '/' + ib); }));
      // papan nama zona (pelat di kanvas): cukup besar dan tidak tertutup tag nama karakter mana pun
      const signs = JSON.parse(q('#stage').dataset.signs || '[]').map(([id, l, t, r, b]) => ({ id, l, t, r, b }));
      const signHits = [], signSmall = [];
      for (const s of signs) {
        if (s.r - s.l < 48 || s.b - s.t < 10) signSmall.push(s.id + ' ' + Math.round(s.r - s.l) + 'x' + Math.round(s.b - s.t));
        for (const tg of tags) { const a = box(tg); if (a && a.l < s.r + 1 && s.l < a.r + 1 && a.t < s.b + 1 && s.t < a.b + 1) signHits.push(s.id + '/' + tg.dataset.agent); }
      }
      const [l, t, r, b, w, h] = (q('#stage').dataset.roomFit || '').split(',').map(Number);
      return {
        signs: signs.length, signHits, signSmall,
        pairs, cut, railOverflow: rail.scrollWidth > rail.clientWidth, introCut: q('#welcome p').scrollWidth > q('#welcome p').clientWidth,
        hiddenChips: chips.filter((b) => b.hidden).map((b) => b.textContent), menu: all('#more-menu button').map((b) => b.textContent), moreShown: !q('#chips-more').hidden,
        tags: tags.length, tagHits, tagsOut: tags.filter((t) => !inside(box(t), stage)).map((t) => t.dataset.agent),
        room: { l, t, r, b, w, h, inside: l >= 0 && t >= 0 && r <= w && b <= h, fill: Math.max((r - l) / w, (b - t) / h) },
        pageScroll: document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight,
      };
    })()`;
    const panelBox = (sel) => `(() => { const a = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(), s = document.getElementById('stage').getBoundingClientRect();
      const [l, t, r, b, w, h] = document.getElementById('stage').dataset.roomFit.split(',').map(Number);
      const open = ['#panel', '#ops-panel', '#report-panel'].filter((x) => { const el = document.querySelector(x); return x === '#panel' ? el.getAttribute('aria-hidden') === 'false' : !el.hidden; });
      return { overlap: a.left < s.right - 0.5 && s.left < a.right - 0.5 && a.top < s.bottom - 0.5 && s.top < a.bottom - 0.5, right: Math.round(innerWidth - a.right), top: Math.round(a.top), width: Math.round(a.width),
        roomInside: l >= 0 && t >= 0 && r <= w && b <= h && Math.abs(w - document.getElementById('scene').clientWidth) < 2, open,
        close: Boolean(document.querySelector(${JSON.stringify(sel)}).querySelector('[aria-label^="Tutup"] svg.ico')) }; })()`;
    // Tunggu kanvas selesai dipaskan ulang setelah panel dibuka/ditutup (roomFit mengikuti lebar kanvas).
    const settled = `(() => { const s = document.getElementById('stage'), f = (s.dataset.roomFit || '').split(',').map(Number); return s.dataset.settled === '1' && f.length === 6 && Math.abs(f[4] - document.getElementById('scene').clientWidth) < 2; })()`;
    const steps = [];
    for (const [w, h] of sizes) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/` },
        { waitFor: `!document.getElementById('loading') && ${$text('report-title')} === 'Laporan demo Sales & Marketing' && document.getElementById('stage').dataset.roomFit`, timeout: 20000 },
        { wait: 2500 },
        { waitFor: settled },
        { as: `layout${w}`, eval: layout },
        { screenshot: windowsPath(path.join(out, `sesudah-${w}x${h}.png`)) },
        // Laporan lewat tombol: panel di slot kanan, kanvas menyempit, ruang tetap utuh.
        ...clickOn('#report-btn'),
        { waitFor: `!document.getElementById('report-panel').hidden && document.body.dataset.panel === 'report'` },
        { wait: 600 },
        { waitFor: settled },
        { as: `report${w}`, eval: panelBox('#report-panel') },
        { as: `reportLayout${w}`, eval: layout },
        ...(w === 1440 ? [{ screenshot: windowsPath(path.join(out, 'sesudah-laporan.png')) }] : []),
        ...clickOn('#report-close'),
        { as: `reportClosed${w}`, waitFor: `document.getElementById('report-panel').hidden && document.body.dataset.panel === '' && document.activeElement?.id === 'report-btn'` },
      );
    }
    steps.push(
      { viewport: { w: 1366, h: 768 } },
      { nav: `${vite.url}/` },
      { waitFor: `!document.getElementById('loading') && !document.getElementById('chips-more').hidden`, timeout: 20000 },
      { wait: 1200 },
      // Tab yang tidak muat dijangkau lewat menu "Lainnya"; Operations ada di sana pada 1366.
      ...clickOn('#chips-more'),
      { as: 'menuOpen', waitFor: `!document.getElementById('more-menu').hidden` },
      { screenshot: windowsPath(path.join(out, 'sesudah-lainnya-1366x768.png')) },
      { as: 'menuBox', eval: `(() => { const m = document.getElementById('more-menu'); return [...m.querySelectorAll('button')].every((b) => b.scrollWidth <= b.clientWidth) && m.getBoundingClientRect().right <= innerWidth; })()` },
      ...clickOn('#more-menu button[data-key="operations-desk"]'),
      { as: 'opsOpen', waitFor: `!document.getElementById('ops-panel').hidden && ${$text('ops-title')}.startsWith('Briefing') && document.getElementById('more-menu').hidden`, timeout: 8000 },
      { as: 'moreActive', eval: `document.getElementById('chips-more').classList.contains('has-active')` },
      { wait: 600 },
      { waitFor: settled },
      { as: 'opsBox', eval: panelBox('#ops-panel') },
      { viewport: { w: 1440, h: 900 } },
      { wait: 600 },
      { waitFor: settled },
      { as: 'opsBox1440', eval: panelBox('#ops-panel') },
      { screenshot: windowsPath(path.join(out, 'sesudah-panel-operations.png')) },
      // Membuka chat menutup briefing: hanya satu panel di slot kanan.
      ...clickOn('#chips button[data-key="coordinator"]'),
      { as: 'chatOpen', waitFor: `document.body.dataset.panel === 'chat' && ${$text('who-name')} === 'Koordinator' && document.getElementById('ops-panel').hidden` },
      { wait: 800 },
      { waitFor: settled },
      { as: 'chatBox', eval: panelBox('#panel') },
      { as: 'icons', eval: `[...document.querySelectorAll('.icon-btn svg.ico, #btn-send svg.ico, #report-btn svg.ico')].map((s) => { const r = s.getBoundingClientRect(); return r.width ? Math.round(r.width) + 'x' + Math.round(r.height) : null; }).filter(Boolean)` },
    );
    const v = (await interact(steps)).named;
    const all = AGENT_COUNT + 1;
    for (const [w] of sizes) {
      for (const key of [`layout${w}`, `reportLayout${w}`]) {
        const l = v[key];
        assert.ok(l, `${key} tidak terbaca`);
        assert.deepEqual(l.pairs, [], `${key}: elemen saling menutupi`);
        assert.deepEqual(l.cut, [], `${key}: teks tab terpotong`);
        assert.equal(l.railOverflow, false, `${key}: rail tab meluap`);
        assert.equal(l.introCut, false, `${key}: teks pembuka terpotong`);
        assert.deepEqual(l.menu, l.hiddenChips, `${key}: tab yang disembunyikan harus ada di menu Lainnya`);
        assert.equal(l.moreShown, l.hiddenChips.length > 0);
        assert.equal(l.tags, all, `${key}: semua karakter punya tag nama`);
        assert.deepEqual(l.tagHits, [], `${key}: tag nama saling menutupi`);
        assert.deepEqual(l.tagsOut, [], `${key}: tag di luar kanvas`);
        assert.equal(l.signs, DIVISIONS.length + 1, `${key}: papan nama tiap zona Sales + Operations`);
        assert.deepEqual(l.signHits, [], `${key}: tag nama menutupi papan nama zona`);
        assert.deepEqual(l.signSmall, [], `${key}: papan nama terlalu kecil untuk dibaca`);
        assert.equal(l.room.inside, true, `${key}: ruang terpotong ${JSON.stringify(l.room)}`);
        assert.ok(l.room.fill > 0.8, `${key}: ruang terlalu kecil di kanvas (${l.room.fill.toFixed(2)})`);
        assert.equal(l.pageScroll, false, `${key}: halaman bisa digulir`);
      }
      const r = v[`report${w}`];
      assert.equal(r.overlap, false, `${w}: panel laporan menutupi area kerja`);
      assert.equal(r.roomInside, true, `${w}: ruang terpotong saat panel laporan terbuka`);
      assert.deepEqual(r.open, ['#report-panel']);
      assert.equal(r.close, true);
      assert.equal(v[`reportClosed${w}`], true, `${w}: tombol tutup laporan`);
    }
    assert.ok(v.layout1366.hiddenChips.includes('Operations'), 'di 1366 sebagian tab dipindah ke menu Lainnya');
    assert.equal(v.menuOpen, true);
    assert.equal(v.menuBox, true, 'menu Lainnya tidak terpotong');
    assert.equal(v.opsOpen, true, 'Operations dari menu Lainnya membuka briefing');
    assert.equal(v.moreActive, true, 'tombol Lainnya menandai tab aktif yang ada di dalamnya');
    for (const [name, b] of [['panel Operations 1366', v.opsBox], ['panel Operations 1440', v.opsBox1440], ['chat', v.chatBox]]) {
      assert.equal(b.overlap, false, `${name} menutupi area kerja`);
      assert.equal(b.roomInside, true, `${name}: ruang terpotong`);
      assert.equal(b.close, true, `${name} punya tombol tutup berikon`);
      assert.equal(b.open.length, 1, `${name}: lebih dari satu panel terbuka (${b.open})`);
    }
    // Slot kanan yang sama (toleransi 2 px untuk ujung transisi masuk panel chat).
    for (const k of ['right', 'top', 'width']) assert.ok(Math.abs(v.opsBox1440[k] - v.chatBox[k]) <= 2, `panel Operations dan chat berbeda posisi (${k}: ${v.opsBox1440[k]} vs ${v.chatBox[k]})`);
    for (const k of ['right', 'top', 'width']) assert.ok(Math.abs(v.report1440[k] - v.chatBox[k]) <= 2, `panel laporan dan chat berbeda posisi (${k})`);
    assert.equal(v.chatOpen, true);
    assert.ok(v.icons.length >= 5 && v.icons.every((s) => s === '18x18'), `ikon seragam 18px: ${v.icons}`);
    return '.e2e/sesudah-*.png';
  });
  await stop(vite);
  await stop(backend);
} catch (error) {
  results.push({ name: 'Persiapan', status: 'gagal', note: error.message });
  console.log(`✖ Persiapan — ${error.message}`);
} finally {
  for (const child of children) {
    await stop(child);
    if (child.work) await rm(child.work, { recursive: true, force: true });
  }
  await mock.close();
}

await writeFile(path.join(out, 'result.json'), JSON.stringify({ ...info, results }, null, 2) + '\n');
const failed = results.filter((r) => r.status === 'gagal').length;
console.log(`\n${results.length - failed} dari ${results.length} langkah tidak gagal; hasil di .e2e/result.json`);
process.exit(failed ? 1 : 0);
