// E2E layout dan interaksi dengan backend Node pembanding dan fixture sintetis.
// Semua keluaran ada di satu direktori sementara di luar repo, yang dihapus saat selesai, gagal, atau dihentikan.
import assert from 'node:assert/strict';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, mkdtemp, readFile, readdir, rm, symlink, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { randomInt, randomUUID } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { AGENTS } from '../shared/roster.js';
import { MOCK_REPLY } from '../test/visual-server/mock-luna.mjs';
import { produced, startOffice, wita } from '../test/support/office.js';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = await mkdtemp(path.join(tmpdir(), 'grun-e2e-'));
// Salinan sumber: Vite menolak checkout di bawah .local-work, dan cache-nya tidak boleh masuk node_modules repo.
const root = path.join(out, 'app');
const AGENT_COUNT = AGENTS.length;
const children = [];
const results = [];
// `node scripts/e2e.mjs 'pola nama'` hanya menjalankan langkah yang cocok, supaya beberapa bagian dapat berjalan bersamaan.
const only = new RegExp(process.argv[2] || '', 'i');
const step = async (name, fn) => {
  if (!only.test(name)) return;
  try {
    const note = await fn();
    results.push({ name, status: note?.skipped ? 'dilewati' : 'lulus', note: note?.skipped || note || '' });
    console.log(`${note?.skipped ? '﹣' : '✔'} ${name}${note ? ` — ${note.skipped || note}` : ''}`);
  } catch (error) {
    const actual = error.generatedMessage === false && 'actual' in error ? ` · hasil: ${JSON.stringify(error.actual)?.slice(0, 400)}` : '';
    results.push({ name, status: 'gagal', note: error.message });
    console.log(`✖ ${name} — ${error.message}${actual}`);
  }
};

