// Uji ujung-ke-ujung dengan fixture sintetis: mock Luna, backend Rust dari checkout geestg/grun-ai-office,
// server dev Vite dari repo ini, lalu pemeriksaan HTTP, chat Sales, DOM kedua lantai, dan tes kontrak.
//
//   GRUN_CORE_DIR=~/src/grun-ai-office npm run e2e
//
// Backend dijalankan dari direktori kerja sementara supaya tidak memuat .env mana pun, tanpa kunci Luna,
// dengan token dan kode akses acak. Tidak ada kredensial, Drive, atau data bisnis yang dibaca.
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

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(root, '.e2e');
const core = process.env.GRUN_CORE_DIR && path.resolve(process.env.GRUN_CORE_DIR.replace(/^~(?=\/)/, os.homedir()));
if (!core || !existsSync(path.join(core, 'backend/Cargo.toml'))) {
  console.error('Isi GRUN_CORE_DIR dengan checkout geestg/grun-ai-office (berisi backend/Cargo.toml).');
  process.exit(2);
}
const opsFixture = path.join(root, 'test/fixtures/operations-lengkap.json');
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
const MOCK_REPLY = 'Balasan uji Sales dari mock Luna.';
const mock = http.createServer(async (req, res) => {
  let raw = '';
  for await (const chunk of req) raw += chunk;
  const body = JSON.parse(raw);
  const system = body.messages[0]?.content || '';
  let text = MOCK_REPLY;
  if (system.includes('MODE PERENCANAAN')) text = JSON.stringify({ action: 'reply', question: '', tasks: [] });
  res.writeHead(200, { 'Content-Type': 'text/event-stream' });
  res.write('data: ' + JSON.stringify({ choices: [{ delta: { content: text } }] }) + '\n\n');
  res.end('data: [DONE]\n\n');
});

async function startBackend(binary, { accessCode, vitePort }) {
  const port = await freePort();
  const work = await mkdtemp(path.join(os.tmpdir(), 'grun-visual-e2e-'));
  const env = {
    PATH: process.env.PATH,
    HOME: work,
    PORT: String(port),
    TASK_DATA_DIR: path.join(work, 'tasks'),
    ACCESS_CODE: accessCode,
    ALLOWED_ORIGINS: `http://127.0.0.1:${vitePort},http://localhost:${vitePort}`,
    GRUN_HERMES_FIXTURE: '1',
    GRUN_HERMES_OPERATIONS_FIXTURE_FILE: opsFixture,
    GRUN_HERMES_SALES_TOKEN: 'sales-' + randomBytes(24).toString('hex'),
    GRUN_HERMES_OPERATIONS_TOKEN: 'ops-' + randomBytes(24).toString('hex'),
    GRUN_RUST_OPENAI_MOCK_URL: `http://127.0.0.1:${mock.address().port}/v1/chat/completions`,
  };
  const child = run(binary, [], { cwd: work, env });
  child.work = work;
  child.url = `http://127.0.0.1:${port}`;
  await waitFor(`${child.url}/api/config`, 'Backend Rust');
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
const pressedFloor = (html) => /data-level="(\d)"[^>]*aria-pressed="true"|aria-pressed="true"[^>]*data-level="(\d)"/.exec(html)?.slice(1).find(Boolean);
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
  const timer = setTimeout(() => runner.kill(), 180_000);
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
  backend: { dir: core, sha: git(core, 'rev-parse', 'HEAD'), dirty: git(core, 'status', '--porcelain', '--untracked-files=no') !== '' },
};
console.log(`Visual ${info.visual.sha}${info.visual.dirty ? ' (ada perubahan lokal)' : ''}`);
console.log(`Backend ${info.backend.sha}${info.backend.dirty ? ' (ada perubahan lokal)' : ''} dari ${core}`);

try {
  const build = spawnSync('cargo', ['build', '--locked', '--manifest-path', path.join(core, 'backend/Cargo.toml')],
    { stdio: ['ignore', 'ignore', 'pipe'], encoding: 'utf8', env: { ...process.env, CARGO_TARGET_DIR: path.join(core, 'backend/target') } });
  if (build.status !== 0) throw new Error(`cargo build gagal:\n${build.stderr.slice(-2000)}`);
  const binary = path.join(core, 'backend/target/debug', process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');
  await new Promise((resolve) => mock.listen(0, '127.0.0.1', resolve));
  const code = randomBytes(12).toString('hex');
  const vitePort = await freePort();

  // Tahap 1: backend dengan kode akses, untuk HTTP lewat proxy Vite, chat, dan tes kontrak.
  let backend = await startBackend(binary, { accessCode: code, vitePort });
  let vite = await startVite(vitePort, backend.url);
  const fixture = async (name) => JSON.parse(await readFile(path.join(root, `test/fixtures/${name}.json`), 'utf8'));

  await step('Proxy Vite meneruskan laporan lantai 1 (Sales) dan lantai 2 (Operations)', async () => {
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
  await step('Gerbang kode akses di browser: kode dimasukkan, laporan lantai 1 terbuka', async () => {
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
    const test = spawnSync(process.execPath, ['--test', ...['report', 'floors', 'backend-contract'].map((n) => `test/${n}.test.js`)], {
      cwd: root, encoding: 'utf8',
      env: { ...process.env, GRUN_BACKEND_URL: backend.url, GRUN_OFFICE_ACCESS_CODE: code, GRUN_OPS_FIXTURE: 'operations-lengkap', GRUN_CORE_DIR: core },
    });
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
    const html = chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
    return bodyAttr(html, 'data-floor') ? html : chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
  };
  await step('Lantai 1 menampilkan Sales & Marketing dan laporannya', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const html = dom('');
    assert.equal(bodyAttr(html, 'data-floor'), '1');
    assert.equal(textOf(html, 'office-subtitle'), 'Lantai 1 · Sales & Marketing');
    assert.equal(pressedFloor(html), '1');
    assert.equal(textOf(html, 'report-title'), 'Laporan demo Sales & Marketing');
    assert.match(textOf(html, 'report-text'), /Merek A 12, Merek B 8/);
    assert.equal((html.match(/class="chip"/g) || []).length, 10, 'tombol Kantor + 9 agen Sales');
  });
  await step('Lantai 2 menampilkan Operations & Performance dan laporannya', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const html = dom('#lantai-2');
    assert.equal(bodyAttr(html, 'data-floor'), '2');
    assert.equal(textOf(html, 'office-subtitle'), 'Lantai 2 · Operations & Performance');
    assert.equal(pressedFloor(html), '2');
    assert.equal(textOf(html, 'report-title'), 'Briefing Operations demo — data lengkap');
    assert.match(html, /OPS-UL-FX-LENGKAP/);
    const sources = /id="report-sources"[^>]*>([\s\S]*?)<\/ul>/.exec(html)?.[1] || '';
    assert.equal((sources.match(/<li/g) || []).length, 7);
  });
  await step('Navigasi: lantai tak dikenal kembali ke lantai 1, #coordinator membuka chat Sales', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    assert.equal(bodyAttr(dom('#lantai-9'), 'data-floor'), '1');
    const html = dom('#coordinator');
    assert.equal(bodyAttr(html, 'data-floor'), '1');
    assert.match(bodyAttr(html, 'class') || '', /chatting/);
    assert.equal(textOf(html, 'who-name'), 'Koordinator');
  });
  await step('Karakter Operations lantai 2: klik dan keyboard membuka panel, panel tertutup, lalu chat Sales', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const ops = await fixture('operations-lengkap');
    const panelState = `(() => { const p = document.getElementById('ops-panel'); return { open: !p.hidden, focus: document.activeElement?.id || '',
      expanded: document.getElementById('ops-tag').getAttribute('aria-expanded'),
      title: ${$text('ops-title')}, source: ${$text('ops-source')}, date: ${$text('ops-date')}, rules: ${$text('ops-rules')},
      priorities: [...p.querySelectorAll('#ops-priority li')].map((li) => li.firstChild.textContent.trim()),
      note: p.querySelector('.ops-note').textContent, inputs: p.querySelectorAll('input,textarea').length,
      reportHidden: getComputedStyle(document.getElementById('floor-report')).display === 'none' }; })()`;
    const opened = `!document.getElementById('ops-panel').hidden && ${$text('ops-title')}.startsWith('Briefing')`;
    const closed = `document.getElementById('ops-panel').hidden`;
    const v = (await interact([
      { nav: `${vite.url}/#lantai-2` },
      { as: 'ready', waitFor: `document.body.dataset.floor === '2' && !document.getElementById('ops-tag').hidden && document.getElementById('ops-tag').dataset.bodyX && ${$text('report-title')}.startsWith('Briefing')`, timeout: 20000 },
      { wait: 1500 },
      { as: 'tag', eval: `(() => { const t = document.getElementById('ops-tag'), r = t.getBoundingClientRect(); return { name: t.querySelector('.n').textContent, inView: r.width > 0 && r.top > 0 && r.left > 0 && r.right < innerWidth && r.bottom < innerHeight, canvasHit: document.elementFromPoint(+t.dataset.bodyX, +t.dataset.bodyY)?.id }; })()` },
      { clickAt: `(() => { const t = document.getElementById('ops-tag'); return { x: +t.dataset.bodyX, y: +t.dataset.bodyY }; })()` },
      { as: 'clickOpened', waitFor: opened },
      { as: 'panel', eval: panelState },
      { screenshot: windowsPath(path.join(out, 'lantai-2-panel-operations.png')) },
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
      ...clickOn('#floors button[data-level="1"]'),
      { as: 'floor1', waitFor: `document.body.dataset.floor === '1' && ${$text('report-title')} === 'Laporan demo Sales & Marketing'` },
      { as: 'floor1State', eval: `({ subtitle: ${$text('office-subtitle')}, tagHidden: document.getElementById('ops-tag').hidden, panelHidden: document.getElementById('ops-panel').hidden })` },
      ...clickOn('#chips button[data-id="coordinator"]'),
      { as: 'chatOpen', waitFor: `document.body.classList.contains('chatting') && ${$text('who-name')} === 'Koordinator'` },
      ...clickOn('#input'),
      { type: 'Ringkas laporan demo Sales.' },
      { key: 'Enter' },
      { as: 'reply', waitFor: `document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)})`, timeout: 30000 },
      { as: 'chatState', eval: `({ user: document.getElementById('messages').textContent.includes('Ringkas laporan demo Sales.'), floor: document.body.dataset.floor })` },
      { as: 'chatText', eval: `document.getElementById('messages').textContent.slice(-300)` },
    ])).named;
    assert.equal(v.ready, true, 'karakter dan laporan lantai 2 tidak siap');
    assert.equal(v.tag.name, 'Operations');
    assert.ok(v.tag.inView, 'tombol nama karakter berada di dalam layar');
    assert.equal(v.tag.canvasHit, 'scene', 'titik klik karakter jatuh di kanvas 3D');
    assert.equal(v.clickOpened, true, 'klik karakter membuka panel');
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
    assert.equal(p.reportHidden, true, 'kartu laporan lantai disembunyikan saat panel terbuka');
    assert.equal(v.closeClosed, true, 'tombol tutup menutup panel');
    assert.equal(v.afterClose.focus, 'ops-tag', 'fokus kembali ke tombol karakter');
    assert.equal(v.enterOpened, true, 'Enter pada tombol karakter membuka panel');
    assert.deepEqual(v.enterPanel.priorities, ops.derived.priority.slice(0, 3));
    assert.equal(v.escClosed, true, 'Escape menutup panel');
    assert.equal(v.afterEsc.focus, 'ops-tag');
    assert.equal(v.spaceOpened, true, 'Space pada tombol karakter membuka panel');
    assert.equal(v.spaceClosed, true);
    assert.equal(v.floor1, true, 'tombol lantai 1 kembali ke Sales & Marketing');
    assert.deepEqual(v.floor1State, { subtitle: 'Lantai 1 · Sales & Marketing', tagHidden: true, panelHidden: true });
    assert.equal(v.chatOpen, true, 'chip Koordinator membuka chat');
    assert.equal(v.reply, true, `balasan chat Sales tampil di UI: ${JSON.stringify(v.chatText)}`);
    assert.deepEqual(v.chatState, { user: true, floor: '1' });
    return '.e2e/lantai-2-panel-operations.png';
  });
  await step('Screenshot kedua lantai', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    for (const [name, hash] of [['lantai-1', ''], ['lantai-2', '#lantai-2']]) {
      const file = path.join(out, `${name}.png`);
      chrome(bin, `${vite.url}/${hash}`, [`--screenshot=${bin.endsWith('.exe') ? windowsPath(file) : file}`]);
      assert.ok(existsSync(file), `${name}.png tidak terbentuk`);
    }
    return path.relative(root, out) + '/lantai-{1,2}.png';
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
  mock.close();
}

await writeFile(path.join(out, 'result.json'), JSON.stringify({ ...info, results }, null, 2) + '\n');
const failed = results.filter((r) => r.status === 'gagal').length;
console.log(`\n${results.length - failed} dari ${results.length} langkah tidak gagal; hasil di .e2e/result.json`);
process.exit(failed ? 1 : 0);