const git = (dir, ...args) => execFileSync('git', ['-C', dir, ...args], { encoding: 'utf8' }).trim();
async function copySource() {
  const files = git(repo, 'ls-files', '-z', '--cached', '--others', '--exclude-standard').split('\0')
    .filter((file) => file && file !== 'node_modules' && existsSync(path.join(repo, file)));
  for (const directory of new Set(files.map((file) => path.dirname(file)))) await mkdir(path.join(root, directory), { recursive: true });
  await Promise.all(files.map((file) => copyFile(path.join(repo, file), path.join(root, file))));
  await mkdir(path.join(root, 'node_modules'));
  const modules = path.join(repo, 'node_modules');
  for (const name of await readdir(modules)) {
    if (!name.startsWith('.vite')) await symlink(path.join(modules, name), path.join(root, 'node_modules', name));
  }
}
const freePort = async () => {
  const server = http.createServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
};
const waitFor = async (url, label, child) => {
  for (let i = 0; i < 300; i++) {
    if (child.exitCode !== null || child.signalCode !== null) throw new Error(`${label} berhenti: ${child.stderrText.slice(-300)}`);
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
  const force = setTimeout(() => child.kill('SIGKILL'), 5000);
  await closed;
  clearTimeout(force);
}

async function startBackend({ accessCode, vitePort }) {
  const port = await freePort();
  const env = {
    PATH: process.env.PATH,
    PORT: String(port),
    ACCESS_CODE: accessCode,
    ALLOWED_ORIGINS: `http://127.0.0.1:${vitePort},http://localhost:${vitePort}`,
    OPS_FIXTURE: 'operations-lengkap',
    RATE_PER_MINUTE: '120',
  };
  const entry = path.join(root, 'test/visual-server/index.mjs');
  const child = run(process.execPath, [entry], { cwd: root, env });
  child.url = `http://127.0.0.1:${port}`;
  await waitFor(`${child.url}/api/config`, 'Backend Node uji', child);
  return child;
}

async function startVite(port, backendUrl) {
  const child = run(path.join(root, 'node_modules/.bin/vite'), ['--port', String(port), '--strictPort'], {
    cwd: root, env: { ...process.env, GRUN_BACKEND_URL: backendUrl },
  });
  child.url = `http://127.0.0.1:${port}`;
  await waitFor(child.url, 'Vite', child);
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
  const directory = path.join(out, 'chrome-profile');
  const profile = isWin ? windowsPath(directory) : directory;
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
const profiles = new Set(); // profil Chrome Windows yang runner-nya belum selesai
// Hanya menghentikan Chrome yang memakai profil sementara bernama acak ini.
function dropProfile(name) {
  spawnSync(powershell, ['-NoProfile', '-NonInteractive', '-Command', `
    Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -like '*${name}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    $dir = Join-Path $env:TEMP '${name}'
    for ($i = 0; $i -lt 20 -and (Test-Path $dir); $i++) { Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 250 }`],
  { cwd: '/mnt/c', timeout: 30_000 });
  profiles.delete(name);
}
async function interact(steps) {
  runCount += 1;
  const stepsFile = path.join(out, `cdp-steps-${runCount}.json`);
  const outFile = path.join(out, `cdp-result-${runCount}.json`);
  await writeFile(stepsFile, JSON.stringify(steps));
  const profile = `grun-e2e-cdp-${randomUUID()}`;
  profiles.add(profile);
  const runner = spawn(powershell, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
    windowsPath(path.join(root, 'scripts/cdp-runner.ps1')), '-Steps', windowsPath(stepsFile), '-Out', windowsPath(outFile), '-ProfileName', profile],
  { cwd: '/mnt/c', stdio: ['ignore', 'pipe', 'pipe'] });
  children.push(runner);
  let log = '';
  runner.stdout.on('data', (chunk) => { log = (log + chunk).slice(-2000); });
  runner.stderr.on('data', (chunk) => { log = (log + chunk).slice(-2000); });
  const timer = setTimeout(() => runner.kill(), 420_000);
  await new Promise((resolve) => runner.once('close', resolve));
  clearTimeout(timer);
  if (existsSync(outFile)) profiles.delete(profile);
  else dropProfile(profile);
  if (!existsSync(outFile)) throw new Error(`runner CDP tidak menulis hasil: ${log.slice(-400)}`);
  const results = JSON.parse((await readFile(outFile, 'utf8')).replace(/^\uFEFF/, ''));
  const broken = results.find((r) => r.error);
  if (broken) {
    const { as, ...step } = steps[broken.step - 1] || {};
    throw new Error(`langkah browser ${broken.step} gagal: ${as || JSON.stringify(step).slice(0, 200)}`);
  }
  // Hasil per langkah; langkah dengan "as" juga tersedia lewat namanya.
  const values = results.map((r) => r.value);
  values.named = Object.fromEntries(steps.map((st, i) => [st.as, values[i]]).filter(([name]) => name));
  return values;
}
const center = (selector) => `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`;
// Tunggu sampai elemen benar-benar menerima klik di titik tengahnya (tidak tertutup overlay atau animasi).
const hittable = (selector) => `(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el || document.getAnimations().some((a) => a.playState === 'running' && a.effect.target.contains(el))) return false; const r = el.getBoundingClientRect(); if (!r.width) return false; const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return Boolean(hit && (hit === el || el.contains(hit))); })()`;
const clickOn = (selector) => [{ waitFor: hittable(selector) }, { clickAt: center(selector) }];
const $text = (id) => `document.getElementById(${JSON.stringify(id)}).textContent.trim()`;

// ---------- jalankan ----------
const info = {
  visual: { sha: git(repo, 'rev-parse', 'HEAD'), dirty: git(repo, 'status', '--porcelain', '--untracked-files=no') !== '' },
  node: process.version,
};

let cleaning;
const cleanup = () => (cleaning ??= (async () => {
  await Promise.all(children.map(stop));
  for (const profile of profiles) dropProfile(profile);
  await rm(out, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
})());
for (const [signal, code] of [['SIGINT', 130], ['SIGTERM', 143], ['SIGHUP', 129]]) {
  process.once(signal, () => cleanup().finally(() => process.exit(code)));
}

try {
  await copySource();
  const code = String(randomInt(1000)).padStart(4, '0');
  const vitePort = await freePort();

  // Tahap 1: backend dengan kode akses, untuk HTTP lewat proxy Vite, chat, dan tes kontrak.
  let backend = await startBackend({ accessCode: code, vitePort });
  let vite = await startVite(vitePort, backend.url);
  const fixture = async (name) => JSON.parse(await readFile(path.join(root, `test/fixtures/${name}.json`), 'utf8'));

  await step('Proxy Vite meneruskan laporan Sales & Marketing dan Operations & Performance', async () => {
    const get = (room, headers) => fetch(`${vite.url}/api/office/rooms/${room}/report`, { headers });
    const sales = await get('sales-marketing', { 'x-access-code': code });
    assert.equal(sales.status, 200, `HTTP ${sales.status}: endpoint laporan kantor belum ada di backend ini?`);
    assert.deepEqual(await sales.json(), await fixture('sales-marketing'));
    assert.deepEqual(await (await get('operations-performance', { 'x-access-code': code })).json(), await fixture('operations-lengkap'));
    assert.equal((await get('sales-marketing', {})).status, 401, 'request laporan Sales tanpa kode harus mendapat 401');
  });
  await step('Chat Sales: Koordinator dan Social Media menjawab lewat proxy (mock Luna)', async () => {
    await chat(vite.url, 'coordinator', code);
    await chat(vite.url, 'social-media', code);
  });
  await step('Gerbang PIN kantor menolak format dan PIN yang salah, lalu membuka kantor', async () => {
    const bin = findChrome();
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const v = (await interact([
      { nav: `${vite.url}/` },
      { as: 'gate', waitFor: `!document.getElementById('gate').hidden`, timeout: 45000 },
      { as: 'before', eval: `!document.querySelector('#report-panel, #report-btn, #room-chat')` },
      { as: 'input', eval: `(() => {
        const input = document.getElementById('gate-input');
        const valid = ['', '123', '12345', '12a4'].map((value) => {
          input.value = value;
          return input.checkValidity();
        });
        input.value = '';
        return { valid, type: input.type, inputMode: input.inputMode, label: input.labels[0].textContent };
      })()` },
      ...clickOn('#gate-input'),
      { type: `9${code.slice(1)}` },
      { key: 'Enter' },
      { as: 'denied', waitFor: `!document.getElementById('gate').hidden && ${$text('gate-error')} === 'PIN kantor salah.'` },
      { type: code },
      { key: 'Enter' },
      { as: 'opened', waitFor: `document.getElementById('gate').hidden`, timeout: 20000 },
      ...clickOn('#chips-more'), ...clickOn('#more-menu [data-key="coordinator"]'),
      { as: 'coordinator', waitFor: `document.body.dataset.panel === 'page' && location.hash === '#ruang-koordinator' && document.getElementById('ask').hidden` },
    ])).named;
    assert.equal(v.gate, true, 'gerbang PIN seharusnya muncul');
    assert.equal(v.before, true, 'tombol dan panel Laporan Ruang sudah dihapus');
    assert.deepEqual(v.input, { valid: [false, false, false, false], type: 'password', inputMode: 'numeric', label: 'PIN kantor' });
    assert.equal(v.denied, true, 'PIN yang salah harus menjaga gerbang tetap tertutup');
    assert.equal(v.opened, true, 'gerbang kantor terbuka setelah PIN benar');
    assert.equal(v.coordinator, true, 'dashboard Koordinator tersedia setelah PIN benar, tanpa percakapan');
  });
  await step('Tes frontend dan kontrak terhadap backend ini', async () => {
    const child = spawn(process.execPath, ['--test', '--test-reporter=tap', 'test/backend-contract.test.js', 'test/floors.test.js', 'test/layout.test.js', 'test/report.test.js'], {
      cwd: root, stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, GRUN_VISUAL_TEST_BACKEND_URL: backend.url, GRUN_OFFICE_ACCESS_CODE: code, GRUN_OPS_FIXTURE: 'operations-lengkap' },
    });
    const test = { stdout: '' };
    child.stdout.setEncoding('utf8').on('data', (chunk) => { test.stdout += chunk; });
    child.stderr.resume();
    test.status = await new Promise((resolve) => child.once('close', resolve));
    const summary = (key) => Number(new RegExp(`# ${key} (\\d+)`).exec(test.stdout)?.[1] ?? NaN);
    assert.equal(test.status, 0, test.stdout.split('\n').filter((l) => l.includes('✖') || l.includes('Error')).slice(0, 6).join(' | '));
    return `${summary('pass')} lulus, ${summary('skipped')} dilewati`;
  });
  await stop(vite);
  await stop(backend);

  // Tahap 2: backend tanpa kode akses supaya halaman headless tidak berhenti di gerbang kode.
  const bin = findChrome();
  backend = await startBackend({ accessCode: '', vitePort });
  vite = await startVite(vitePort, backend.url);
  // Satu kali ulang bila halaman belum selesai dimuat (misalnya Vite memuat ulang setelah optimasi dependensi).
  const dom = (hash) => {
    const ready = (html) => bodyAttr(html, 'data-view') && bodyAttr(html, 'data-panel') !== undefined;
    const html = chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
    return ready(html) ? html : chrome(bin, `${vite.url}/${hash}`, ['--dump-dom']);
  };
  // Chrome --dump-dom menahan event loop, jadi soket keep-alive bisa sudah ditutup server saat POST dikirim.
  const publish = async () => {
    const post = () => fetch(`${backend.url}/api/office/briefing`, { method: 'POST' });
    assert.equal((await post().catch(post)).status, 200);
  };
  await step('Kantor satu ruang: 9 agen Sales + Operations, tanpa tampilan lantai atau panel Laporan Ruang', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const html = dom('');
    assert.equal(bodyAttr(html, 'data-view'), 'office');
    assert.equal(bodyAttr(html, 'data-panel'), '', 'tidak ada panel yang terbuka saat awal');
    assert.equal(bodyAttr(html, 'data-floor'), undefined, 'tidak ada lantai');
    for (const gone of ['floor-focus', 'floor-label', 'room-label', 'chip-group', 'Fokus lantai', 'Lantai 1', 'Lantai 2', 'floor-report', 'report-open']) {
      assert.ok(!html.includes(gone), `sisa tampilan dua lantai: ${gone}`);
    }
    for (const agent of AGENTS) assert.ok(html.includes(`data-key="${agent.id}"`));
    assert.match(html, /data-key="operations-desk"/);
    // Satu tombol per karakter (9 agen + Operations), tanpa label ruang.
    assert.equal(new Set(html.match(/data-agent="[^"]+"/g) || []).size, 10);
    assert.doesNotMatch(html, /id="(?:report-panel|report-btn|room-chat)"/);
    assert.match(html, /<aside id="ops-panel"[^>]*hidden/);
  });
  await step('Navigasi: #lantai-2 dialihkan ke tampilan biasa, #coordinator membuka dashboard tanpa percakapan', async () => {
    if (!bin) return { skipped: 'Chrome tidak ditemukan (isi CHROME)' };
    const lift = dom('#lantai-2');
    assert.equal(bodyAttr(lift, 'data-panel'), '', '#lantai-2 tidak membuka panel apa pun');
    assert.match(lift, /<aside id="ops-panel"[^>]*hidden/);
    const html = dom('#coordinator');
    assert.equal(bodyAttr(html, 'data-panel'), 'page');
    assert.match(html, /<aside id="ask"[^>]*hidden/, 'percakapan hanya terbuka bila dipilih');
    assert.equal((html.match(/<textarea/g) || []).length, 1, 'hanya Koordinator yang punya kolom pesan');
  });
  await step('Karakter: klik Operations membuka briefing, nama hanya saat kursor atau fokus, klik agen menampilkan bubble sementara, Tanya Koordinator menjawab', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const ops = await fixture('operations-lengkap');
    const panelState = `(() => { const p = document.getElementById('ops-panel'); return { open: !p.hidden, focus: document.activeElement?.id || '',
      expanded: document.getElementById('ops-tag').getAttribute('aria-expanded'), panel: document.body.dataset.panel,
      title: ${$text('ops-title')}, source: ${$text('ops-source')}, date: document.getElementById('ops-date').dateTime, dateText: ${$text('ops-date')}, rules: ${$text('ops-rules')},
      priorities: [...p.querySelectorAll('#ops-priority li')].map((li) => li.dataset.id),
      detailsOpen: document.getElementById('ops-more').open, detailHeads: [...p.querySelectorAll('#ops-details h3')].map((h) => h.textContent),
      note: p.querySelector('.ops-note').textContent, inputs: p.querySelectorAll('input,textarea').length,
      reportAbsent: !document.getElementById('report-panel'), chatHidden: document.getElementById('panel').getAttribute('aria-hidden') === 'true' }; })()`;
    const opened = `!document.getElementById('ops-panel').hidden && ${$text('ops-title')}.startsWith('Briefing')`;
    const closed = `document.getElementById('ops-panel').hidden`;
    const body = (id) => `(() => { const t = document.querySelector('[data-agent="${id}"]'); return { x: +t.dataset.bodyX, y: +t.dataset.bodyY }; })()`;
    const waves = (id) => `Number(document.querySelector('[data-agent="${id}"]').dataset.waves || 0)`;
    // karakter duduk di mejanya dan kamera tidak sedang beranimasi, supaya titik klik tepat
    const still = (id) => `['seated', 'stretch'].includes(document.querySelector('[data-agent="${id}"]').dataset.action) && document.getElementById('stage').dataset.settled === '1'`;
    // Nama yang benar-benar terlihat di kantor.
    const names = `[...document.querySelectorAll('.tag')].filter((t) => getComputedStyle(t).opacity !== '0').map((t) => t.dataset.agent).join()`;
    const v = (await interact([
      { viewport: { w: 1440, h: 900 } },
      { nav: `${vite.url}/#lantai-2` },
      { as: 'ready', waitFor: `!document.getElementById('loading') && document.getElementById('ops-tag').dataset.bodyX && document.querySelector('#stage').dataset.roomFit`, timeout: 20000 },
      { as: 'hash', eval: 'location.hash' },
      // tunggu sampai Operations duduk di mejanya (bisa sedang berjalan ke coffee bar)
      { waitFor: still('operations-desk'), timeout: 60000 },
      { as: 'opsWaves0', eval: waves('operations-desk') },
      { as: 'named', eval: names },
      { as: 'signs', eval: `'signs' in document.getElementById('stage').dataset` },
      { moveTo: body('operations-desk') },
      { as: 'hovered', waitFor: `${names} === 'operations-desk'`, timeout: 5000 },
      { moveTo: `({ x: 4, y: 4 })` },
      { as: 'unhovered', waitFor: `${names} === ''`, timeout: 5000 },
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
      // Klik karakter Social Media di kanvas: ia melambai dan menyebut hasil terakhirnya, tanpa panel.
      // Setelah panel Operations tertutup kanvas melebar lagi; tunggu kamera tenang dan titik klik jatuh di kanvas.
      { wait: 800 },
      { waitFor: `${still('social-media')} && document.elementFromPoint(+document.querySelector('[data-agent="social-media"]').dataset.bodyX, +document.querySelector('[data-agent="social-media"]').dataset.bodyY)?.id === 'scene'`, timeout: 60000 },
      { as: 'salesWaves0', eval: waves('social-media') },
      { clickAt: body('social-media') },
      { as: 'said', waitFor: `document.querySelector('.say[data-from="social-media"]')`, timeout: 8000 },
      { as: 'salesWaved', waitFor: `${waves('social-media')} >= 1`, timeout: 8000 },
      { as: 'salesWaves1', eval: waves('social-media') },
      { wait: 300 },
      { as: 'say', eval: `(() => { const b = document.querySelector('.say[data-from="social-media"]').getBoundingClientRect(); return { panel: document.body.dataset.panel, who: document.querySelector('.say small').textContent, inside: b.left >= 0 && b.right <= innerWidth && b.top >= 0, count: document.querySelectorAll('.say').length }; })()` },
      { as: 'unnamed', waitFor: `document.querySelector('.say') && ${names} === ''`, timeout: 5000 },
      { as: 'quiet', waitFor: `!document.querySelector('.say')`, timeout: 12000 },
      // Keyboard: Tab mencapai karakter, namanya terlihat, dan Enter membuka hasil kerjanya.
      { moveTo: `({ x: 4, y: 4 })` },
      { eval: `(document.getElementById('scene').blur(), document.querySelector('.tag[data-agent="coordinator"]').focus(), true)` },
      { key: 'Tab' },
      { as: 'focused', waitFor: `document.activeElement.matches('.tag') && document.activeElement.dataset.agent !== 'coordinator' && ${names} === document.activeElement.dataset.agent`, timeout: 5000 },
      { as: 'focusedId', eval: 'document.activeElement.dataset.agent' },
      { key: 'Enter' },
      { as: 'focusOpened', waitFor: `document.body.dataset.panel === 'page' && location.hash.startsWith('#ruang-koordinator/agen/')` },
      { as: 'focusHash', eval: 'location.hash' },
      ...clickOn('#chips-more'), ...clickOn('#more-menu [data-key="social-media"]'),
      { as: 'agentPage', waitFor: `document.body.dataset.panel === 'page' && location.hash === '#ruang-koordinator/agen/social-media' && !document.getElementById('desk-reading').hidden` },
      ...clickOn('#room'),
      ...clickOn('#ask-open'),
      ...clickOn('#input'),
      { type: 'Ringkas laporan demo Sales.' },
      { key: 'Enter' },
      { as: 'reply', waitFor: `document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)})`, timeout: 30000 },
      { as: 'chatText', eval: `document.getElementById('messages').textContent.slice(-300)` },
      { key: 'Escape' },
      { as: 'chatClosed', waitFor: `document.getElementById('ask').hidden && document.body.dataset.panel === 'page' && document.activeElement.id === 'ask-open'` },
      ...clickOn('#home'),
      { waitFor: `document.body.dataset.panel === ''` },
      // Karakter sesekali berjalan ke coffee bar atau meja rapat lalu kembali.
      { as: 'walking', waitFor: `[...document.querySelectorAll('[data-agent]')].some((t) => ['out', 'pause', 'back'].includes(t.dataset.action))`, timeout: 60000 },
      { as: 'awayMax', eval: `[...document.querySelectorAll('[data-agent]')].filter((t) => ['rising', 'out', 'pause', 'back', 'sitting'].includes(t.dataset.action)).length` },
    ])).named;
    assert.equal(v.ready, true, 'kantor tidak siap');
    assert.equal(v.hash, '', '#lantai-2 dialihkan ke tampilan biasa');
    assert.equal(v.tag.name, 'Operations');
    assert.ok(v.tag.inView, 'nama Operations berada di dalam layar');
    assert.equal(v.tag.canvasHit, 'scene', 'titik klik karakter jatuh di kanvas 3D');
    assert.equal(v.clickOpened, true, 'klik karakter Operations membuka briefing');
    const p = v.panel;
    assert.equal(p.title, 'Briefing Operations');
    assert.equal(p.source, 'Fixture sintetis');
    assert.equal(p.source, ops.source);
    assert.equal(p.date, ops.business_date);
    assert.equal(p.dateText, 'Senin, 21 Desember 2026');
    assert.equal(p.detailsOpen, false, 'rincian tertutup saat awal');
    assert.ok(p.detailHeads.length > 0 && !p.detailHeads.includes('Ringkasan harian'));
    assert.deepEqual(p.priorities, ops.derived.priority.slice(0, 3));
    assert.match(p.rules, /usulan/i);
    assert.match(p.note, /Bahas dengan Koordinator/);
    assert.equal(p.inputs, 0, 'tidak ada input chat di panel Operations');
    assert.equal(p.focus, 'ops-close');
    assert.equal(p.expanded, 'true');
    assert.equal(p.panel, 'ops');
    assert.equal(p.reportAbsent, true, 'panel Laporan Ruang sudah dihapus');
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
    assert.equal(v.said, true, 'klik karakter Sales menampilkan bubble');
    assert.equal(v.salesWaves1, v.salesWaves0 + 1, 'karakter Sales melambai saat diklik');
    assert.deepEqual([v.named, v.signs], ['', false], 'tidak ada nama atau papan permanen di kantor');
    assert.deepEqual([v.hovered, v.unhovered], [true, true], 'nama hanya tampil selama karakternya diarahkan kursor');
    assert.deepEqual(v.say, { panel: '', who: 'Social Media', inside: true, count: 1 }, 'bubble menyebut agennya tanpa membuka panel');
    assert.deepEqual([v.focused, v.focusOpened, v.focusHash], [true, true, `#ruang-koordinator/agen/${v.focusedId}`], 'nama tampil saat fokus dan Enter membuka hasilnya');
    assert.equal(v.unnamed, true, 'nama tidak menumpuk di atas bubble');
    assert.equal(v.quiet, true, 'bubble hilang sendiri');
    assert.equal(v.agentPage, true, 'menu Tim membuka hasil kerja agen');
    assert.equal(v.reply, true, `jawaban Koordinator tampil di UI: ${JSON.stringify(v.chatText)}`);
    assert.equal(v.chatClosed, true, 'Escape menutup percakapan dan fokus kembali ke tombolnya');
    assert.equal(v.walking, true, 'tidak ada karakter yang berjalan dalam 60 detik');
    assert.ok(v.awayMax <= 2, `terlalu banyak karakter meninggalkan meja: ${v.awayMax}`);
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
      // Kanvas tetap satu ukuran; area kerja adalah bagian kanvas yang tidak ditempati panel atau kolom pesan.
      const [l, t, r, b, w, h] = (q('#stage').dataset.roomFit || '').split(',').map(Number);
      const canvas = box(q('#stage')), stage = { ...canvas, r: canvas.l + w, b: canvas.t + h };
      // elemen halaman yang terlihat; tidak boleh ada pasangan yang saling menutupi
      const named = { brand: '.brand', home: '#home', more: '#chips-more', stage: '#stage', panel: '#panel', ops: '#ops-panel' };
      const boxes = Object.entries(named).map(([k, s]) => { const el = q(s); const vis = el && getComputedStyle(el).visibility !== 'hidden' && !(k === 'panel' && el.getAttribute('aria-hidden') === 'true'); return [k, k === 'stage' ? stage : vis ? box(el) : null]; }).filter(([, b]) => b);
      const pairs = [];
      boxes.forEach(([ka, a], i) => boxes.slice(i + 1).forEach(([kb, b]) => { if (hit(a, b)) pairs.push(ka + '/' + kb); }));
      // tab: tidak ada yang terpotong; yang tidak muat ada di menu "Lainnya"
      const rail = q('#topbar nav'), chips = all('#topbar nav > button, #chips-more');
      const shown = chips.filter((b) => !b.hidden);
      const cut = shown.filter((b) => b.scrollWidth > b.clientWidth || !inside(box(b), box(rail))).map((b) => b.textContent);
      const tags = all('.tag.on');
      return {
        pairs, cut, railOverflow: rail.scrollWidth > rail.clientWidth,
        hiddenChips: chips.filter((b) => b.hidden).map((b) => b.textContent), menu: all('#more-menu button').map((b) => b.textContent), moreShown: !q('#chips-more').hidden,
        tags: tags.length, named: tags.filter((t) => getComputedStyle(t).opacity !== '0').map((t) => t.dataset.agent), tagsOut: tags.filter((t) => !inside(box(t), stage)).map((t) => t.dataset.agent),
        room: { l, t, r, b, w, h, inside: l >= 0 && t >= 0 && r <= w && b <= h, fill: Math.max((r - l) / w, (b - t) / h) },
        pageScroll: document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight,
      };
    })()`;
    const panelBox = (sel) => `(() => { const a = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(), canvas = document.getElementById('stage').getBoundingClientRect();
      const [l, t, r, b, w, h] = document.getElementById('stage').dataset.roomFit.split(',').map(Number);
      const s = { left: canvas.left, top: canvas.top, right: canvas.left + w, bottom: canvas.top + h };
      const open = ['#panel', '#ops-panel'].filter((x) => { const el = document.querySelector(x); return x === '#panel' ? el.getAttribute('aria-hidden') === 'false' : !el.hidden; });
      return { overlap: a.left < s.right - 0.5 && s.left < a.right - 0.5 && a.top < s.bottom - 0.5 && s.top < a.bottom - 0.5, right: Math.round(innerWidth - a.right), top: Math.round(a.top), width: Math.round(a.width),
        roomInside: l >= 0 && t >= 0 && r <= w && b <= h, open,
        close: Boolean(document.querySelector(${JSON.stringify(sel)}).querySelector('[aria-label^="Tutup"] svg.ico')) }; })()`;
    // Tunggu kamera selesai bergeser setelah panel dibuka/ditutup; sampel dari sebelum perubahan tidak dihitung.
    const settled = `(() => { const s = document.getElementById('stage'), free = Number((s.dataset.roomFit || '').split(',')[4]);
      const panel = { report: 'panel', ops: 'ops-panel' }[document.body.dataset.panel];
      return s.dataset.settled === '1' && (panel ? free > 0 && free <= document.getElementById(panel).offsetLeft : free === s.clientWidth); })()`;
    const steps = [];
    for (const [w, h] of sizes) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/` },
        { waitFor: `!document.getElementById('loading') && document.getElementById('stage').dataset.roomFit`, timeout: 20000 },
        { wait: 2500 },
        { waitFor: settled },
        { as: `layout${w}`, eval: layout },
        // Laporan di slot kanan menyisakan area kerja pada kanvas.
        { eval: `(location.hash = '#social-media/linkedin/grun-resorts', true)` },
        { waitFor: `document.body.dataset.panel === 'report' && ${$text('who-name')} === 'Social Media'` },
        { wait: 600 },
        { waitFor: settled },
        { as: `chatAt${w}`, eval: panelBox('#panel') },
        { as: `chatLayout${w}`, eval: layout },
        ...clickOn('#btn-close'),
        { as: `chatClosed${w}`, waitFor: `document.getElementById('panel').getAttribute('aria-hidden') === 'true' && document.body.dataset.panel === '' && document.activeElement?.id === 'home'` },
      );
    }
    steps.push(
      { viewport: { w: 1024, h: 768 } },
      { nav: `${vite.url}/` },
      { waitFor: `!document.getElementById('loading') && !document.getElementById('chips-more').hidden`, timeout: 20000 },
      { wait: 1200 },
      // Tab yang tidak muat dijangkau lewat menu "Lainnya"; Operations ada di sana pada 1024.
      ...clickOn('#chips-more'),
      { as: 'opsInMenu', eval: `Boolean(document.querySelector('#more-menu [data-key="operations-desk"]'))` },
      { as: 'menuOpen', waitFor: `!document.getElementById('more-menu').hidden` },
      { as: 'menuBox', eval: `(() => { const m = document.getElementById('more-menu'); return [...m.querySelectorAll('button')].every((b) => b.scrollWidth <= b.clientWidth) && m.getBoundingClientRect().right <= innerWidth; })()` },
      ...clickOn('#more-menu button[data-key="operations-desk"]'),
      { as: 'opsOpen', waitFor: `!document.getElementById('ops-panel').hidden && ${$text('ops-title')}.startsWith('Briefing') && document.getElementById('more-menu').hidden`, timeout: 8000 },
      { as: 'moreActive', eval: `document.querySelector('#more-menu [data-key="operations-desk"]').getAttribute('aria-pressed') === 'true'` },
      { wait: 600 },
      { waitFor: settled },
      { as: 'opsBox', eval: panelBox('#ops-panel') },
      { viewport: { w: 1440, h: 900 } },
      { wait: 600 },
      { waitFor: settled },
      { as: 'opsBox1440', eval: panelBox('#ops-panel') },
      // Bahas dengan Koordinator membuka Ringkasan dengan konteksnya; briefing Operations tertutup.
      ...clickOn('#ops-report'),
      { as: 'chatOpen', waitFor: `document.body.dataset.panel === 'page' && !document.getElementById('ask').hidden && document.getElementById('ops-panel').hidden && document.getElementById('input').value.includes('Operations')` },
      { wait: 400 },
      { as: 'askLayout', eval: `(() => { const a = document.getElementById('ask').getBoundingClientRect(); return [...document.querySelectorAll('.desk-head, #desk-latest')].every((el) => el.getBoundingClientRect().right <= a.left); })()` },
      { as: 'icons', eval: `[...document.querySelectorAll('.icon-btn svg.ico, #btn-send svg.ico')].map((s) => { const r = s.getBoundingClientRect(); return r.width ? Math.round(r.width) + 'x' + Math.round(r.height) : null; }).filter(Boolean)` },
    );
    const v = (await interact(steps)).named;
    const all = AGENT_COUNT + 1;
    for (const [w] of sizes) {
      for (const key of [`layout${w}`, `chatLayout${w}`]) {
        const l = v[key];
        assert.ok(l, `${key} tidak terbaca`);
        assert.deepEqual(l.pairs, [], `${key}: elemen saling menutupi`);
        assert.deepEqual(l.cut, [], `${key}: teks tab terpotong`);
        assert.equal(l.railOverflow, false, `${key}: rail tab meluap`);
        assert.equal(l.menu.length, all);
        assert.equal(l.moreShown, true);
        assert.equal(l.tags, all, `${key}: semua karakter punya nama`);
        assert.deepEqual(l.named, [], `${key}: nama tampil permanen`);
        assert.deepEqual(l.tagsOut, [], `${key}: nama di luar kanvas`);
        assert.equal(l.room.inside, true, `${key}: ruang terpotong ${JSON.stringify(l.room)}`);
        assert.ok(l.room.fill > 0.8, `${key}: ruang terlalu kecil di kanvas (${l.room.fill.toFixed(2)})`);
        assert.equal(l.pageScroll, false, `${key}: halaman bisa digulir`);
      }
      const r = v[`chatAt${w}`];
      assert.equal(r.overlap, false, `${w}: laporan menutupi area kerja`);
      assert.equal(r.roomInside, true, `${w}: ruang terpotong saat laporan terbuka`);
      assert.deepEqual(r.open, ['#panel']);
      assert.equal(r.close, true);
      assert.equal(v[`chatClosed${w}`], true, `${w}: tombol tutup laporan`);
    }
    assert.ok(v.opsInMenu, 'di 1024 sebagian tab dipindah ke menu Lainnya');
    assert.equal(v.menuOpen, true);
    assert.equal(v.menuBox, true, 'menu Lainnya tidak terpotong');
    assert.equal(v.opsOpen, true, 'Operations dari menu Lainnya membuka briefing');
    assert.equal(v.moreActive, true, 'tombol Lainnya menandai tab aktif yang ada di dalamnya');
    for (const [name, b] of [['panel Operations 1024', v.opsBox], ['panel Operations 1440', v.opsBox1440]]) {
      assert.equal(b.overlap, false, `${name} menutupi area kerja`);
      assert.equal(b.roomInside, true, `${name}: ruang terpotong`);
      assert.equal(b.close, true, `${name} punya tombol tutup berikon`);
      assert.equal(b.open.length, 1, `${name}: lebih dari satu panel terbuka (${b.open})`);
    }
    // Slot kanan yang sama (toleransi 2 px untuk ujung transisi masuk panel laporan).
    for (const k of ['right', 'top', 'width']) assert.ok(Math.abs(v.opsBox1440[k] - v.chatAt1440[k]) <= 2, `panel Operations dan laporan berbeda posisi (${k}: ${v.opsBox1440[k]} vs ${v.chatAt1440[k]})`);
    assert.equal(v.chatOpen, true);
    assert.equal(v.askLayout, true, 'percakapan tidak menutupi laporan');
    assert.ok(v.icons.length >= 4 && v.icons.every((s) => s === '18x18'), `ikon seragam 18px: ${v.icons}`);
  });
  await step('Tanya Koordinator kosong, laporan Reporting, dan kirim tunggal pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const steps = [];
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/?w=${w}` },
        { waitFor: `!document.getElementById('loading') && document.body.dataset.panel === ''`, timeout: 20000 },
        { eval: `(() => { window.sent = []; const send = window.fetch; window.fetch = (url, init) => { if (String(url).includes('/api/chat')) window.sent.push(JSON.parse(init.body)); return send(url, init); }; return true; })()` },
        { as: `header${w}`, eval: `({ text: document.getElementById('topbar').innerText.replace(/\\s+/g, ' ').trim(), alert: !document.getElementById('banner').hidden, input: document.getElementById('input').getBoundingClientRect().width })` },
        ...clickOn('#room'), ...clickOn('#ask-open'),
        ...clickOn('#input'),
        { type: 'Halo Koordinator' },
        { key: 'Enter' }, { key: 'Enter' },
        { as: `reply${w}`, waitFor: `document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)}) && !document.querySelector('.typing')`, timeout: 30000 },
        { as: `single${w}`, eval: `({ sent: window.sent.map((b) => b.agentId).join(), user: document.querySelectorAll('.msg.user').length, activity: document.getElementById('task-activity').hidden })` },
        ...clickOn('#btn-reset'),
        { as: `empty${w}`, eval: `({ messages: document.querySelectorAll('#messages .msg').length, talks: document.querySelectorAll('.talk').length, ready: !document.getElementById('input').disabled })` },
        { eval: `(location.hash = '#reporting-desk/sales-production', true)` },
        { as: `sales${w}`, waitFor: `!document.getElementById('sales-report').hidden && document.body.dataset.panel === 'report' && document.getElementById('ask').hidden`, timeout: 20000 },
        { as: `blocks${w}`, eval: `({ inputs: document.querySelectorAll('#panel textarea').length, properties: document.getElementById('sales-property').length, periods: document.getElementById('sales-period').length, titles: [...document.querySelectorAll('#sales-report h3')].map((h) => h.textContent).join('|'), totals: [...document.querySelectorAll('#sales-report .totals dd')].map((d) => d.textContent).join('|'), empty: document.querySelectorAll('#sales-report .days .empty').length, wide: document.getElementById('sales').scrollWidth > document.getElementById('sales').clientWidth })` },
        { eval: `(() => { window.sent.length = 0; document.getElementById('sales-property').value = 'Canggu'; document.getElementById('sales-period').value = 'minggu lalu'; document.getElementById('sales-form').dispatchEvent(new Event('change')); return true; })()` },
        { as: `changed${w}`, waitFor: `document.getElementById('sales-report').textContent.includes('GRÜN Canggu ·')`, timeout: 20000 },
        { eval: `(document.getElementById('sales-ask').scrollIntoView(), true)` },
        ...clickOn('#sales-ask'),
        { waitFor: `!document.getElementById('ask').hidden && document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)})`, timeout: 30000 },
        { as: `report${w}`, eval: `({ count: window.sent.length, agent: window.sent[0]?.agentId, text: window.sent[0]?.messages.at(-1).content })` },
        { as: `overflow${w}`, eval: `document.documentElement.scrollWidth > innerWidth` },
        { eval: `(() => { localStorage.clear(); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      assert.deepEqual(v[`header${w}`], { text: w > 760 ? 'Grün AI Office Kantor Koordinator Tim' : 'Grün AI Office Kantor Tim', alert: false, input: 0 }, `${w}: kantor tanpa kolom pesan`);
      assert.equal(v[`reply${w}`], true);
      assert.deepEqual(v[`single${w}`], { sent: 'coordinator', user: 1, activity: true }, `${w}: satu kirim, satu permintaan`);
      assert.deepEqual(v[`empty${w}`], { messages: 0, talks: 1, ready: true }, `${w}: percakapan baru`);
      assert.equal(v[`sales${w}`] && v[`changed${w}`], true, `${w}: laporan Sales Production termuat`);
      assert.deepEqual(v[`blocks${w}`], { inputs: 0, properties: 3, periods: 7, titles: 'Pick Up|Fill-up target|Channels|Property × Channel|Price check Google Hotels|Sales by Channels|Day by day|Room Production|On the books|Today, hour by hour', totals: '5|17|Rp2.510.455|Rp147.674', empty: 13, wide: false }, `${w}: blok acuan`);
      assert.deepEqual(v[`report${w}`], { count: 1, agent: 'coordinator', text: 'Tampilkan Sales Production lengkap Canggu minggu lalu.' });
      assert.equal(v[`overflow${w}`], false, `${w}: halaman meluap`);
    }
  });
  await step('LinkedIn di panel kantor: URL lama, akun, Back, refresh, dan klik cepat pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const steps = [];
    const shown = (account) => ({ waitFor: `document.getElementById('linkedin-report').dataset.account === '${account}' && !document.getElementById('linkedin').hidden`, timeout: 20000 });
    const view = `({ hash: location.hash, agent: ${$text('who-name')}, account: document.getElementById('linkedin-account').value, total: ${$text('linkedin-total')}, about: ${$text('linkedin-about')}, fixture: !document.getElementById('linkedin-fixture').hidden, canvas: document.getElementById('scene').getBoundingClientRect().width > 0, frames: document.querySelectorAll('iframe').length })`;
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/api/pilot/linkedin/grun-resorts` },
        shown('grun-resorts'),
        { waitFor: `!document.getElementById('loading')` },
        { as: `old${w}`, eval: view },
        // Kanvas tidak boleh berubah ukuran.
        { eval: `(() => { window.sizes = 0;
          new MutationObserver((list) => { window.sizes += list.length; }).observe(document.getElementById('scene'), { attributes: true, attributeFilter: ['width', 'height'] }); return true; })()` },
        { eval: `(() => { const s = document.getElementById('linkedin-account'); s.value = 'stilt-studios'; s.dispatchEvent(new Event('change')); return true; })()` },
        shown('stilt-studios'),
        { as: `stilt${w}`, eval: view },
        { eval: 'history.back()' },
        shown('grun-resorts'),
        { as: `back${w}`, eval: view },
        { as: `fast${w}`, eval: `(() => { for (const id of ['google-ads', 'coordinator', 'meta-ads', 'social-media']) document.querySelector('#more-menu [data-key="' + id + '"]').click();
          return { hash: location.hash, title: document.querySelector('#desk-reading, #workspace h1') && document.body.dataset.panel, panel: document.getElementById('panel').getAttribute('aria-hidden'), inputs: document.querySelectorAll('#panel textarea').length }; })()` },
        { wait: 300 },
        { as: `sizes${w}`, eval: 'window.sizes' },
        { nav: `${vite.url}/?r=${w}#social-media/linkedin/stilt-studios` },
        shown('stilt-studios'),
        { as: `refresh${w}`, eval: view },
        { eval: `(() => { localStorage.clear(); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      const grun = { hash: '#social-media/linkedin/grun-resorts', agent: 'Social Media', account: 'grun-resorts', total: '300', fixture: true, canvas: true, frames: 0 };
      const stilt = { ...grun, hash: '#social-media/linkedin/stilt-studios', account: 'stilt-studios', total: '100' };
      for (const [key, expected, id] of [['old', grun, '89683553'], ['stilt', stilt, '14539215'], ['back', grun, '89683553'], ['refresh', stilt, '14539215']]) {
        const { about, ...rest } = v[key + w];
        assert.deepEqual(rest, expected, `${key} ${w}`);
        assert.ok(about.includes(id) && about.includes('Format ekspor LinkedIn'), `${key} ${w}: ${about}`);
      }
      assert.deepEqual(v[`fast${w}`], { hash: '#ruang-koordinator/agen/social-media', title: 'page', panel: 'true', inputs: 0 }, `${w}: klik cepat berakhir pada agen terakhir`);
      assert.equal(v[`sizes${w}`], 0, `${w}: kanvas tetap`);
    }
  });
  await step('Halaman Koordinator: Morning Board langsung tampil, lalu Tanya Koordinator dengan streaming, draf, dan kirim tunggal pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    await publish();
    const done = `!document.querySelector('.msg[aria-busy]') && document.getElementById('messages').lastElementChild.textContent.includes(${JSON.stringify(MOCK_REPLY)})`;
    const steps = [];
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/?k=${w}#ruang-koordinator` },
        { waitFor: `!document.getElementById('loading') && !document.getElementById('board-report').hidden`, timeout: 20000 }, { wait: 300 },
        { as: `glance${w}`, eval: `(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); const board = document.getElementById('board-report');
          const closed = board.cloneNode(true); closed.querySelectorAll('.board-detail').forEach((el) => el.remove());
          return { seen: box('.board-main .context').bottom < innerHeight, next: box('.board-item').top < innerHeight, open: board.querySelectorAll('details[open]').length,
            figures: (closed.textContent.match(/17/g) || []).length, topics: [...board.querySelectorAll('[data-topic]')].map((el) => el.dataset.topic).join(),
            tab: document.querySelector('#desk-views [aria-current=page]').textContent, ask: document.getElementById('ask').hidden, saved: localStorage.getItem('grun-ai-office.history.v1') }; })()` },
        // Jawaban dikirim per potongan supaya bubble yang sedang ditulis dapat diperiksa.
        { eval: `(() => { window.sent = 0; window.arrived = [];
          addEventListener('animationstart', (e) => { if (e.animationName === 'arrive') window.arrived.push(e.target.className); }, true);
          const send = window.fetch; window.fetch = async (url, init) => { const res = await send(url, init); if (!String(url).includes('/api/chat')) return res;
            window.sent += 1; const parts = (await res.text()).split('\\n\\n').filter(Boolean);
            return new Response(new ReadableStream({ async start(c) { for (const part of parts) { await new Promise((go) => setTimeout(go, 500)); c.enqueue(new TextEncoder().encode(part + '\\n\\n')); } c.close(); } }), { status: res.status, headers: res.headers }); }; return true; })()` },
        ...clickOn('#ask-open'), ...clickOn('#input'), { type: 'ok' },
        ...clickOn('#ask-close'), ...clickOn('#ask-open'),
        { as: `draft${w}`, eval: `document.getElementById('input').value` },
        ...clickOn('#input'), { key: 'Enter' }, { key: 'Enter' },
        { as: `busy${w}`, waitFor: `(() => { const el = document.querySelector('.msg[aria-busy]'); if (!el || el.querySelector('.typing')) return false; window.writing = el; return true; })()`, timeout: 10000 },
        { as: `half${w}`, eval: `window.writing.textContent.includes(${JSON.stringify(MOCK_REPLY)})` },
        { waitFor: done, timeout: 10000 }, { wait: 300 },
        { as: `talk${w}`, eval: `(() => { const list = document.getElementById('messages').getBoundingClientRect(); const box = (el) => el.getBoundingClientRect(); const user = box(document.querySelector('.msg.user .bubble')); const reply = box(window.writing.querySelector('.bubble'));
          return { same: window.writing === document.getElementById('messages').lastElementChild, sent: window.sent, arrived: window.arrived.join('|'), short: user.width < 60, sides: reply.left < user.left,
            above: reply.bottom < box(document.getElementById('composer')).top }; })()` },
        // Jawaban yang ditunggu tetap datang walaupun percakapannya ditutup.
        ...clickOn('#input'), { type: 'lanjut' }, { key: 'Enter' }, { key: 'Enter' }, ...clickOn('#ask-close'),
        { waitFor: `window.sent === 2 && JSON.parse(localStorage.getItem('grun-ai-office.history.v1')).coordinator.length === 4`, timeout: 10000 },
        { nav: `${vite.url}/?h=${w}#ruang-koordinator` }, { waitFor: `!document.getElementById('loading')`, timeout: 20000 },
        ...clickOn('#ask-open'), { wait: 400 },
        { as: `history${w}`, eval: `({ all: document.querySelectorAll('.msg').length, moving: document.querySelectorAll('.msg.new').length })` },
        // Koneksi putus saat agen lain masih bekerja: aktivitasnya tidak boleh tertinggal di kantor atau di percakapan.
        { eval: `(() => { const send = window.fetch; window.fetch = (url, init) => { if (!String(url).includes('/api/chat')) return send(url, init);
          const task = { id: 'anak', parentTaskId: 'induk', agentId: 'rate-parity', fromAgentId: 'coordinator', state: 'TASK_STATE_WORKING' };
          return Promise.resolve(new Response(new ReadableStream({ async start(c) { for (const sent of [{ ...task, id: 'selesai', agentId: 'revenue-yield', state: 'TASK_STATE_COMPLETED', partial: true }, task]) c.enqueue(new TextEncoder().encode('data: ' + JSON.stringify({ task: sent }) + '\\n\\n')); await new Promise((go) => setTimeout(go, 1500)); c.close(); } }), { status: 200 })); }; return true; })()` },
        ...clickOn('#input'), { type: 'periksa paritas' }, { key: 'Enter' },
        { as: `delegated${w}`, waitFor: `document.querySelector('.say[data-from="rate-parity"]') && !document.getElementById('task-activity').hidden`, timeout: 5000 },
        { waitFor: `document.querySelector('.msg.error')`, timeout: 10000 },
        { as: `dropped${w}`, eval: `({ stuck: document.querySelectorAll('.say[data-from="rate-parity"], .say[data-from="coordinator"]').length, working: document.querySelectorAll('.tag.working').length, activity: !document.getElementById('task-activity').hidden, draft: document.getElementById('input').value })` },
        // Kabar selesai dari agen lain boleh terbaca sebentar, lalu hilang sendiri.
        { as: `quiet${w}`, waitFor: `!document.querySelector('.say')`, timeout: 8000 },
        { eval: `(() => { localStorage.clear(); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      assert.deepEqual(v[`glance${w}`], { seen: true, next: true, open: 0, figures: 1, topics: 'penjualan,b2b,yielding,inap,sosial', tab: 'Ringkasan', ask: true, saved: null }, `${w}: viewport pertama`);
      assert.equal(v[`draft${w}`], 'ok', `${w}: draf bertahan`);
      assert.deepEqual([v[`busy${w}`], v[`half${w}`]], [true, false], `${w}: teks tampil sebelum selesai`);
      assert.deepEqual(v[`talk${w}`], { same: true, sent: 1, arrived: 'msg user new|msg assistant new', short: true, sides: true, above: true }, `${w}: bubble`);
      assert.deepEqual(v[`history${w}`], { all: 4, moving: 0 }, `${w}: riwayat langsung tampil`);
      assert.equal(v[`delegated${w}`], true, `${w}: agen yang mendapat tugas terlihat bekerja`);
      assert.deepEqual(v[`dropped${w}`], { stuck: 0, working: 0, activity: false, draft: 'periksa paritas' }, `${w}: aktivitas hilang setelah koneksi putus`);
      assert.equal(v[`quiet${w}`], true, `${w}: semua bubble hilang sendiri`);
    }
  });
  await step('Briefing pembuka: bubble Koordinator sementara, Ringkasan, rincian, refresh, versi baru, hari baru, dan fokus pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    await publish();
    const ready = `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`;
    const shown = `!document.getElementById('briefing-bubble').hidden`;
    const requests = `performance.getEntriesByType('resource').filter((entry) => entry.name.endsWith('/api/office/briefing')).length`;
    const version = `document.getElementById('board-report').dataset.id`;
    const steps = [];
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } },
        { media: w === 390 ? 'reduce' : 'no-preference' },
        { nav: `${vite.url}/?b=${w}` },
        { as: `bubble${w}`, waitFor: `${ready} && ${shown}`, timeout: 20000 },
        { wait: 500 },
        { as: `place${w}`, eval: `(() => { const b = document.getElementById('briefing-card').getBoundingClientRect(); const t = document.querySelector('.tag[data-agent="coordinator"]').getBoundingClientRect(); const tail = b.left + parseFloat(getComputedStyle(document.getElementById('briefing-bubble')).getPropertyValue('--tail')); return { inside: b.left >= 0 && b.right <= innerWidth && b.top >= 0, above: b.bottom <= t.bottom, tail: Math.abs(tail - (t.left + t.width / 2)) <= 12, /* karakter bisa sedang berjalan */
          text: document.getElementById('briefing-text').textContent, still: parseFloat(getComputedStyle(document.getElementById('briefing-card')).animationDuration) < 0.01 }; })()` },
        // Bubble hilang sendiri; percakapan tidak terbuka dan tidak diisi.
        { as: `gone${w}`, waitFor: `!${shown}`, timeout: 15000 },
        { as: `calm${w}`, eval: `({ panel: document.body.dataset.panel, ask: document.getElementById('ask').hidden, saved: localStorage.getItem('grun-ai-office.history.v1'), requests: ${requests}, overflow: document.documentElement.scrollWidth > innerWidth })` },
        ...clickOn('#room'),
        { as: `items${w}`, eval: `({ id: ${version}, text: document.querySelector('[data-topic="penjualan"]').textContent, wide: document.getElementById('workspace').scrollWidth > document.getElementById('workspace').clientWidth })` },
        ...clickOn('[data-topic="penjualan"] summary'),
        { eval: `(document.querySelector('[data-topic="penjualan"] .link').scrollIntoView({ block: 'center' }), true)` },
        ...clickOn('[data-topic="penjualan"] .link'),
        { as: `detail${w}`, waitFor: `!document.getElementById('sales-report').hidden && !document.getElementById('sales-version').hidden && location.hash.startsWith('#reporting-desk/sales-production/')`, timeout: 8000 },
        { as: `target${w}`, eval: `({ rows: [...document.querySelectorAll('#sales-report .fill-row')].map((row) => row.textContent).join('|'), lines: document.querySelectorAll('#sales-report .days s, #sales-report .track').length, text: document.getElementById('sales-report').textContent })` },
        { as: `nights${w}`, eval: `document.querySelectorAll('#sales-report .totals dd')[1].textContent` },
        // Refresh dan kembali ke kantor tidak mengulang bubble versi yang sama.
        { nav: `${vite.url}/?r=${w}` }, { waitFor: ready, timeout: 20000 }, { wait: 1500 },
        { as: `again${w}`, eval: `({ shown: ${shown}, panel: document.body.dataset.panel, requests: ${requests} })` },
        // Job menerbitkan versi terkoreksi saat kantor terbuka: tab menerimanya tanpa muat ulang atau ketikan.
        { eval: `(() => { fetch('/api/office/briefing', { method: 'POST' }).then(() => { const now = Date.now; Date.now = () => now() + 360000; document.dispatchEvent(new Event('visibilitychange')); }); return true; })()` },
        { as: `pushed${w}`, waitFor: `${shown} && ${version}`, timeout: 8000 },
        { as: `version${w}`, eval: version },
        ...clickOn('#briefing-open'),
        { as: `clicked${w}`, waitFor: `document.body.dataset.panel === 'page' && !${shown}`, timeout: 8000 },
        // Hari WITA berikutnya datang saat manajer mengetik: dashboard berganti versi, fokus dan draf tetap.
        ...clickOn('#ask-open'), ...clickOn('#input'), { type: 'draf manager' },
        { eval: `(() => { const now = Date.now; Date.now = () => now() + 86400000; const send = window.fetch; window.fetch = async (url, init) => { const response = await send(url, init); if (!String(url).endsWith('/api/office/briefing')) return response; const body = await response.json(); const date = new Date(Date.now() + 28800000).toISOString().slice(0, 10); window.nextDay = date; return new Response(JSON.stringify(body).replaceAll(body.date, date)); }; document.dispatchEvent(new Event('visibilitychange')); return true; })()` },
        { as: `next${w}`, waitFor: `window.nextDay && ${version}.startsWith(window.nextDay)`, timeout: 8000 },
        { wait: 1500 },
        { as: `kept${w}`, eval: `({ shown: ${shown}, focus: document.activeElement.id, draft: document.getElementById('input').value, messages: document.querySelectorAll('.msg').length })` },
        { eval: `(() => { localStorage.clear(); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      const fact = '17 room nights';
      assert.equal(v[`bubble${w}`], true, `${w}: bubble muncul tanpa interaksi`);
      const { text, still, ...place } = v[`place${w}`];
      assert.equal(still, w === 390, `${w}: mengikuti prefers-reduced-motion`);
      assert.deepEqual(place, { inside: true, above: true, tail: true }, `${w}: bubble keluar dari Koordinator`);
      assert.equal(v[`gone${w}`], true, `${w}: bubble hanya sementara`);
      assert.deepEqual(v[`calm${w}`], { panel: '', ask: true, saved: null, requests: 1, overflow: false }, `${w}: tidak ada percakapan yang terbuka sendiri`);
      assert.match(v[`items${w}`].id, /^\d{4}-\d{2}-\d{2}\.\d+$/);
      assert.equal(v[`detail${w}`], true, `${w}: rincian versi terbuka`);
      assert.equal(v[`items${w}`].wide, false);
      for (const seen of [text, v[`items${w}`].text]) assert.ok(seen.includes(fact), `${w}: ${seen}`);
      // Data lama terbaca jelas, dan target tidak dihitung tanpa kapasitas resmi.
      assert.equal(text, 'Pick Up terakhir tersedia untuk 22 Desember: 17 room nights. Data hari ini belum tersedia.');
      assert.match(v[`items${w}`].text, /data tanggal booking .*22 Desember 2026.*dimuat 22 Desember 2026 09:00 WITA.*Data usang 8 hari/);
      assert.match(v[`items${w}`].text, /parsial, snapshot v1/);
      assert.match(v[`target${w}`].rows, /^GRÜN Uluwatu17 terjual per hari · tahun lalu 14 · target belum terverifikasi\|/);
      assert.deepEqual([v[`target${w}`].lines, /\b67\b|53,6|80%/.test(v[`target${w}`].text)], [0, false]);
      assert.equal(v[`nights${w}`], '17', `${w}: rincian memakai angka yang sama`);
      assert.deepEqual(v[`again${w}`], { shown: false, panel: '', requests: 1 }, `${w}: refresh tanpa duplikasi`);
      const [before, after] = [v[`items${w}`].id, v[`version${w}`]].map((id) => Number(id.split('.')[1]));
      assert.deepEqual([Boolean(v[`pushed${w}`]), after], [true, before + 1], `${w}: versi baru dari job tampil sendiri`);
      assert.equal(v[`clicked${w}`], true, `${w}: bubble membuka dashboard`);
      assert.equal(v[`next${w}`], true, `${w}: briefing hari berikutnya`);
      assert.deepEqual(v[`kept${w}`], { shown: false, focus: 'input', draft: 'draf manager', messages: 0 }, `${w}: fokus dan draf terjaga`);
    }
  });
  await step('390×844: tidak ada nama permanen dan semua agen dapat dipilih lewat menu Tim', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const tags = `(() => { const on = [...document.querySelectorAll('.tag.on')]; return { count: on.length, named: on.filter((t) => getComputedStyle(t).opacity !== '0').length }; })()`;
    const ids = [...AGENTS.map((agent) => agent.id), 'operations-desk'];
    const v = (await interact([
      { viewport: { w: 390, h: 844 } },
      { nav: `${vite.url}/?tag=1` },
      { waitFor: `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`, timeout: 20000 },
      { wait: 500 },
      { as: 'home', eval: tags },
      ...ids.flatMap((id) => [
        ...clickOn('#chips-more'), ...clickOn(`#more-menu [data-key="${id}"]`),
        { as: id, eval: `({ name: document.querySelector('#more-menu [data-key="${id}"]').textContent, panel: document.body.dataset.panel, where: document.body.dataset.panel === 'ops' ? document.querySelector('#ops-title').textContent : location.hash, pressed: document.querySelector('#more-menu [data-key="${id}"]').getAttribute('aria-pressed') })` },
      ]),
      { wait: 500 },
      { as: 'open', eval: tags },
    ])).named;
    for (const key of ['home', 'open']) assert.deepEqual(v[key], { count: ids.length, named: 0 }, key);
    for (const { id, name } of AGENTS) assert.deepEqual(v[id], { name, panel: 'page', where: id === 'coordinator' ? '#ruang-koordinator' : `#ruang-koordinator/agen/${id}`, pressed: 'true' });
    assert.deepEqual(v['operations-desk'], { name: 'Operations', panel: 'ops', where: 'Briefing Operations', pressed: 'true' });
  });
  await stop(vite);
  await stop(backend);

  // Tahap 3: halaman Koordinator, notifikasi, dan laporan dengan backend Rust dalam mode fixture.
  const PAGE_STEP = 'Halaman Koordinator: Ringkasan, Hasil Agen, Arsip, detail, unduhan, laporan khusus, riwayat, dan notifikasi pada 1366×768 dan 390×844';
  await step(PAGE_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      const nights = produced('GRÜN Uluwatu', wita(-1)).room_nights;
      const idle = `!document.querySelector('#messages [aria-busy]')`;
      const send = (text) => [...clickOn('#input'), { type: text }, { key: 'Enter' }];
      // Elemen yang keluar dari layar, dan navigasi yang tertutup elemen lain.
      const fit = `(() => {
        const shown = (el) => el.getBoundingClientRect().width > 0;
        const all = [...document.querySelectorAll('#topbar button, .desk button, .desk a, .desk summary, .desk .plot, .sheet, #ask button, #composer')].filter((el) => shown(el) && !el.closest('[hidden], #more-menu, #notice-menu'));
        const nav = [...document.querySelectorAll('#home, #room, #chips-more, #notice-button')];
        const page = document.getElementById('workspace');
        return { wide: document.documentElement.scrollWidth - innerWidth, page: page.scrollWidth - page.clientWidth,
          out: all.filter((el) => { const r = el.getBoundingClientRect(); return r.left < 0 || r.right > innerWidth + 0.5; }).map((el) => el.id || el.className || el.textContent),
          covered: nav.filter((el) => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return !el.contains(hit); }).map((el) => el.id || el.textContent) };
      })()`;
      const v = (await interact([
        { viewport: { w: 1366, h: 768 } },
        { nav: `${vite.url}/` },
        { waitFor: `!document.getElementById('gate').hidden`, timeout: 45000 },
        ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' },
        { waitFor: `document.getElementById('gate').hidden` },
        { eval: `(() => { window.saved = []; window.asked = 0; const create = URL.createObjectURL; URL.createObjectURL = (blob) => { saved.push([blob.type, blob.size]); return create(blob); };
          const get = window.fetch; window.fetch = (url, init) => { if (String(url).includes('/api/chat')) window.asked += 1; return get(url, init); }; return true; })()` },
        { as: 'toast', waitFor: `document.querySelector('.toast')`, timeout: 20000 },
        { as: 'toasts', eval: `[...document.querySelectorAll('.toast .notice')].map((el) => ({ id: el.dataset.id, text: el.innerText }))` },
        // Hasil agen yang baru terbit disebut sebentar di atas karakternya.
        { as: 'said', waitFor: `document.querySelector('.say button')`, timeout: 15000 },
        ...clickOn('#notice-button'),
        { waitFor: `document.querySelectorAll('#notice-list .notice').length > 2` },
        { as: 'notices', eval: `({ ids: [...document.querySelectorAll('#notice-list .notice')].map((el) => el.dataset.id), unread: document.querySelectorAll('#notice-list [data-unread=true]').length, badge: ${$text('notice-count')}, toasts: document.querySelectorAll('.toast').length })` },
        // Notifikasi membuka laporannya dan tercatat sudah dibaca.
        { eval: `document.querySelector('#notice-list [data-id^="briefing:"]').click() || true` },
        { as: 'noticeOpened', waitFor: `document.body.dataset.panel === 'page' && /^#ruang-koordinator\\/laporan\\/[\\d.-]+$/.test(location.hash) && document.querySelector('#desk-reading .report-body section')` },
        { as: 'badgeAfter', eval: $text('notice-count') },
        // Ringkasan terisi tanpa satu pun permintaan, dan utuh di layar pertama di samping Morning Board.
        ...clickOn('#room'),
        { as: 'filled', waitFor: `document.querySelector('#desk-latest .report .primary') && !document.getElementById('board-report').hidden`, timeout: 20000 },
        { as: 'desk', eval: `({ asked, ask: document.getElementById('ask').hidden, tab: document.querySelector('#desk-views [aria-current=page]').textContent, shown: ['desk-home', 'desk-agents', 'desk-past', 'desk-reading'].filter((id) => !document.getElementById(id).hidden).join(),
          facts: [...document.querySelectorAll('#desk-latest .facts dt')].map((el) => el.textContent), heads: [...document.querySelectorAll('#desk-latest h4')].map((el) => el.textContent), body: document.querySelectorAll('#desk-latest :is(table, .plot, .report-body)').length, actions: [...document.querySelectorAll('#desk-latest .report-actions button')].map((el) => el.innerText.trim()), frames: document.querySelectorAll('iframe').length })` },
        { as: 'latest', eval: `({ id: document.querySelector('#desk-latest .report').dataset.report, period: document.querySelector('#desk-latest .facts dd').textContent, time: document.querySelectorAll('#desk-latest .facts dd')[1].textContent, status: document.querySelector('#desk-latest .data-status').textContent, kpis: document.querySelectorAll('#desk-latest .kpis dd').length, findings: document.querySelectorAll('#desk-latest .key-findings li').length })` },
        { as: 'first', eval: `(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); const report = box('#desk-latest'), board = box('#board');
          return { zoom: devicePixelRatio, scrolled: document.getElementById('workspace').scrollTop, whole: report.top >= 0 && report.bottom <= innerHeight, beside: board.right <= report.left && Math.abs(board.top - report.top) < 4, actions: box('#desk-latest .report-actions').bottom < innerHeight }; })()` },
        { as: 'fitDesk', eval: fit },
        // Baca laporan membuka analisis, tabel, dan grafiknya; Back kembali ke Ringkasan.
        ...clickOn('#desk-latest .primary'),
        { as: 'read', waitFor: `location.hash.startsWith('#ruang-koordinator/laporan/') && document.querySelector('#desk-reading .report-body .reading') && document.querySelector('#desk-reading table')` },
        { as: 'detail', eval: `({ id: document.querySelector('#desk-reading .report').dataset.report, heads: [...document.querySelectorAll('#desk-reading h4')].map((el) => el.textContent), actions: [...document.querySelectorAll('#desk-reading .report-actions button')].map((el) => el.innerText.trim()), back: document.querySelector('#desk-reading > .link').textContent, home: document.getElementById('desk-home').hidden })` },
        { as: 'fitDetail', eval: fit },
        { eval: `(history.back(), true)` },
        { as: 'returned', waitFor: `location.hash === '#ruang-koordinator' && !document.getElementById('desk-home').hidden && document.getElementById('desk-reading').hidden` },
        // Hasil Agen: satu baris per agen, dibuka di halamannya.
        ...clickOn('#desk-views a:nth-child(2)'),
        { as: 'agents', waitFor: `location.hash === '#ruang-koordinator/agen' && document.querySelectorAll('#desk-agents .row').length && document.getElementById('desk-home').hidden` },
        { as: 'agentRows', eval: `({ rows: document.querySelectorAll('#desk-agents .row').length, quiet: document.querySelectorAll('#desk-agents .idle dd').length, blank: [...document.querySelectorAll('#desk-agents .idle dd')].filter((el) => !el.textContent).length })` },
        { as: 'fitAgents', eval: fit },
        ...clickOn('#desk-agents .row'),
        { as: 'expanded', waitFor: `/^#ruang-koordinator\\/agen\\/[a-z-]+$/.test(location.hash) && document.querySelector('#desk-reading .report-body .reading')` },
        { eval: `(document.querySelector('#desk-reading [data-format=pdf]').click(), document.querySelector('#desk-reading [data-format=html]').click(), true)` },
        { as: 'savedResult', waitFor: `saved.length === 2` },
        ...clickOn('#desk-reading > .link'),
        { as: 'agentsAgain', waitFor: `location.hash === '#ruang-koordinator/agen' && !document.getElementById('desk-agents').hidden` },
        ...clickOn('#desk-views a:first-child'),
        ...clickOn('#ask-open'),
        ...send('Buat laporan Pick Up'),
        { as: 'asked', waitFor: `${idle} && /properti mana/i.test(document.getElementById('messages').innerText)` },
        ...send('Uluwatu kemarin'),
        { as: 'reported', waitFor: `${idle} && document.querySelector('.report-card')`, timeout: 30000 },
        { as: 'report', eval: `(() => { const card = document.querySelector('.report-card'); const message = card.closest('.msg'); return {
          text: message.innerText.includes('Room nights: ${nights}'), example: message.innerText.includes('Data contoh'),
          steps: [...message.querySelectorAll('.trail li span')].map((el) => el.textContent), states: [...message.querySelectorAll('.trail li')].map((el) => el.dataset.state), actions: [...card.querySelectorAll('.report-actions button')].map((el) => el.innerText.trim()) }; })()` },
        { as: 'fitChat', eval: fit },
        // Laporan khusus langsung menjadi laporan terbaru di Ringkasan, tanpa muat ulang.
        { as: 'newest', waitFor: `document.querySelector('#desk-latest .report').dataset.report === document.querySelector('.report-card').dataset.report && document.querySelector('#desk-latest .kpis dd')`, timeout: 10000 },
        { eval: `(document.querySelector('.report-card [data-format=pdf]').click(), document.querySelector('.report-card [data-format=html]').click(), true)` },
        { as: 'saved', waitFor: `saved.length === 4` },
        { as: 'files', eval: 'saved' },
        { eval: `document.querySelector('.report-card .primary').click() || true` },
        { as: 'reading', waitFor: `/^#ruang-koordinator\\/laporan\\/[0-9a-f-]{36}$/.test(location.hash) && document.querySelectorAll('#desk-reading table').length >= 2` },
        // Riwayat yang cukup panjang untuk beberapa halaman arsip.
        { as: 'seeded', eval: `(async () => { for (const property of ['Canggu', 'Uluwatu', 'Canggu', 'Uluwatu']) await (await fetch('/api/chat', { method: 'POST', headers: { 'content-type': 'application/json', 'x-access-code': sessionStorage.getItem('grun-ai-office.code') }, body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Buat laporan Pick Up ' + property + ' kemarin' }] }) })).text(); return true; })()` },
        // Laporan dari luar tab ini tercatat di lonceng sebelum halaman dimuat ulang.
        ...clickOn('#notice-button'),
        { as: 'noticed', waitFor: `document.querySelectorAll('#notice-list [data-id^="laporan:"]').length >= 5` },
        ...clickOn('#notice-button'),
        ...clickOn('#btn-reset'),
        ...send('Buat laporan prioritas B2B'),
        { as: 'second', waitFor: `${idle} && document.querySelector('.report-card')`, timeout: 30000 },
        ...clickOn('#ask-talks'),
        { as: 'talks', eval: `[...document.querySelectorAll('.talk span')].map((el) => el.textContent).join('|')` },
        ...clickOn('#ws-talks .talk'),
        { as: 'restored', waitFor: `document.getElementById('messages').innerText.includes('Uluwatu kemarin') && document.querySelector('.report-card')` },
        ...clickOn('#ask-close'), ...clickOn('#room'),
        // Arsip: per tanggal, lima baris per halaman, dan setiap versi dapat dibuka.
        ...clickOn('#desk-views a:nth-child(3)'),
        { as: 'past', waitFor: `location.hash === '#ruang-koordinator/arsip' && document.querySelectorAll('#desk-past .row').length === 5` },
        { as: 'walk', eval: `(async () => { const pages = []; const next = () => document.querySelector('#desk-past [data-go=next]');
          for (;;) { pages.push({ hash: location.hash, ids: [...document.querySelectorAll('#desk-past .row')].map((el) => el.dataset.report), times: [...document.querySelectorAll('#desk-past time')].map((el) => el.dateTime), days: document.querySelectorAll('#desk-past .day h3').length, text: document.querySelector('#desk-past .pager span').textContent }); if (next().disabled) break; next().click(); }
          const { reports } = await (await fetch('/api/office/feed', { headers: { 'x-access-code': sessionStorage.getItem('grun-ai-office.code') } })).json();
          return { pages, all: reports.map(({ id }) => id) }; })()` },
        { as: 'fitPast', eval: fit },
        { as: 'pagerFocus', eval: `document.activeElement.dataset.go` },
        { eval: `(window.wanted = [...document.querySelectorAll('#desk-past .row')].at(-1).dataset.report, window.from = location.hash, [...document.querySelectorAll('#desk-past .row')].at(-1).click(), true)` },
        { as: 'oldOpened', waitFor: `location.hash.endsWith(wanted) && document.querySelector('#desk-reading .report').dataset.report === wanted && document.querySelector('#desk-reading .report-body section')` },
        ...clickOn('#desk-reading > .link'),
        { as: 'samePage', waitFor: `location.hash === from && !document.getElementById('desk-past').hidden` },
        ...clickOn('#desk-views a:first-child'),
        // Tanya atau revisi membawa laporan yang sedang dibaca.
        ...clickOn('#desk-latest .report-actions .retry:last-child'),
        { as: 'about', waitFor: `!document.getElementById('ask').hidden && /^Tentang laporan .+: $/.test(document.getElementById('input').value) && document.activeElement.id === 'input'` },
        // Revisi dikerjakan dengan cakupan laporan itu, tanpa menyebut jenis atau periodenya lagi.
        { eval: `(window.cards = document.querySelectorAll('.report-card').length, true)` },
        { type: 'jadikan PDF saja' }, { key: 'Enter' },
        { as: 'revised', waitFor: `${idle} && document.querySelectorAll('.report-card').length === cards + 1`, timeout: 30000 },
        { as: 'revision', eval: `({ title: [...document.querySelectorAll('.msg.assistant .bubble')].at(-1).innerText.includes('Prioritas B2B'), files: [...[...document.querySelectorAll('.report-card')].at(-1).querySelectorAll('[data-format]')].map((el) => el.dataset.format) })` },
        ...clickOn('#ask-close'),
        { viewport: { w: 390, h: 844 } }, { wait: 400 },
        { as: 'fitMobile', eval: fit },
        ...clickOn('#desk-views a:nth-child(3)'), { wait: 200 },
        { as: 'fitPastMobile', eval: fit },
        { as: 'pastMobile', eval: `document.querySelectorAll('#desk-past .row').length` },
        ...clickOn('#desk-views a:nth-child(2)'), { wait: 200 },
        { as: 'fitAgentsMobile', eval: fit },
        ...clickOn('#desk-views a:first-child'),
        { eval: `(document.querySelector('#desk-latest .primary').scrollIntoView({ block: 'center' }), true)` },
        ...clickOn('#desk-latest .primary'),
        { waitFor: `document.querySelector('#desk-reading .report-body .reading')` },
        { as: 'fitDetailMobile', eval: fit },
        ...clickOn('#ask-open'), { wait: 300 },
        { as: 'fitAsk', eval: fit },
        // Muat ulang: kejadian yang sama tidak muncul lagi sebagai popup atau bubble.
        { nav: `${vite.url}/?ulang=1` },
        { as: 'again', waitFor: `!document.getElementById('loading') && document.querySelectorAll('#notice-list .notice').length > 2`, timeout: 30000 },
        { wait: 2500 },
        { as: 'repeat', eval: `document.querySelectorAll('.toast, .say').length` },
      ])).named;
      for (const key of ['toast', 'said', 'noticeOpened', 'filled', 'read', 'returned', 'agents', 'expanded', 'savedResult', 'agentsAgain', 'asked', 'reported', 'newest', 'saved', 'reading', 'seeded', 'noticed', 'second', 'restored', 'past', 'oldOpened', 'samePage', 'about', 'revised', 'again']) assert.equal(v[key], true, key);
      const toasts = [v.toasts].flat();
      assert.ok(toasts.length >= 1 && toasts.length <= 2 && toasts.every(({ id }) => !id.startsWith('briefing:')), JSON.stringify(toasts));
      assert.match(toasts[0].text, /Prioritas tinggi.*WITA[\s\S]*Belum dibaca/);
      assert.equal(new Set(v.notices.ids).size, v.notices.ids.length, 'notifikasi berulang');
      assert.deepEqual([v.notices.badge, v.notices.toasts], [String(v.notices.unread), 0]);
      assert.equal(Number(v.badgeAfter), v.notices.unread - 1, 'yang dibuka tercatat dibaca');
      assert.deepEqual(v.desk, { asked: 0, ask: true, tab: 'Ringkasan', shown: 'desk-home', facts: ['Periode', 'Diperbarui', 'Sumber'], heads: ['Temuan penting'], body: 0, actions: ['Baca laporan', 'Unduh PDF', 'Unduh HTML', 'Tanya atau revisi'], frames: 0 });
      assert.match(v.latest.time, /^Terbit .*\d{2}\.\d{2} WITA/);
      assert.match(v.latest.status, /^Data (lengkap|parsial)/);
      assert.ok(v.latest.period && v.latest.kpis > 0 && v.latest.findings > 0, JSON.stringify(v.latest));
      assert.deepEqual(v.first, { zoom: 1, scrolled: 0, whole: true, beside: true, actions: true }, 'laporan terbaru terlihat tanpa menggulir');
      assert.ok(['Analisis', 'Rekomendasi', 'Sumber dan proses'].every((name) => v.detail.heads.includes(name)), v.detail.heads.join());
      assert.deepEqual([v.detail.id, v.detail.actions, v.detail.back, v.detail.home], [v.latest.id, ['Unduh PDF', 'Unduh HTML', 'Tanya atau revisi'], 'Kembali ke Ringkasan', true]);
      assert.deepEqual([v.agentRows.rows + v.agentRows.quiet, v.agentRows.blank], [AGENT_COUNT - 1, 0]);
      const { pages, all } = v.walk;
      assert.ok(pages.length > 1 && pages.every(({ ids, days }) => ids.length >= 1 && ids.length <= 5 && days >= 1), JSON.stringify(pages));
      assert.deepEqual(pages.flatMap(({ ids }) => ids), all, 'arsip memuat semua versi, sekali');
      assert.deepEqual(pages.map(({ hash }) => hash), pages.map((_, at) => `#ruang-koordinator/arsip${at ? `/${at + 1}` : ''}`));
      const times = pages.flatMap((page) => page.times);
      assert.deepEqual(times, [...times].sort().reverse(), 'arsip menurut waktu');
      assert.equal(pages.at(-1).text.split(' dari ')[1], String(all.length));
      assert.equal(v.pagerFocus, 'prev', 'fokus tetap di tombol halaman');
      assert.equal(v.pastMobile, 5);
      assert.deepEqual(v.report.steps, ['Koordinator', 'Revenue & Yield', 'Validasi Rust', 'Reporting Desk']);
      assert.ok(v.report.states.every((state) => state === 'COMPLETED'), v.report.states.join());
      assert.ok(v.report.text && v.report.example, JSON.stringify(v.report));
      assert.deepEqual(v.report.actions, ['Buka laporan', 'Unduh PDF', 'Unduh HTML']);
      assert.deepEqual(v.files.map(([type]) => type.split(';')[0]).sort(), ['application/pdf', 'application/pdf', 'text/html', 'text/html']);
      assert.ok(v.files.every(([, size]) => size > 3000));
      assert.equal(v.talks, 'Buat laporan Pick Up');
      for (const key of ['fitDesk', 'fitDetail', 'fitAgents', 'fitPast', 'fitChat', 'fitMobile', 'fitPastMobile', 'fitAgentsMobile', 'fitDetailMobile', 'fitAsk']) assert.deepEqual(v[key], { wide: 0, page: 0, out: [], covered: [] }, key);
      assert.deepEqual(v.revision, { title: true, files: ['pdf'] }, 'revisi membawa konteks laporan');
      assert.equal(v.repeat, 0, 'popup atau bubble lama muncul lagi setelah muat ulang');
      assert.equal(office.state.luna, 0, 'laporan dikirim ke Luna');
    } finally {
      await stop(vite);
      await office.stop();
    }
  });
} catch (error) {
  results.push({ name: 'Persiapan', status: 'gagal', note: error.message });
  console.log(`✖ Persiapan — ${error.message}`);
} finally {
  await cleanup();
}

const failed = results.filter((r) => r.status === 'gagal').length;
console.log(`\n${results.length - failed} dari ${results.length} langkah tidak gagal · ${info.visual.sha.slice(0, 7)}${info.visual.dirty ? ' + perubahan lokal' : ''} · Node ${info.node}`);
process.exit(failed ? 1 : 0);
