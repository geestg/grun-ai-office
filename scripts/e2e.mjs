// E2E layout dan interaksi dengan backend Node pembanding dan fixture sintetis.
// Semua keluaran ada di satu direktori sementara di luar repo, yang dihapus saat selesai, gagal, atau dihentikan.
import assert from 'node:assert/strict';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, cp, mkdir, mkdtemp, readFile, readdir, rm, symlink, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { randomInt, randomUUID } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { AGENTS } from '../shared/roster.js';
import { MOCK_REPLY } from '../test/visual-server/mock-luna.mjs';
import { PRICES, writeNights, writePrices } from '../test/support/hotels.js';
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
    // Klien Vite ikut disajikan ke browser, dan dari checkout di bawah .local-work ia ditolak fs.deny.
    if (name === 'vite') await cp(path.join(modules, name), path.join(root, 'node_modules', name), { recursive: true });
    else if (!name.startsWith('.vite')) await symlink(path.join(modules, name), path.join(root, 'node_modules', name));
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
  const child = run(process.execPath, [path.join(root, 'node_modules/vite/bin/vite.js'), '--port', String(port), '--strictPort'], {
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
// Program Windows biasanya dijalankan kernel lewat pendaftaran WSLInterop. Pendaftaran itu kadang hilang setelah WSL
// dimulai ulang, lalu berkas .exe terbaca sebagai skrip shell. /init adalah penerjemah yang sama, dipanggil langsung.
const registered = ['WSLInterop', 'WSLInterop-late'].some((name) => existsSync(`/proc/sys/fs/binfmt_misc/${name}`));
const native = (command, args) => (command.endsWith('.exe') && !registered && existsSync('/init') ? ['/init', [command, ...args]] : [command, args]);
const windowsPath = (p) => execFileSync('wslpath', ['-w', p], { encoding: 'utf8' }).trim();
const bodyAttr = (html, attr) => new RegExp(`<body[^>]*${attr}="([^"]*)"`).exec(html)?.[1];

// ---------- langkah interaktif (klik, keyboard, ketik) lewat CDP ----------
// Di WSL, Chrome Windows dikendalikan oleh scripts/cdp-runner.ps1 di Windows; port debug hanya di 127.0.0.1 Windows.
const powershell = '/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe';
const canInteract = (bin) => bin?.endsWith('.exe') && existsSync(powershell);
let runCount = 0;
const profiles = new Set(); // profil Chrome Windows yang runner-nya belum selesai
// Hanya menghentikan Chrome yang memakai profil sementara bernama acak ini.
function dropProfile(name) {
  spawnSync(...native(powershell, ['-NoProfile', '-NonInteractive', '-Command', `
    Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" | Where-Object { $_.CommandLine -like '*${name}*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    $dir = Join-Path $env:TEMP '${name}'
    for ($i = 0; $i -lt 20 -and (Test-Path $dir); $i++) { Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 250 }`]),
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
  const runner = spawn(...native(powershell, ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
    windowsPath(path.join(root, 'scripts/cdp-runner.ps1')), '-Steps', windowsPath(stepsFile), '-Out', windowsPath(outFile), '-ProfileName', profile, '-FailFast']),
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
  const broken = results.find((r) => r.error || (r.kind === 'waitFor' && !r.value));
  if (broken) {
    const { as, ...step } = steps[broken.step - 1] || {};
    throw new Error(`langkah browser ${broken.step} gagal: ${as || ''} ${broken.error || 'syarat tidak terpenuhi'} · ${JSON.stringify(step).slice(0, 300)}`);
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
// Kontrol rincian yang sudah dihapus: tabel, metodologi, data belum tersedia, sumber, riwayat versi, dan panelnya.
const extras = `document.querySelectorAll('#reader :is(.detail, .detail-bar, .detail-pane, .gaps, details, table, [role=tab], [data-focus^=rincian], [aria-controls=detail-pane])').length`;
const PAGE_STEP = 'Halaman Koordinator satu layar: panel laporan, Hasil agen, Arsip, unduhan, laporan khusus, riwayat, dan notifikasi pada 1366×768 dan 390×844';
const DOOR_STEP = 'Satu pintu: karakter, menu Tim, bubble, notifikasi, dan alamat lama membuka konteksnya di Koordinator, tanpa panel di Kantor';
const PICK_STEP = 'Satu halaman: memilih fungsi dan versi arsip mengganti laporan utama di tempat, fokus kembali setelah panel ditutup, pada 1366×768 dan 390×844';
const SOCIAL_STEP = 'Social Media: LinkedIn sebagai kanal, filter platform, brand, dan periode, tautan lama, muat ulang, dan unduhan pada 1366×768 dan 390×844';
const PRICE_STEP = 'Kalender harga 90 malam: memilih malam mengganti harga penjual di area laporan yang sama, dengan tetikus, keyboard, filter, dan unduhan pada 1366×768, 1920×1080, dan 390×844';
const CONTEXT_STEP = 'Tanya Koordinator mengikuti laporan aktif: modul, filter, versi, draf manajer, dan konteks yang dilepas pada 1366×768 dan 390×844';
const MOTION_STEP = 'Gerak dan tampilan: digit bergulir, kartu ke panel, gulir halus, kaca, prefers-reduced-motion, kontras, dan skala huruf';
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
  // Langkah halaman Koordinator memakai biner Rust. Dibangun di sini supaya tidak pernah memakai biner lama.
  if ([PAGE_STEP, DOOR_STEP, PICK_STEP, PRICE_STEP, SOCIAL_STEP, CONTEXT_STEP, MOTION_STEP].some((name) => only.test(name))) {
    const cargo = spawnSync('cargo', ['build', '--locked', '--manifest-path', path.join(repo, 'backend/Cargo.toml')], { encoding: 'utf8' });
    if (cargo.status !== 0) throw new Error(`cargo build gagal: ${(cargo.stderr || cargo.error?.message || '').slice(-300)}`);
  }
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
      ...clickOn('#room'),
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
    const child = spawn(process.execPath, ['--test', '--test-reporter=tap', 'test/backend-contract.test.js', 'test/floors.test.js', 'test/layout.test.js'], {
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
  // DOM halaman setelah dimuat. Lewat CDP: Chrome --dump-dom macet di WSL ini, juga untuk halaman kosong.
  const dom = async (hash) => (await interact([
    { viewport: { w: 1440, h: 900 } },
    { nav: `${vite.url}/${hash}` },
    { waitFor: `document.body.dataset.view && document.body.dataset.panel !== undefined && !document.getElementById('loading')`, timeout: 45000 },
    { wait: 1000 },
    { as: 'html', eval: 'document.documentElement.outerHTML' },
  ])).named.html;
  // Soket keep-alive bisa sudah ditutup server saat POST dikirim.
  const publish = async () => {
    const post = () => fetch(`${backend.url}/api/office/briefing`, { method: 'POST' });
    assert.equal((await post().catch(post)).status, 200);
  };
  await step('Kantor satu ruang: 9 agen Sales + Operations, tanpa tampilan lantai atau panel Laporan Ruang', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const html = await dom('');
    assert.equal(bodyAttr(html, 'data-view'), 'office');
    assert.equal(bodyAttr(html, 'data-panel'), '', 'tidak ada panel yang terbuka saat awal');
    assert.equal(bodyAttr(html, 'data-floor'), undefined, 'tidak ada lantai');
    for (const gone of ['floor-focus', 'floor-label', 'room-label', 'chip-group', 'Fokus lantai', 'Lantai 1', 'Lantai 2', 'floor-report', 'report-open']) {
      assert.ok(!html.includes(gone), `sisa tampilan dua lantai: ${gone}`);
    }
    // Satu tombol per karakter (9 agen + Operations) dan satu baris pemantau di menu Tim, tanpa label ruang.
    for (const id of [...AGENTS.map((agent) => agent.id), 'operations-desk']) assert.equal(html.split(`data-agent="${id}"`).length - 1, 2, id);
    assert.equal(new Set(html.match(/data-agent="[^"]+"/g) || []).size, 10);
    assert.doesNotMatch(html, /id="(?:report-panel|report-btn|room-chat)"/);
    assert.doesNotMatch(html, /id="(?:panel|ops-panel|ops-tag|briefing-bubble)"/, 'panel lama sudah dihapus');
  });
  await step('Navigasi: #lantai-2 dialihkan ke tampilan biasa, #coordinator membuka dashboard tanpa percakapan', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const lift = await dom('#lantai-2');
    assert.equal(bodyAttr(lift, 'data-panel'), '', '#lantai-2 tidak membuka panel apa pun');
    const html = await dom('#coordinator');
    assert.equal(bodyAttr(html, 'data-panel'), 'page');
    assert.match(html, /<aside id="ask"[^>]*hidden/, 'percakapan hanya terbuka bila dipilih');
    assert.equal((html.match(/<textarea/g) || []).length, 1, 'hanya Koordinator yang punya kolom pesan');
  });
  await step('Karakter: klik agen yang menganggur tanpa bubble, hanya Koordinator membuka Workspace, Tanya Koordinator menjawab', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const body = (id) => `(() => { const t = document.querySelector('.tag[data-agent="${id}"]'); return { x: +t.dataset.bodyX, y: +t.dataset.bodyY }; })()`;
    const waves = (id) => `Number(document.querySelector('.tag[data-agent="${id}"]').dataset.waves || 0)`;
    // karakter duduk di mejanya, kamera tidak sedang beranimasi, dan titik kliknya jatuh di kanvas
    const still = (id) => `['seated', 'stretch'].includes(document.querySelector('.tag[data-agent="${id}"]').dataset.action) && document.getElementById('stage').dataset.settled === '1' && document.elementFromPoint(+document.querySelector('.tag[data-agent="${id}"]').dataset.bodyX, +document.querySelector('.tag[data-agent="${id}"]').dataset.bodyY)?.id === 'scene'`;
    // Nama yang benar-benar terlihat di kantor.
    const names = `[...document.querySelectorAll('.tag')].filter((t) => getComputedStyle(t).opacity !== '0').map((t) => t.dataset.agent).join()`;
    // Kantor tetap Kantor: halaman, alamat, laporan, dan percakapan tidak berubah.
    const office = `document.body.dataset.panel === '' && location.hash === '' && document.getElementById('workspace').hidden && document.getElementById('reader').hidden && document.getElementById('ask').hidden`;
    // Tanpa pekerjaan yang berjalan, klik hanya disambut lambaian: tidak ada bubble dan Kantor tidak berpindah.
    const told = (id) => `({ office: ${office}, bubbles: document.querySelectorAll('.say[data-from="${id}"], .say.info').length, idle: document.body.innerText.includes('Siaga') })`;
    const others = [...AGENTS.map((agent) => agent.id).filter((id) => id !== 'coordinator'), 'operations-desk'];
    const visit = (id) => [
      { waitFor: still(id), timeout: 60000 }, { as: `before-${id}`, eval: waves(id) }, { clickAt: body(id) },
      { waitFor: `${waves(id)} > 0`, timeout: 5000 }, { wait: 300 },
      { as: `told-${id}`, eval: told(id) }, { as: `after-${id}`, eval: waves(id) },
    ];
    const v = (await interact([
      { viewport: { w: 1440, h: 900 } },
      { nav: `${vite.url}/#lantai-2` },
      { as: 'ready', waitFor: `!document.getElementById('loading') && document.querySelector('.tag[data-agent="operations-desk"]').dataset.bodyX && document.querySelector('#stage').dataset.roomFit`, timeout: 20000 },
      { as: 'hash', eval: 'location.hash' },
      { waitFor: still('operations-desk'), timeout: 60000 },
      { as: 'named', eval: names },
      { as: 'signs', eval: `'signs' in document.getElementById('stage').dataset` },
      { moveTo: body('operations-desk') },
      { as: 'hovered', waitFor: `${names} === 'operations-desk'`, timeout: 5000 },
      { moveTo: `({ x: 4, y: 4 })` },
      { as: 'unhovered', waitFor: `${names} === ''`, timeout: 5000 },
      ...others.flatMap(visit),
      { as: 'still', eval: office },
      // Keyboard: Tab mencapai karakter, namanya terlihat, dan Enter berlaku sama seperti klik.
      { moveTo: `({ x: 4, y: 4 })` },
      { eval: `(document.activeElement.blur(), document.querySelector('.tag[data-agent="coordinator"]').focus(), true)` },
      { key: 'Tab' },
      { as: 'focused', waitFor: `document.activeElement.matches('.tag') && document.activeElement.dataset.agent !== 'coordinator' && ${names} === document.activeElement.dataset.agent`, timeout: 5000 },
      { eval: `(window.greeted = Number(document.activeElement.dataset.waves || 0), true)` },
      { key: 'Enter' },
      { as: 'focusTold', waitFor: `${office} && Number(document.activeElement.dataset.waves || 0) === greeted + 1 && !document.querySelector('.say.info')`, timeout: 5000 },
      { moveTo: `({ x: 4, y: 4 })` },
      { waitFor: still('coordinator'), timeout: 60000 }, { clickAt: body('coordinator') },
      { as: 'workspace', waitFor: `document.body.dataset.panel === 'page' && location.hash === '#ruang-koordinator' && document.getElementById('ask').hidden && document.getElementById('reader').hidden`, timeout: 8000 },
      { as: 'noBubble', eval: `!document.querySelector('.say.info')` },
      ...clickOn('#ask-open'),
      ...clickOn('#input'),
      { type: 'Ringkas laporan demo Sales.' },
      { key: 'Enter' },
      { as: 'reply', waitFor: `document.getElementById('messages').textContent.includes(${JSON.stringify(MOCK_REPLY)})`, timeout: 30000 },
      { key: 'Escape' },
      { as: 'chatClosed', waitFor: `document.getElementById('ask').hidden && document.body.dataset.panel === 'page' && document.activeElement.id === 'ask-open'` },
      ...clickOn('#home'),
      { waitFor: `document.body.dataset.panel === ''` },
      // Karakter sesekali berjalan ke coffee bar atau meja rapat lalu kembali.
      { as: 'walking', waitFor: `[...document.querySelectorAll('.tag[data-agent]')].some((t) => ['out', 'pause', 'back'].includes(t.dataset.action))`, timeout: 60000 },
      { as: 'awayMax', eval: `[...document.querySelectorAll('.tag[data-agent]')].filter((t) => ['rising', 'out', 'pause', 'back', 'sitting'].includes(t.dataset.action)).length` },
    ])).named;
    assert.equal(v.ready, true, 'kantor tidak siap');
    assert.equal(v.hash, '', '#lantai-2 dialihkan ke tampilan biasa');
    assert.deepEqual([v.named, v.signs], ['', false], 'tidak ada nama atau papan permanen di kantor');
    assert.deepEqual([v.hovered, v.unhovered], [true, true], 'nama hanya tampil selama karakternya diarahkan kursor');
    for (const id of others) {
      assert.deepEqual(v[`told-${id}`], { office: true, bubbles: 0, idle: false }, `klik ${id} saat menganggur`);
      assert.equal(v[`after-${id}`], v[`before-${id}`] + 1, `${id} melambai saat diklik`);
    }
    assert.equal(v.still, true, 'Kantor tidak berpindah');
    assert.deepEqual([v.focused, v.focusTold], [true, true], 'nama tampil saat fokus; Enter sama dengan klik');
    assert.deepEqual([v.workspace, v.noBubble], [true, true], 'klik Koordinator membuka Workspace');
    assert.equal(v.reply, true, 'jawaban Koordinator tampil di UI');
    assert.equal(v.chatClosed, true, 'Escape menutup percakapan dan fokus kembali ke tombolnya');
    assert.equal(v.walking, true, 'tidak ada karakter yang berjalan dalam 60 detik');
    assert.ok(v.awayMax <= 2, `terlalu banyak karakter meninggalkan meja: ${v.awayMax}`);
  });
  await step('Satu layar 1366/1440/1920: ruang utuh, tidak bertumpuk, tab tidak terpotong, percakapan tidak menutupi laporan', async () => {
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
      const named = { brand: '.brand', home: '#home', more: '#chips-more', stage: '#stage' };
      const boxes = Object.entries(named).map(([k, s]) => { const el = q(s); const vis = el && getComputedStyle(el).visibility !== 'hidden'; return [k, k === 'stage' ? stage : vis ? box(el) : null]; }).filter(([, b]) => b);
      const pairs = [];
      boxes.forEach(([ka, a], i) => boxes.slice(i + 1).forEach(([kb, b]) => { if (hit(a, b)) pairs.push(ka + '/' + kb); }));
      // tab: tidak ada yang terpotong; yang tidak muat ada di menu "Lainnya"
      const rail = q('#topbar nav'), chips = all('#topbar nav > button, #chips-more');
      const shown = chips.filter((b) => !b.hidden);
      const cut = shown.filter((b) => b.scrollWidth > b.clientWidth || !inside(box(b), box(rail))).map((b) => b.textContent);
      const tags = all('.tag.on');
      return {
        pairs, cut, railOverflow: rail.scrollWidth > rail.clientWidth,
        hiddenChips: chips.filter((b) => b.hidden).map((b) => b.textContent), menu: all('#more-menu .member').map((b) => b.dataset.agent), moreShown: !q('#chips-more').hidden,
        tags: tags.length, named: tags.filter((t) => getComputedStyle(t).opacity !== '0').map((t) => t.dataset.agent), tagsOut: tags.filter((t) => !inside(box(t), stage)).map((t) => t.dataset.agent),
        room: { l, t, r, b, w, h, inside: l >= 0 && t >= 0 && r <= w && b <= h, fill: Math.max((r - l) / w, (b - t) / h) },
        pageScroll: document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight,
      };
    })()`;
    const settled = `document.getElementById('stage').dataset.settled === '1'`;
    const steps = [];
    for (const [w, h] of sizes) {
      steps.push(
        { viewport: { w, h } },
        { nav: `${vite.url}/` },
        { waitFor: `!document.getElementById('loading') && document.getElementById('stage').dataset.roomFit`, timeout: 20000 },
        { wait: 2500 },
        { waitFor: settled },
        { as: `layout${w}`, eval: layout },
      );
    }
    steps.push(
      { viewport: { w: 1024, h: 768 } },
      { nav: `${vite.url}/` },
      { waitFor: `!document.getElementById('loading') && !document.getElementById('chips-more').hidden`, timeout: 20000 },
      { wait: 1200 },
      // Menu Tim memantau semua agen; barisnya bukan tombol.
      ...clickOn('#chips-more'),
      { as: 'menuOpen', waitFor: `!document.getElementById('more-menu').hidden` },
      { wait: 400 },
      { as: 'menuBox', eval: `(() => { const m = document.getElementById('more-menu'); return [...m.querySelectorAll('.member > *')].every((b) => b.scrollWidth <= b.clientWidth + 1) && m.getBoundingClientRect().right <= innerWidth; })()` },
      ...clickOn('#more-menu .member[data-agent="operations-desk"]'), { wait: 400 },
      { as: 'menuOnly', eval: `document.body.dataset.panel === '' && location.hash === '' && !document.getElementById('more-menu').hidden && !document.querySelector('#more-menu :is(button, a)')` },
      { key: 'Escape' },
      { viewport: { w: 1440, h: 900 } }, { wait: 600 },
      ...clickOn('#room'), ...clickOn('#ask-open'),
      { as: 'chatOpen', waitFor: `document.body.dataset.panel === 'page' && !document.getElementById('ask').hidden` },
      // Kolom laporan bergeser memberi tempat. Di mesin yang sibuk gerakannya bisa lebih dari satu detik, jadi yang ditunggu selesainya.
      { as: 'slid', waitFor: `(() => { const main = document.getElementById('desk-main'); return document.body.classList.contains('asking') && !main.getAnimations().length && !main.style.transform; })()`, timeout: 8000 },
      { as: 'askLayout', eval: `(() => { const a = document.getElementById('ask').getBoundingClientRect(); return [...document.querySelectorAll('.desk-head, #desk-latest')].every((el) => { const r = el.getBoundingClientRect(); return r.right <= a.left || r.bottom <= a.top; }); })()` },
      { as: 'icons', eval: `[...document.querySelectorAll('svg.ico')].filter((s) => s.checkVisibility()).map((s) => { const r = s.getBoundingClientRect(); return r.width ? Math.round(r.width) + 'x' + Math.round(r.height) : null; }).filter(Boolean)` },
    );
    const v = (await interact(steps)).named;
    const all = AGENT_COUNT + 1;
    for (const [w] of sizes) {
      for (const key of [`layout${w}`]) {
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
    }
    assert.equal(v.menuOpen, true);
    assert.equal(v.slid, true, 'kolom laporan selesai bergeser');
    assert.equal(v.menuBox, true, 'menu Tim tidak terpotong');
    assert.equal(v.menuOnly, true, 'menu Tim hanya memantau');
    assert.equal(v.chatOpen, true);
    assert.equal(v.askLayout, true, 'percakapan tidak menutupi laporan');
    assert.ok(v.icons.length >= 4 && v.icons.every((s) => s === '16x16'), `ikon seragam 16px: ${v.icons}`);
  });
  await step('Tanya Koordinator kosong dan kirim tunggal pada 1366×768 dan 390×844', async () => {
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
      assert.equal(v[`overflow${w}`], false, `${w}: halaman meluap`);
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
        { waitFor: `!document.getElementById('loading') && !document.getElementById('board-report').hidden`, timeout: 45000 }, { wait: 300 },
        { as: `glance${w}`, eval: `(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); const board = document.getElementById('board-report'), page = document.getElementById('workspace');
          return { seen: ${w} === 390 || box('.board-main .context').bottom < innerHeight, order: box('#desk-latest').top < innerHeight / 2, next: ${w} === 390 || [...board.querySelectorAll('.board-item, .board-foot')].every((el) => el.getBoundingClientRect().bottom <= innerHeight), scroll: ${w} === 390 ? 0 : page.scrollHeight - page.clientHeight,
            figures: (board.innerText.match(/17/g) || []).length, topics: [...board.querySelectorAll('section[data-function]')].map((el) => el.dataset.function).join(), names: [...board.querySelectorAll('h3')].map((el) => el.textContent).join(),
            tabs: document.querySelectorAll('.desk [aria-current]').length, ask: document.getElementById('ask').hidden, saved: localStorage.getItem('grun-ai-office.history.v1') }; })()` },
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
        // Selama bekerja, bubble dan menu Tim menyebut pekerjaan yang sama; yang tidak bekerja hanya namanya.
        { as: `busyTeam${w}`, eval: `(() => { document.getElementById('chips-more').click(); const rows = [...document.querySelectorAll('#more-menu .member')].filter((row) => !row.querySelector('.work').hidden).map((row) => [row.dataset.agent, row.querySelector('.work').textContent]); const said = document.querySelector('.say[data-from="rate-parity"] .work').textContent; document.getElementById('chips-more').click(); return { rate: rows.find(([id]) => id === 'rate-parity')?.[1] === said, others: rows.filter(([id]) => !['rate-parity', 'coordinator'].includes(id)).length }; })()` },
        { waitFor: `document.querySelector('.msg.error')`, timeout: 10000 },
        { as: `dropped${w}`, eval: `({ stuck: document.querySelectorAll('.say[data-from="rate-parity"], .say[data-from="coordinator"]').length, working: document.querySelectorAll('.tag.working').length, activity: !document.getElementById('task-activity').hidden, draft: document.getElementById('input').value })` },
        // Pekerjaan yang selesai tidak meninggalkan kabar di kantor.
        { as: `quiet${w}`, eval: `!document.querySelector('.say')` },
        // Jawaban selesai, tetapi kabar penutup dari agen lain tidak pernah datang.
        { eval: `(() => { const send = window.fetch; window.fetch = (url, init) => { if (!String(url).includes('/api/chat')) return send(url, init);
          const task = { id: 'anak-2', parentTaskId: 'induk-2', agentId: 'rate-parity', fromAgentId: 'coordinator', state: 'TASK_STATE_WORKING' };
          return Promise.resolve(new Response(new ReadableStream({ async start(c) { const put = (value) => c.enqueue(new TextEncoder().encode('data: ' + JSON.stringify(value) + '\\n\\n')); put({ task }); await new Promise((go) => setTimeout(go, 1200)); put({ t: 'Paritas aman.' }); put({ done: true }); c.close(); } }), { status: 200 })); }; return true; })()` },
        ...clickOn('#input'), { key: 'Enter' },
        { as: `handed${w}`, waitFor: `document.querySelector('.say[data-from="rate-parity"]') && document.querySelector('.tag[data-agent="rate-parity"].working')`, timeout: 5000 },
        { waitFor: `document.getElementById('messages').lastElementChild.textContent.includes('Paritas aman.')`, timeout: 10000 },
        { as: `finished${w}`, eval: `({ stuck: document.querySelectorAll('.say[data-from="rate-parity"]').length, working: document.querySelectorAll('.tag.working').length, activity: !document.getElementById('task-activity').hidden })` },
        { eval: `(() => { localStorage.clear(); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      assert.deepEqual(v[`glance${w}`], { seen: true, next: true, order: true, scroll: 0, figures: 1, topics: 'sales-pick-up,b2b-mail,pricing-yielding', names: 'Sales & Pick Up,B2B,Pricing & Yielding', tabs: 0, ask: true, saved: null }, `${w}: viewport pertama`);
      assert.equal(v[`draft${w}`], 'ok', `${w}: draf bertahan`);
      assert.deepEqual([v[`busy${w}`], v[`half${w}`]], [true, false], `${w}: teks tampil sebelum selesai`);
      assert.deepEqual(v[`talk${w}`], { same: true, sent: 1, arrived: 'msg user new|msg assistant new', short: true, sides: true, above: true }, `${w}: bubble`);
      assert.deepEqual(v[`history${w}`], { all: 4, moving: 0 }, `${w}: riwayat langsung tampil`);
      assert.equal(v[`delegated${w}`], true, `${w}: agen yang mendapat tugas terlihat bekerja`);
      assert.deepEqual(v[`dropped${w}`], { stuck: 0, working: 0, activity: false, draft: 'periksa paritas' }, `${w}: aktivitas hilang setelah koneksi putus`);
      assert.equal(v[`quiet${w}`], true, `${w}: tidak ada bubble setelah pekerjaannya selesai`);
      assert.deepEqual(v[`busyTeam${w}`], { rate: true, others: 0 }, `${w}: menu Tim menyebut progres yang bekerja saja`);
      assert.equal(v[`handed${w}`], true, `${w}: agen kedua terlihat bekerja`);
      assert.deepEqual(v[`finished${w}`], { stuck: 0, working: 0, activity: false }, `${w}: aktivitas hilang setelah jawaban selesai`);
    }
  });
  await step('Briefing pembuka: Kantor tanpa bubble, Morning Board, refresh, versi baru, hari baru, dan fokus pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    await publish();
    const ready = `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`;
    const shown = `Boolean(document.querySelector('.say'))`;
    const requests = `performance.getEntriesByType('resource').filter((entry) => entry.name.endsWith('/api/office/briefing')).length`;
    const version = `document.getElementById('board-report').dataset.id`;
    const steps = [];
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } },
        { media: w === 390 ? 'reduce' : 'no-preference' },
        { nav: `${vite.url}/?b=${w}` },
        // Briefing yang selesai dimuat tidak meninggalkan bubble, dan percakapan tidak terbuka atau terisi.
        { as: `loaded${w}`, waitFor: `${ready} && ${version} && !${shown}`, timeout: 20000 },
        { wait: 2500 },
        { as: `calm${w}`, eval: `({ shown: ${shown}, panel: document.body.dataset.panel, ask: document.getElementById('ask').hidden, saved: localStorage.getItem('grun-ai-office.history.v1'), requests: ${requests}, overflow: document.documentElement.scrollWidth > innerWidth })` },
        ...clickOn('#room'),
        ...clickOn('[data-topic="penjualan"] h3 button'),
        { waitFor: `document.getElementById('reader').dataset.key === 'papan:sales-pick-up' && !document.getElementById('reader').hidden` }, { wait: 500 },
        { as: `items${w}`, eval: `({ id: ${version}, text: document.querySelector('#board [data-topic="penjualan"]').textContent + document.getElementById('reader').textContent, wide: document.getElementById('workspace').scrollWidth > document.getElementById('workspace').clientWidth })` },
        { as: `source${w}`, eval: `({ meta: document.getElementById('reader-meta').textContent, extra: ${extras} })` },
        ...clickOn('#reader-actions .retry'),
        // Rinciannya terbuka di panel yang sama, untuk versi briefing yang sama.
        { as: `detail${w}`, waitFor: `document.body.dataset.panel === 'page' && location.hash === '#ruang-koordinator/fungsi/sales-pick-up?versi=' + ${version} && document.getElementById('reader').dataset.key === 'fungsi:sales-pick-up'`, timeout: 8000 },
        // Muat ulang tidak meminta briefing dua kali dan tetap tanpa bubble.
        { nav: `${vite.url}/?r=${w}` }, { waitFor: `${ready} && ${version}`, timeout: 20000 }, { wait: 1500 },
        { eval: `(window.first = ${version}, true)` },
        { as: `again${w}`, eval: `({ shown: ${shown}, panel: document.body.dataset.panel, requests: ${requests} })` },
        // Job menerbitkan versi terkoreksi saat kantor terbuka: tab menerimanya tanpa muat ulang atau ketikan.
        { eval: `(() => { fetch('/api/office/briefing', { method: 'POST' }).then(() => { const now = Date.now; Date.now = () => now() + 360000; document.dispatchEvent(new Event('visibilitychange')); }); return true; })()` },
        { as: `pushed${w}`, waitFor: `${version} !== first`, timeout: 8000 },
        { as: `version${w}`, eval: version },
        ...clickOn('#room'), { waitFor: `document.body.dataset.panel === 'page' && !document.getElementById('board').hidden` }, { wait: 500 },
        // Hari WITA berikutnya datang saat manajer mengetik: dashboard berganti versi, fokus dan draf tetap.
        ...clickOn('#ask-open'), ...clickOn('#input'), { type: 'draf manager' },
        { eval: `(() => { const now = Date.now; Date.now = () => now() + 86400000; const send = window.fetch; window.fetch = async (url, init) => { const response = await send(url, init); if (!String(url).endsWith('/api/office/briefing')) return response; const body = await response.json(); const date = new Date(Date.now() + 28800000).toISOString().slice(0, 10); window.nextDay = date; return new Response(JSON.stringify(body).replaceAll(body.date, date)); }; document.dispatchEvent(new Event('visibilitychange')); return true; })()` },
        { as: `next${w}`, waitFor: `window.nextDay && ${version}.startsWith(window.nextDay)`, timeout: 8000 },
        { wait: 1500 },
        { as: `kept${w}`, eval: `({ shown: ${shown}, focus: document.activeElement.id, draft: document.getElementById('input').value, messages: document.querySelectorAll('.msg').length })` },
        { eval: `(() => { localStorage.clear(); sessionStorage.removeItem('grun-ai-office.draft'); return true; })()` },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      const fact = '17 room nights';
      assert.equal(v[`loaded${w}`], true, `${w}: briefing termuat tanpa bubble`);
      assert.deepEqual(v[`calm${w}`], { shown: false, panel: '', ask: true, saved: null, requests: 1, overflow: false }, `${w}: tidak ada percakapan yang terbuka sendiri`);
      assert.match(v[`items${w}`].id, /^\d{4}-\d{2}-\d{2}\.\d+$/);
      assert.equal(v[`detail${w}`], true, `${w}: rincian versi terbuka`);
      assert.equal(v[`items${w}`].wide, false);
      assert.ok(v[`items${w}`].text.includes(fact), `${w}: ${v[`items${w}`].text}`);
      // Data lama terbaca jelas.
      assert.match(v[`source${w}`].meta, /Parsial.*Data usang 8 hari/);
      assert.equal(v[`source${w}`].extra, 0, `${w}: tidak ada deretan rincian`);
      assert.deepEqual(v[`again${w}`], { shown: false, panel: '', requests: 1 }, `${w}: refresh tanpa duplikasi`);
      const [before, after] = [v[`items${w}`].id, v[`version${w}`]].map((id) => Number(id.split('.')[1]));
      assert.deepEqual([Boolean(v[`pushed${w}`]), after], [true, before + 1], `${w}: versi baru dari job tampil sendiri`);
      assert.equal(v[`next${w}`], true, `${w}: briefing hari berikutnya`);
      assert.deepEqual(v[`kept${w}`], { shown: false, focus: 'input', draft: 'draf manager', messages: 0 }, `${w}: fokus dan draf terjaga`);
    }
  });
  await step('Kantor pengikut: ganti hari menunggu briefing resmi, sambungan putus disebutkan, dan versi resmi berikutnya tampil sendiri pada 1366×768 dan 390×844', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    await publish();
    const ready = `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`;
    const version = `document.getElementById('board-report').dataset.id`;
    const alert = `document.querySelector('#board-report .stale')?.textContent`;
    // Jawaban server diberi keadaan `official` yang diatur tes; `said` mencatat bila Koordinator tampak membaca sumber.
    const setup = `(() => {
      const send = window.fetch; const now = Date.now; window.asked = 0; window.said = 0;
      const next = new Date(now() + 86400000 + 28800000).toISOString().slice(0, 10);
      window.official = { waiting_for: null, lost_since: null }; window.published = false;
      window.fetch = async (url, init) => { if (!String(url).endsWith('/api/office/briefing')) return send(url, init);
        const response = await send(url, { ...init, method: 'GET' }); // pengikut tidak menerbitkan versi saat diperbarui
        window.asked += 1; const body = await response.json(); const text = JSON.stringify({ ...body, official: window.official });
        return new Response(window.published ? text.replaceAll(body.date, next) : text); };
      window.check = () => document.dispatchEvent(new Event('visibilitychange'));
      window.tomorrow = () => { Date.now = () => now() + 86400000; window.official = { waiting_for: next, lost_since: null }; };
      window.nextDate = next;
      new MutationObserver(() => { if (document.body.textContent.includes('Memeriksa sumber data')) window.said += 1; }).observe(document.body, { subtree: true, childList: true, characterData: true });
      return true; })()`;
    const steps = [];
    for (const [w, h] of [[1366, 768], [390, 844]]) {
      steps.push(
        { viewport: { w, h } }, { media: 'reduce' }, { nav: `${vite.url}/?f=${w}#coordinator` },
        { waitFor: `${ready} && ${version}`, timeout: 20000 }, { as: `first${w}`, eval: version },
        { eval: setup }, ...clickOn('#board-update'),
        { as: `button${w}`, waitFor: `document.getElementById('board-status').textContent === 'Belum ada briefing resmi yang lebih baru.'`, timeout: 8000 },
        { eval: '(window.said = 0, window.tomorrow(), window.check(), true)' },
        { as: `waiting${w}`, waitFor: `/^Briefing resmi .+ belum terbit\\. Ini briefing .+\\.$/.test(${alert})`, timeout: 8000 },
        { eval: '(window.official = { ...window.official, lost_since: new Date().toISOString() }, window.check(), true)' },
        { as: `lost${w}`, waitFor: `${alert}?.startsWith('Sinkronisasi briefing resmi terputus.')`, timeout: 8000 },
        { as: `kept${w}`, eval: `({ id: ${version}, said: window.said, asked: window.asked, overflow: document.documentElement.scrollWidth > innerWidth })` },
        { eval: '(window.official = { waiting_for: null, lost_since: null }, window.published = true, window.check(), true)' },
        { as: `next${w}`, waitFor: `${version}.startsWith(window.nextDate) && !/resmi/.test(${alert} || '')`, timeout: 8000 },
        { eval: '(localStorage.clear(), true)' },
      );
    }
    const v = (await interact(steps)).named;
    for (const w of [1366, 390]) {
      for (const name of ['button', 'waiting', 'lost', 'next']) assert.equal(v[`${name}${w}`], true, `${w}: ${name}`);
      assert.deepEqual(v[`kept${w}`], { id: v[`first${w}`], said: 0, asked: 3, overflow: false }, `${w}: satu pemeriksaan per kali, tanpa membaca sumber`);
    }
  });

  await step('390×844: tidak ada nama permanen dan menu Tim memantau semua agen tanpa berpindah halaman', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const tags = `(() => { const on = [...document.querySelectorAll('.tag.on')]; return { count: on.length, named: on.filter((t) => getComputedStyle(t).opacity !== '0').length }; })()`;
    const people = [...AGENTS.map(({ id, name }) => [id, name]), ['operations-desk', 'Operations']];
    const v = (await interact([
      { viewport: { w: 390, h: 844 } },
      { nav: `${vite.url}/?tag=1` },
      { waitFor: `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`, timeout: 20000 },
      { wait: 500 },
      { as: 'home', eval: tags },
      ...clickOn('#chips-more'), { wait: 500 },
      { as: 'team', eval: `(() => { const menu = document.getElementById('more-menu').getBoundingClientRect(); return { rows: [...document.querySelectorAll('#more-menu .member')].map((row) => { row.scrollIntoView({ block: 'nearest' }); row.click(); return [row.dataset.agent, row.querySelector('strong').textContent, row.innerText.trim()]; }), inside: menu.left >= 0 && menu.right <= innerWidth && menu.bottom <= innerHeight, panel: document.body.dataset.panel, hash: location.hash }; })()` },
      { key: 'Escape' }, { wait: 500 },
      { as: 'open', eval: tags },
    ])).named;
    for (const key of ['home', 'open']) assert.deepEqual(v[key], { count: people.length, named: 0 }, key);
    assert.deepEqual(v.team, { rows: people.map(([id, name]) => [id, name, name]), inside: true, panel: '', hash: '' });
  });
  await stop(vite);
  await stop(backend);

  // Tahap 3: halaman Koordinator, notifikasi, dan laporan dengan backend Rust dalam mode fixture.
  // Elemen yang keluar dari layar, dan navigasi yang tertutup elemen lain.
  const fit = `(() => {
    const shown = (el) => el.getBoundingClientRect().width > 0;
    const all = [...document.querySelectorAll('#topbar button, :is(.desk, .reader) :is(button, a, summary, input, select, .plot, .kpis dd), .sheet, .reader, #ask button, #composer')].filter((el) => shown(el) && !el.closest('[hidden], #more-menu, #notice-menu'));
    const nav = [...document.querySelectorAll('#home, #room, #chips-more, #notice-button')];
    const page = document.getElementById('workspace');
    // Periode terpanjang yang mungkin, supaya laporan contoh yang pendek tidak menutupi luapan ke samping.
    const period = document.querySelector('#desk-latest .facts dd'), written = period?.textContent;
    if (period) period.textContent = '24 September 2026 sampai 30 Desember 2026 · tanggal booking WITA';
    const sideways = page.scrollWidth - page.clientWidth;
    if (period) period.textContent = written;
    return { wide: document.documentElement.scrollWidth - innerWidth, page: sideways,
      out: all.filter((el) => { const r = el.getBoundingClientRect(); return r.left < 0 || r.right > innerWidth + 0.5 || el.scrollWidth > el.clientWidth + 1 && el.matches('dd'); }).map((el) => el.id || el.className || el.textContent),
      covered: nav.filter((el) => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return !el.contains(hit); }).map((el) => el.id || el.textContent) };
  })()`;
  // Layar pertama di desktop: Morning Board di samping laporan terbaru, dengan judul, periode, status, KPI, dan tombolnya.
  const firstView = `(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); const report = box('#desk-latest'), board = box('#board');
    return { zoom: devicePixelRatio, scrolled: document.getElementById('workspace').scrollTop, seen: ['h3', '.facts', '.data-status', '.kpis', '[data-focus=baca]'].every((s) => { const r = box('#desk-latest ' + s); return r.top >= 0 && r.bottom <= innerHeight; }), board: box('.board-main').top >= 0 && box('.board-main .context').bottom <= innerHeight, beside: board.right <= report.left && Math.abs(board.top - report.top) < 4 }; })()`;
  // Tinggi dokumen dan halaman di luar layar; panel dan arsip yang terbuka tidak boleh menambahnya.
  const rise = `(() => { const page = document.getElementById('workspace'); return { document: document.documentElement.scrollHeight - innerHeight, page: page.scrollHeight - page.clientHeight, top: page.scrollTop }; })()`;
  const whole = { wide: 0, page: 0, out: [], covered: [] };
  const enter = (office, hash = '') => [
    { nav: `${vite.url}/${hash}` },
    { waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 },
    ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' },
    { waitFor: `document.getElementById('gate').hidden` },
  ];
  const filled = `document.querySelector('#desk-latest [data-focus=baca]') && !document.getElementById('board-report').hidden`;
  const into = (selector) => [{ eval: `(document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: 'center' }), true)` }, { wait: 150 }];
  await step(PAGE_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      const nights = produced('GRÜN Uluwatu', wita(-1)).room_nights;
      const idle = `!document.querySelector('#messages [aria-busy]')`;
      const send = (text) => [...clickOn('#input'), { type: text }, { key: 'Enter' }];
      const feed = `(await (await fetch('/api/office/feed', { headers: { 'x-access-code': sessionStorage.getItem('grun-ai-office.code') } })).json())`;
      const v = (await interact([
        { viewport: { w: 1366, h: 768 } },
        ...enter(office),
        { eval: `(() => { window.saved = []; window.asked = 0; const create = URL.createObjectURL; URL.createObjectURL = (blob) => { saved.push([blob.type, blob.size]); return create(blob); };
          const get = window.fetch; window.fetch = (url, init) => { if (String(url).includes('/api/chat')) window.asked += 1; return get(url, init); }; return true; })()` },
        { as: 'toast', waitFor: `document.querySelector('.toast')`, timeout: 20000 },
        { as: 'toasts', eval: `[...document.querySelectorAll('.toast .notice')].map((el) => ({ id: el.dataset.id, text: el.innerText }))` },
        // Hasil yang terbit ada di lonceng, bukan di atas karakternya.
        { as: 'said', eval: `document.querySelectorAll('.say').length` },
        ...clickOn('#notice-button'),
        { waitFor: `document.querySelectorAll('#notice-list .notice').length > 2` },
        { as: 'notices', eval: `({ ids: [...document.querySelectorAll('#notice-list .notice')].map((el) => el.dataset.id), unread: document.querySelectorAll('#notice-list [data-unread=true]').length, badge: ${$text('notice-count')}, toasts: document.querySelectorAll('.toast').length })` },
        // Notifikasi membuka laporannya di tempat dan tercatat sudah dibaca.
        { eval: `document.querySelector('#notice-list [data-id^="briefing:"]').click() || true` },
        { as: 'noticeOpened', waitFor: `document.body.dataset.panel === 'page' && /^#ruang-koordinator\\/laporan\\/[\\d.-]+$/.test(location.hash) && document.getElementById('reader').dataset.key === 'laporan:' + location.hash.split('/')[2] && document.querySelector('#reader .report-body section')` },
        { as: 'badgeAfter', eval: $text('notice-count') },
        // Halaman terisi tanpa satu pun permintaan, dan laporannya utuh di layar pertama di samping Morning Board.
        { nav: `${vite.url}/?awal=1#ruang-koordinator` },
        { eval: `(() => { window.saved = []; window.asked = 0; const create = URL.createObjectURL; URL.createObjectURL = (blob) => { saved.push([blob.type, blob.size]); return create(blob); };
          const get = window.fetch; window.fetch = (url, init) => { if (String(url).includes('/api/chat')) window.asked += 1; return get(url, init); }; return true; })()` },
        { as: 'filled', waitFor: `!document.getElementById('loading') && ${filled} && document.querySelector('#desk-latest .plot')`, timeout: 30000 },
        { as: 'desk', eval: `(async () => { const found = ${feed}; return { asked, ask: document.getElementById('ask').hidden, tabs: document.querySelectorAll('.desk nav, .desk [role=tab]').length, input: document.getElementById('input').getBoundingClientRect().width,
          facts: [...document.querySelectorAll('#desk-latest .facts dt')].map((el) => el.textContent), reader: document.getElementById('reader').hidden, body: document.querySelectorAll('.desk-main table').length, plots: document.querySelectorAll('#desk-latest .plot').length, actions: [...document.querySelectorAll('#desk-latest .report-actions button')].map((el) => el.innerText.trim().replace(/\\s+/g, ' ')), frames: document.querySelectorAll('iframe').length,
          counts: [...document.querySelectorAll('.list .count')].map((el) => el.textContent).join('|'), kinds: document.querySelectorAll('.shelf .mark').length,
          ...(await (async () => { const { functionOfKind } = await import('/src/functions.js'); const groups = new Set(found.reports.map(({ kind }) => functionOfKind(kind)?.id || kind)); return { expected: found.functions.filter(({ brief }) => brief).length + '|' + found.reports.length, wanted: groups.size }; })()) }; })()` },
        { as: 'latest', eval: `({ id: document.querySelector('#desk-latest .report').dataset.report, facts: [...document.querySelectorAll('#desk-latest .facts dd')].map((el) => el.textContent), status: document.querySelector('#desk-latest .data-status').textContent, kpis: document.querySelectorAll('#desk-latest .kpis dd').length })` },
        { as: 'first', eval: firstView },
        { as: 'fitDesk', eval: fit }, { as: 'riseDesk', eval: rise },
        // Papan yang lebih pendek melepas kalimat pendukung lebih dulu; grafik yang tampil selalu utuh.
        { eval: '(window.boards = [], true)' },
        ...[768, 720, 680].flatMap((h) => [{ viewport: { w: 1366, h } }, { wait: 400 }, { eval: `(boards.push((() => { const board = document.getElementById('board-report'), foot = board.lastElementChild.getBoundingClientRect(), box = board.getBoundingClientRect(); const charts = [...board.querySelectorAll('.mini')].filter((el) => el.getBoundingClientRect().height > 0); return { h: innerHeight, charts: charts.length, over: board.scrollHeight > board.clientHeight, cut: charts.some((el) => { const r = el.getBoundingClientRect(); return r.top < box.top || r.bottom > Math.min(foot.top, box.bottom) + 1; }) }; })()), true)` }]),
        { as: 'fitBoard', eval: 'boards' },
        { viewport: { w: 1920, h: 1080 } }, { wait: 400 },
        { as: 'firstWide', eval: firstView }, { as: 'fitWide', eval: fit }, { as: 'riseWide', eval: rise },
        ...clickOn('#desk-latest [data-focus=baca]'), { waitFor: `document.querySelector('#reader .summary')` }, { wait: 600 }, { as: 'riseWideDetail', eval: rise }, { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        { viewport: { w: 1366, h: 768 } }, { wait: 400 },
        // Kartunya menjadi panel dengan gulir sendiri; alamatnya ikut, tanpa menambah riwayat Back atau tinggi halaman.
        { eval: `(window.depth = history.length, window.card = JSON.stringify(document.getElementById('desk-latest').getBoundingClientRect()), true)` },
        ...clickOn('#desk-latest [data-focus=baca]'),
        { as: 'read', waitFor: `location.hash.startsWith('#ruang-koordinator/laporan/') && document.querySelector('#reader .summary') && document.querySelector('#reader .plot')` },
        { wait: 700 },
        { as: 'detail', eval: `({ heads: [...document.querySelectorAll('#reader h4')].map((el) => el.textContent), actions: [...document.querySelectorAll('#reader-actions button')].map((el) => el.ariaLabel || el.innerText.trim().replace(/\\s+/g, ' ')), kpis: document.querySelectorAll('#reader .kpis').length, depth: history.length - depth, own: (() => { const el = document.querySelector('.reader-scroll'); return el.scrollHeight > el.clientHeight; })(), behind: document.getElementById('desk-main').inert, focus: document.activeElement.matches('.reader-scroll') })` },
        { as: 'fitDetail', eval: fit }, { as: 'riseDetail', eval: rise },
        // Semua grafik laporan ini tampil langsung, tanpa deretan rincian.
        { as: 'direct', eval: `(async () => { const id = document.getElementById('reader').dataset.key.slice(8); const body = await (await fetch('/api/office/reports/' + id, { headers: { 'x-access-code': sessionStorage.getItem('grun-ai-office.code') } })).json(); return { extra: ${extras}, shown: [...document.querySelectorAll('#reader .chart')].map((el) => el.dataset.section), expected: (body.document || body).sections.filter((section) => section.chart).map((section) => section.title) }; })()` },
        // Ditutup: kembali ke kartunya, dan fokus kembali ke tombol asalnya.
        ...clickOn('#reader-close'), { waitFor: `document.getElementById('reader').hidden` },
        { as: 'closed', eval: `({ focus: document.activeElement === document.querySelector('#desk-latest [data-focus=baca]'), text: document.activeElement.innerText, same: JSON.stringify(document.getElementById('desk-latest').getBoundingClientRect()) === card, veil: document.getElementById('desk-latest').style.opacity, hash: location.hash, behind: document.getElementById('desk-main').inert })` },
        // Hasil per fungsi bisnis: satu baris per fungsi, dibuka di panel yang sama dengan filternya.
        { as: 'agents', waitFor: `document.querySelectorAll('#desk-agents .item[data-report]').length` },
        { as: 'agentRows', eval: `[...document.querySelectorAll('#desk-agents .item[data-report]')].map((el) => ['.row-title', '.row-kpi b', '.data-status', '.row-chart .plot'].map((part) => el.querySelectorAll(part).length).join())` },
        ...clickOn('#desk-agents .row'),
        // Barisnya mengganti isi kartu utama di halaman yang sama; panelnya tetap tertutup dan fokusnya tetap di baris itu.
        { as: 'expanded', waitFor: `location.hash === '#ruang-koordinator/pilihan/' + document.querySelector('#desk-agents .item').dataset.function && document.querySelector('#desk-latest .report').dataset.report === document.querySelector('#desk-agents .item').dataset.report && document.querySelector('#desk-latest .plot') && document.getElementById('reader').hidden`, timeout: 15000 }, { wait: 700 },
        { as: 'folded', eval: `document.activeElement === document.querySelector('#desk-agents .row') && document.activeElement.getAttribute('aria-current') === 'true'` },
        { eval: `(document.querySelector('#desk-latest [data-format=pdf]').click(), document.querySelector('#desk-latest [data-format=html]').click(), true)` },
        { as: 'savedResult', waitFor: `saved.length === 2` },
        // Filternya satu langkah dari laporannya; saat ditutup, pilihannya masih tampil.
        ...clickOn('#desk-latest [data-focus=baca]'), { waitFor: `document.querySelector('#reader .edition a')` }, { wait: 600 }, ...clickOn('#reader .edition a'),
        { as: 'filtered', waitFor: `location.hash.startsWith('#ruang-koordinator/fungsi/') && document.querySelector('#reader .summary') && document.querySelector('#reader .filters.scope select')`, timeout: 15000 },
        { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden && location.hash.startsWith('#ruang-koordinator/pilihan/')` }, { wait: 400 },
        ...clickOn('#latest-back'), { as: 'restarted', waitFor: `location.hash === '#ruang-koordinator' && document.getElementById('latest-back').hidden` }, { wait: 500 },
        { eval: `(document.querySelector('#desk-agents .quiet').click(), true)` }, { wait: 500 },
        { as: 'waitingAgents', eval: `({ rows: document.querySelectorAll('#reader .idle dd').length > 0, blank: [...document.querySelectorAll('#reader .idle dd')].filter((el) => !el.textContent).length })` },
        { as: 'riseAgents', eval: rise }, { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        ...into('#ask-open'), ...clickOn('#ask-open'),
        ...send('Buat laporan Pick Up'),
        { as: 'asked', waitFor: `${idle} && /properti mana/i.test(document.getElementById('messages').innerText)` },
        ...send('Uluwatu kemarin'),
        { as: 'reported', waitFor: `${idle} && document.querySelector('.report-card')`, timeout: 30000 },
        { as: 'report', eval: `(() => { const card = document.querySelector('.report-card'); const message = card.closest('.msg'); return {
          text: message.innerText.includes('Room nights: ${nights}'), example: message.innerText.includes('Data contoh'),
          steps: [...message.querySelectorAll('.trail li span')].map((el) => el.textContent), states: [...message.querySelectorAll('.trail li')].map((el) => el.dataset.state), actions: [...card.querySelectorAll('.report-actions button')].map((el) => el.innerText.trim().replace(/\\s+/g, ' ')) }; })()` },
        { as: 'fitChat', eval: fit },
        // Laporan khusus langsung menjadi laporan terbaru, tanpa muat ulang.
        { as: 'newest', waitFor: `document.querySelector('#desk-latest .report').dataset.report === document.querySelector('.report-card').dataset.report && document.querySelector('#desk-latest .kpis dd')`, timeout: 10000 },
        { eval: `(document.querySelector('.report-card [data-format=pdf]').click(), document.querySelector('.report-card [data-format=html]').click(), true)` },
        { as: 'saved', waitFor: `saved.length === 4` },
        { as: 'files', eval: 'saved' },
        { eval: `document.querySelector('.report-card .primary').click() || true` },
        { as: 'reading', waitFor: `/^#ruang-koordinator\\/laporan\\/[0-9a-f-]{36}$/.test(location.hash) && document.querySelector('#reader .summary') && document.querySelector('#reader .chart')` }, { wait: 600 }, { as: 'fitBoth', eval: fit },
        // Laporan baru terbit saat yang lama dibaca: yang dibaca tetap, yang baru menunggu di tombolnya.
        { as: 'seeded', eval: `(async () => { window.held = document.getElementById('reader').dataset.key; for (const property of ['Canggu', 'Uluwatu', 'Canggu', 'Uluwatu']) await (await fetch('/api/chat', { method: 'POST', headers: { 'content-type': 'application/json', 'x-access-code': sessionStorage.getItem('grun-ai-office.code') }, body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Buat laporan Pick Up ' + property + ' kemarin' }] }) })).text(); document.dispatchEvent(new Event('visibilitychange')); return true; })()` },
        { as: 'waiting', waitFor: `!document.getElementById('desk-fresh').hidden && document.getElementById('reader').dataset.key === held && document.querySelector('#reader .summary') && 'laporan:' + document.querySelector('#desk-latest .report').dataset.report !== held`, timeout: 10000 },
        ...clickOn('#desk-fresh'),
        { as: 'swapped', waitFor: `document.getElementById('desk-fresh').hidden && document.getElementById('reader').dataset.key === 'laporan:' + document.querySelector('#desk-latest .report').dataset.report && location.hash.endsWith(document.querySelector('#desk-latest .report').dataset.report)` },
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
        // Arsip: kelompok, lima entri per halaman, pencarian, tanggal, dan setiap versi dapat dibuka.
        ...clickOn('#past-open'),
        { as: 'past', waitFor: `location.hash === '#ruang-koordinator/arsip' && document.querySelectorAll('#reader .rows.paged .row').length > 0` }, { wait: 500 },
        { as: 'fitPast', eval: fit }, { as: 'risePast', eval: rise },
        { as: 'walk', eval: `(async () => { const { reports } = ${feed}; const reader = document.getElementById('reader'); const rows = () => [...reader.querySelectorAll('.rows.paged .row')]; const rest = () => new Promise((go) => setTimeout(go, 30));
          const next = () => reader.querySelector('[data-focus=berikutnya]'); const sizes = [], ids = [], counts = []; let heights = new Set();
          const pages = async (each) => { for (;;) { sizes.push(rows().length); heights.add(document.getElementById('workspace').scrollHeight); await each(); if (next().hidden || next().disabled) return; next().click(); await rest(); } };
          const keys = []; await pages(async () => { for (const row of rows()) { keys.push(row.dataset.focus); counts.push(parseInt(row.querySelector('.versions').textContent)); } });
          for (const key of keys) { while (!rows().some((row) => row.dataset.focus === key)) { reader.querySelector('[data-focus=' + (next().disabled ? 'sebelumnya' : 'berikutnya') + ']').click(); await rest(); }
            rows().find((row) => row.dataset.focus === key).click(); await rest();
            if (reader.dataset.key.startsWith('laporan:')) ids.push(reader.dataset.key.slice(8)); else await pages(async () => ids.push(...rows().map((row) => row.dataset.focus)));
            document.getElementById('reader-back').click(); await rest(); }
          return { sizes, ids: ids.sort(), counts: counts.reduce((a, b) => a + b, 0), heights: heights.size, all: reports.map(({ id }) => id).sort() }; })()` },
        { as: 'found', eval: `(async () => { const form = document.querySelector('.filters'); const { reports } = ${feed}; const shown = () => [...document.querySelectorAll('#reader .rows.paged .row')].map((row) => row.dataset.focus.split('|')[0]);
          const day = (shift) => new Date(Date.now() + 28800000 + shift * 86400000).toISOString().slice(0, 10); const set = (name, value) => { form.elements[name].value = value; form.elements[name].dispatchEvent(new Event('input', { bubbles: true })); };
          const out = {}; set('query', 'pick up canggu'); out.query = shown(); set('query', ''); set('kind', 'b2b'); out.kind = shown(); set('kind', ''); set('to', day(-1)); out.before = shown().length; out.told = document.querySelector('.pager .note').textContent; set('to', ''); set('from', day(0)); out.today = shown().length; form.querySelector('.link').click(); out.cleared = shown().length; out.focus = document.activeElement.name; return out; })()` },
        // Kembali dari sebuah versi mendarat di barisnya; menutup arsip mengembalikan fokus ke tombolnya.
        { eval: `(window.wanted = document.querySelector('#reader .rows.paged .row').dataset.focus, true)` },
        ...clickOn('#reader .rows.paged .row'), { wait: 500 }, { as: 'inside', eval: `!document.getElementById('reader-back').hidden` },
        ...clickOn('#reader-back'), { wait: 400 },
        { as: 'returned', eval: `document.activeElement.dataset.focus === wanted` },
        { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        { as: 'oldClosed', eval: `({ focus: document.activeElement.id, hash: location.hash })` },
        // Tanya atau revisi membawa laporan yang dipilih.
        ...clickOn('#desk-latest [data-focus=baca]'), { waitFor: `document.querySelector('#reader .summary')` }, { wait: 600 },
        ...clickOn('#reader-ask'),
        { as: 'about', waitFor: `!document.getElementById('ask').hidden && /Prioritas B2B .*versi/.test(document.getElementById('ask-about').textContent) && document.getElementById('input').value === '' && document.activeElement.id === 'input'` },
        // Revisi dikerjakan dengan cakupan laporan itu, tanpa menyebut jenis atau periodenya lagi.
        { eval: `(window.cards = document.querySelectorAll('.report-card').length, true)` },
        { type: 'jadikan PDF saja' }, { key: 'Enter' },
        { as: 'revised', waitFor: `${idle} && document.querySelectorAll('.report-card').length === cards + 1`, timeout: 30000 },
        { as: 'revision', eval: `({ title: [...document.querySelectorAll('.msg.assistant .bubble')].at(-1).innerText.includes('Prioritas B2B'), files: [...[...document.querySelectorAll('.report-card')].at(-1).querySelectorAll('[data-format]')].map((el) => el.dataset.format) })` },
        ...clickOn('#ask-close'), { wait: 300 }, ...clickOn('#reader-close'), { waitFor: `document.getElementById('reader').hidden` },
        { viewport: { w: 390, h: 844 } }, { wait: 400 },
        ...into('#past-open'), ...clickOn('#past-open'), { wait: 600 },
        { as: 'fitPastMobile', eval: fit }, ...clickOn('#reader-close'), { waitFor: `document.getElementById('reader').hidden` },
        ...into('#desk-agents .row'), ...clickOn('#desk-agents .row'), { waitFor: `location.hash.includes('/pilihan/')` }, { wait: 900 },
        { as: 'fitAgentsMobile', eval: fit },
        ...clickOn('#room'), { waitFor: `document.getElementById('reader').hidden` }, { wait: 300 },
        { as: 'fitMobile', eval: fit },
        { as: 'order', eval: `(() => { const tops = ['desk-latest', 'board', 'desk-agents', 'desk-past'].map((id) => document.getElementById(id).getBoundingClientRect().top); return tops.every((top, at) => !at || top > tops[at - 1]); })()` },
        ...into('#desk-latest [data-focus=baca]'), { eval: `(window.long = document.getElementById('workspace').scrollHeight, window.at = document.getElementById('workspace').scrollTop, true)` }, ...clickOn('#desk-latest [data-focus=baca]'),
        { waitFor: `document.querySelector('#reader .summary')` }, { wait: 600 },
        { as: 'fitDetailMobile', eval: fit },
        { as: 'keptMobile', eval: `({ grown: document.getElementById('workspace').scrollHeight - long, moved: document.getElementById('workspace').scrollTop - at })` },
        ...clickOn('#room'), { wait: 300 }, ...clickOn('#ask-open'), { wait: 500 },
        { as: 'fitAsk', eval: fit },
        // Muat ulang: kejadian yang sama tidak muncul lagi sebagai popup atau bubble.
        { nav: `${vite.url}/?ulang=1` },
        { as: 'again', waitFor: `!document.getElementById('loading') && document.querySelectorAll('#notice-list .notice').length > 2`, timeout: 30000 },
        { wait: 2500 },
        { as: 'repeat', eval: `document.querySelectorAll('.toast, .say').length` },
      ])).named;
      for (const key of ['toast', 'noticeOpened', 'filled', 'read', 'agents', 'expanded', 'savedResult', 'filtered', 'restarted', 'asked', 'reported', 'newest', 'saved', 'reading', 'seeded', 'waiting', 'swapped', 'noticed', 'second', 'restored', 'past', 'about', 'revised', 'again']) assert.equal(v[key], true, key);
      assert.equal(v.said, 0, 'tidak ada bubble tanpa pekerjaan');
      const toasts = [v.toasts].flat();
      assert.ok(toasts.length >= 1 && toasts.length <= 2 && toasts.every(({ id }) => !id.startsWith('briefing:')), JSON.stringify(toasts));
      assert.match(toasts[0].text, /Prioritas tinggi.*WITA[\s\S]*Belum dibaca/);
      assert.equal(new Set(v.notices.ids).size, v.notices.ids.length, 'notifikasi berulang');
      assert.deepEqual([v.notices.badge, v.notices.toasts], [String(v.notices.unread), 0]);
      assert.equal(Number(v.badgeAfter), v.notices.unread - 1, 'yang dibuka tercatat dibaca');
      const { counts, expected, kinds, wanted, facts, ...desk } = v.desk;
      assert.deepEqual([counts, kinds], [expected, wanted], 'jumlah sesuai data');
      assert.deepEqual(desk, { asked: 0, ask: true, tabs: 0, input: 0, reader: true, body: 0, plots: 1, actions: ['PDF', 'HTML', 'Baca laporan'], frames: 0 });
      assert.deepEqual(facts.slice(0, 3), ['Properti', 'Periode', 'Diperiksa']);
      assert.match(v.latest.facts[2], /\d{2}\.\d{2} WITA/);
      assert.match(v.latest.status, /^(Lengkap|Parsial)( · \d+ bagian belum tersedia)? · data contoh$/);
      assert.ok(v.latest.kpis > 0, JSON.stringify(v.latest));
      for (const key of ['first', 'firstWide']) assert.deepEqual(v[key], { zoom: 1, scrolled: 0, seen: true, board: true, beside: true }, `${key}: judul, periode, status, KPI, dan Baca laporan terlihat tanpa menggulir`);
      assert.ok(['Temuan', 'Rekomendasi'].every((name) => v.detail.heads.includes(name)), v.detail.heads.join());
      assert.deepEqual({ ...v.detail, heads: 0 }, { heads: 0, actions: ['Unduh PDF', 'Unduh HTML'], kpis: 1, depth: 0, own: true, behind: true, focus: true });
      assert.equal(v.direct.extra, 0, 'deretan rincian dan panelnya sudah tidak ada');
      assert.deepEqual(v.direct.shown, v.direct.expected, 'semua grafik laporan tampil langsung');
      assert.deepEqual([v.fitBoard].flat().filter((item) => item.cut || item.over || (item.h === 768 && !item.charts)), [], JSON.stringify(v.fitBoard));
      assert.deepEqual(v.closed, { focus: true, text: 'Baca laporan', same: true, veil: '', hash: '#ruang-koordinator', behind: false }, 'panel kembali ke kartunya');
      for (const key of ['riseDesk', 'riseWide', 'riseWideDetail', 'riseDetail', 'riseAgents', 'risePast']) assert.deepEqual(v[key], { document: 0, page: 0, top: 0 }, `${key}: halaman desktop tetap satu layar`);
      assert.equal(v.folded, true, 'fokus tetap di baris yang dipilih');
      assert.ok([v.agentRows].flat().every((parts) => parts === '1,1,1,1'), `satu nama, satu angka, satu status, satu grafik: ${v.agentRows}`);
      assert.deepEqual(v.waitingAgents, { rows: true, blank: 0 });
      assert.ok([v.walk.sizes].flat().every((count) => count >= 1 && count <= 5) && v.walk.all.length > 5, JSON.stringify(v.walk.sizes));
      assert.deepEqual([v.walk.ids, v.walk.counts, v.walk.heights], [v.walk.all, v.walk.all.length, 1], 'arsip memuat semua versi, sekali, tanpa memanjangkan halaman');
      const { query, kind, ...rest } = v.found;
      assert.ok([query].flat().length && [query].flat().every((name) => name === 'pick-up'), JSON.stringify(v.found));
      assert.ok([kind].flat().length && [kind].flat().every((name) => name === 'b2b'), JSON.stringify(v.found));
      assert.deepEqual({ ...rest, today: rest.today > 0, cleared: rest.cleared > 0 }, { before: 0, told: 'Tidak ada laporan yang cocok. Ubah kata pencarian atau tanggalnya.', today: true, cleared: true, focus: 'query' });
      assert.deepEqual([v.inside, v.returned, v.oldClosed], [true, true, { focus: 'past-open', hash: '#ruang-koordinator' }], 'jalan kembali dari arsip');
      assert.deepEqual(v.keptMobile, { grown: 0, moved: 0 }, 'ponsel: halaman di belakang panel tetap di tempatnya');
      assert.equal(v.order, true, 'ponsel mendahulukan laporan terbaru');
      assert.deepEqual(v.report.steps, ['Koordinator', 'Revenue & Yield', 'Validasi Rust', 'Reporting Desk']);
      assert.ok(v.report.states.every((state) => state === 'COMPLETED'), v.report.states.join());
      assert.ok(v.report.text && v.report.example, JSON.stringify(v.report));
      assert.deepEqual(v.report.actions, ['Buka laporan', 'Unduh PDF', 'Unduh HTML']);
      assert.deepEqual(v.files.map(([type]) => type.split(';')[0]).sort(), ['application/pdf', 'application/pdf', 'text/html', 'text/html']);
      assert.ok(v.files.every(([, size]) => size > 3000));
      assert.equal(v.talks, 'Buat laporan Pick Up');
      for (const key of ['fitDesk', 'fitWide', 'fitDetail', 'fitBoth', 'fitPast', 'fitChat', 'fitMobile', 'fitPastMobile', 'fitAgentsMobile', 'fitDetailMobile', 'fitAsk']) assert.deepEqual(v[key], whole, key);
      assert.deepEqual(v.revision, { title: true, files: ['pdf'] }, 'revisi membawa konteks laporan');
      assert.equal(v.repeat, 0, 'popup atau bubble lama muncul lagi setelah muat ulang');
      assert.equal(office.state.luna, 0, 'laporan dikirim ke Luna');
    } finally {
      await stop(vite);
      await office.stop();
    }
  });
  await step(DOOR_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      // `clean` = Kantor tanpa laporan, percakapan, atau isian. `leaks` mencatat pelanggaran sesaat, juga saat berpindah.
      const setup = `(() => {
        const seen = (id) => { const el = document.getElementById(id); return !el.hidden && el.getBoundingClientRect().width > 0; };
        window.clean = () => document.body.dataset.panel === '' && document.getElementById('workspace').hidden && !seen('reader') && !seen('ask') && !document.querySelector('#stage :is(form, input, textarea, select, table, aside, iframe, [role=dialog])');
        window.leaks = [];
        new MutationObserver(() => { if (document.body.dataset.panel === '' && (seen('reader') || seen('ask'))) window.leaks.push(location.hash); }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['hidden', 'data-panel'] });
        const rest = (ms) => new Promise((go) => setTimeout(go, ms));
        window.until = async (ready, ms = 15000) => { for (const end = performance.now() + ms; performance.now() < end;) { if (ready()) return true; await rest(40); } return false; };
        window.goHome = async () => { document.getElementById('home').click(); return until(() => clean() && !document.body.classList.contains('crossing'), 4000); };
        // Panelnya terbuka dan isinya selesai dimuat, atau halamannya sendiri yang dituju.
        window.settledPage = () => until(() => document.body.dataset.panel === 'page' && !document.querySelector('#reader [aria-busy=true]') && !document.querySelector('.analysis:empty'));
        window.where = () => ({ panel: document.body.dataset.panel, hash: location.hash, key: document.getElementById('reader').hidden ? '' : document.getElementById('reader').dataset.key, chat: !document.getElementById('ask').hidden });
        return true; })()`;
      const through = (items, act) => `(async () => { const out = {}; for (const item of ${JSON.stringify(items)}) { const home = await goHome(); (${act})(item); await settledPage(); await new Promise((go) => setTimeout(go, 120)); out[item] = { home, ...where() }; } return out; })()`;
      const stays = (items, act) => `(async () => { const out = {}; for (const item of ${JSON.stringify(items)}) { const home = await goHome(); (${act})(item); await new Promise((go) => setTimeout(go, 400)); out[item] = { home, clean: clean(), hash: location.hash, said: [...document.querySelectorAll('.say.info')].map((el) => el.dataset.from + ': ' + el.querySelector('.work').textContent).join() }; } return out; })()`;
      const ids = [...AGENTS.map(({ id }) => id), 'operations-desk'];
      const versi = '2026-12-30.1';
      const old = ['coordinator', 'social-media/linkedin/stilt-studios', 'reporting-desk/sales-production', 'operations-desk', 'google-ads', `ruang-koordinator/morning-board/${versi}`];
      const v = (await interact([
        { viewport: { w: 1366, h: 768 } },
        ...enter(office), { eval: setup },
        { waitFor: `!document.getElementById('loading')`, timeout: 30000 },
        { as: 'start', eval: 'clean()' },
        // Hasil yang sudah terbit tidak menjadi bubble.
        { wait: 2500 },
        { as: 'said', eval: `document.querySelectorAll('.say').length` },
        // Menu Tim dan karakter selain Koordinator tidak memindahkan apa pun, dengan data laporan yang nyata di belakangnya.
        { as: 'team', eval: stays(ids, `(id) => document.querySelector('#more-menu .member[data-agent="' + id + '"]').click()`) },
        { as: 'characters', eval: stays(ids.filter((id) => id !== 'coordinator'), `(id) => document.querySelector('.tag[data-agent="' + id + '"]').click()`) },
        { as: 'coordinator', eval: through(['coordinator'], `(id) => document.querySelector('.tag[data-agent="' + id + '"]').click()`) },
        { as: 'old', eval: through(old, `(hash) => { location.hash = '#' + hash; }`) },
        { as: 'notices', eval: `(async () => { const out = []; const list = () => [...document.querySelectorAll('#notice-list .notice')]; await goHome(); document.getElementById('notice-button').click(); await until(() => list().length > 2); const all = list().map((el) => el.dataset.id); document.getElementById('notice-button').click();
          for (const id of all) { const home = await goHome(); document.getElementById('notice-button').click(); await until(() => list().some((el) => el.dataset.id === id)); await new Promise((go) => setTimeout(go, 350)); list().find((el) => el.dataset.id === id).click(); await settledPage(); await new Promise((go) => setTimeout(go, 120)); out.push({ id, home, ...where() }); }
          return out; })()` },
        // Tahap pekerjaan yang benar-benar berjalan terbaca di Kantor, lalu hilang.
        { as: 'phases', eval: `(async () => { await goHome(); document.getElementById('room').click(); await settledPage(); document.getElementById('ask-open').click(); const input = document.getElementById('input'); input.value = 'Buat laporan Pick Up Uluwatu kemarin'; input.dispatchEvent(new Event('input', { bubbles: true }));
          const seen = new Set(); const watch = new MutationObserver((records) => { for (const el of records.flatMap((record) => [...record.addedNodes]).filter((node) => node.matches?.('.say'))) seen.add([...el.children].map((part) => part.textContent).join(': ')); }); watch.observe(document.getElementById('tags'), { subtree: true, childList: true, characterData: true });
          document.getElementById('composer').requestSubmit(); await until(() => document.querySelector('.report-card'), 20000); await goHome(); const gone = await until(() => !document.querySelector('.say'), 20000); watch.disconnect(); return { seen: [...seen], gone, clean: clean() }; })()` },
        { as: 'leaks', eval: 'window.leaks' },
      ])).named;
      assert.deepEqual([v.start, v.said], [true, 0], 'Kantor tanpa bubble saat tidak ada pekerjaan');
      for (const id of ids) {
        assert.deepEqual([v.team[id].home, v.team[id].clean, v.team[id].hash, v.team[id].said], [true, true, '', ''], `menu Tim ${id}`);
        if (id === 'coordinator') continue;
        const { home, clean, hash, said } = v.characters[id];
        assert.deepEqual([home, clean, hash, said], [true, true, '', ''], `karakter ${id}`);
      }
      assert.deepEqual([v.coordinator.coordinator.panel, v.coordinator.coordinator.hash, v.coordinator.coordinator.chat], ['page', '#ruang-koordinator', false], 'Koordinator membuka Workspace');
      for (const hash of old) assert.deepEqual([v.old[hash].home, v.old[hash].panel, v.old[hash].chat], [true, 'page', false], hash);
      assert.equal(v.old['social-media/linkedin/stilt-studios'].hash, '#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=stilt-studios');
      const notices = [v.notices].flat();
      assert.ok(notices.length > 2);
      for (const notice of notices) assert.ok(notice.home && notice.panel === 'page' && notice.hash.startsWith('#ruang-koordinator/') && notice.key, JSON.stringify(notice));
      const said = [v.phases.seen].flat().join(' | ');
      for (const phase of ['Mengambil data', 'Memvalidasi data', 'Menyusun laporan']) assert.ok(said.includes(phase), `${phase}: ${said}`);
      assert.deepEqual([v.phases.gone, v.phases.clean], [true, true], 'bubble hilang setelah disampaikan');
      assert.deepEqual([v.leaks].flat().filter(Boolean), [], 'panel sempat terlihat di Kantor');
      return `${ids.length} karakter dan baris Tim, ${old.length} alamat lama, ${notices.length} notifikasi`;
    } finally {
      await stop(vite);
      await office.stop();
    }
  });
  await step(PICK_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const hotels = await mkdtemp(path.join(tmpdir(), 'grun-e2e-hotels-'));
    await writePrices(hotels, { night: wita(), gaps: PRICES });
    const office = await startOffice({ webPort, env: { GRUN_GOOGLE_HOTELS_SNAPSHOTS: hotels } });
    try {
      for (const text of ['Buat laporan LinkedIn', 'Buat laporan Harga tampil semua properti hari ini', ...['Uluwatu', 'Canggu', 'Ubud'].flatMap((name) => [`Buat laporan Pick Up ${name} 7 hari`, `Buat laporan Channels ${name} kemarin`]), 'Buat laporan Pick Up Uluwatu kemarin']) assert.ok((await office.ask(text)).report, text);
      vite = await startVite(webPort, office.base);
      const FOUR = ['sales-pick-up', 'pricing-yielding', 'social-media', 'operations'];
      const tools = `(() => { window.rest = (ms) => new Promise((go) => setTimeout(go, ms)); window.until = async (ready, ms = 8000) => { for (const end = performance.now() + ms; performance.now() < end;) { if (ready()) return true; await rest(30); } return false; };
        window.wrong = []; addEventListener('error', (e) => wrong.push(e.message)); addEventListener('unhandledrejection', (e) => wrong.push(String(e.reason)));
        window.card = () => document.querySelector('#desk-latest .report').dataset.report; window.current = () => [...document.querySelectorAll('.list [aria-current]')].map((el) => el.closest('.item').dataset.report);
        window.high = () => document.getElementById('workspace').scrollHeight - document.getElementById('workspace').clientHeight; return true; })()`;
      // Setiap fungsi: kartunya berganti di tempat, angka barisnya sama dengan angka di kartunya.
      const functions = `(async () => { const out = {}; for (const id of ${JSON.stringify(FOUR)}) { const item = document.querySelector('#desk-agents [data-function="' + id + '"]'), row = item.querySelector('.row'); row.scrollIntoView({ block: 'center' }); row.focus({ preventScroll: true }); row.click();
        const swapped = await until(() => location.hash === '#ruang-koordinator/pilihan/' + id && card() === item.dataset.report && document.querySelector('#desk-latest .plot')); await rest(700);
        const kpi = row.dataset.kpi && [...document.querySelectorAll('#desk-latest .kpis > div')].find((el) => el.firstChild.textContent === row.dataset.kpi); const seen = row.getBoundingClientRect(), list = row.closest('.rows').getBoundingClientRect();
        out[id] = { swapped, title: document.getElementById('latest-title').textContent, agrees: !row.dataset.kpi || kpi?.lastChild.textContent === row.querySelector('.row-kpi b').textContent, current: current().join() === item.dataset.report, focus: document.activeElement === row, panel: document.getElementById('reader').hidden, form: row.querySelector('.plot').dataset.form, clear: (() => { const text = row.querySelector('.data-status'), at = text.getBoundingClientRect(); return at.right <= row.querySelector('.row-kpi').getBoundingClientRect().left && text.scrollWidth <= text.parentElement.clientWidth; })(), inside: innerWidth < 900 || seen.bottom <= list.bottom + 1, back: !document.getElementById('latest-back').hidden, one: document.querySelectorAll('#desk-latest .report').length }; } return out; })()`;
      const archive = `(async () => { document.dispatchEvent(new Event('visibilitychange')); await rest(900); const { reports } = await (await fetch('/api/office/feed', { headers: { 'x-access-code': sessionStorage.getItem('grun-ai-office.code') } })).json(); const past = document.getElementById('desk-past'); const { functionOfKind } = await import('/src/functions.js');
        const bars = [...past.querySelectorAll('.shelf .mark')]; const counts = bars.map((el) => Number(el.querySelector('em').textContent)); const told = past.querySelector('.shelf figcaption').textContent; const before = high();
        bars[0].scrollIntoView({ block: 'center' }); bars[0].click(); await rest(600); const rows = () => [...past.querySelectorAll('.version')]; const sizes = [], ids = []; const opened = { focus: document.activeElement === rows()[0], shelf: past.querySelector('.shelf').hidden, title: document.getElementById('past-title').textContent.trim(), panel: document.getElementById('reader').hidden };
        for (;;) { sizes.push(rows().length); ids.push(...rows().map((el) => el.dataset.focus)); const next = document.getElementById('past-next'); if (next.disabled) break; next.click(); await rest(350); }
        const at = rows().at(-1), id = at.dataset.focus; at.focus({ preventScroll: true }); at.click(); const shown = await until(() => card() === id && document.querySelector('#desk-latest .plot, #desk-latest .plain')); await rest(700);
        const picked = { shown, hash: location.hash === '#ruang-koordinator/pilihan/' + id, current: current().includes(id), focus: document.activeElement === at, panel: document.getElementById('reader').hidden, title: document.getElementById('latest-title').textContent.startsWith('Arsip, versi ') };
        document.getElementById('past-open').focus(); document.getElementById('past-open').click(); await until(() => !document.getElementById('reader').hidden); await rest(400); const search = document.querySelector('#reader [name=kind]').value; document.getElementById('reader-close').click(); await until(() => document.getElementById('reader').hidden); await rest(300);
        const returned = document.activeElement.id === 'past-open'; const kept = card() === id && location.hash.endsWith(id); document.getElementById('past-back').click(); await rest(600);
        return { told, sum: counts.reduce((a, b) => a + b, 0) === reports.length, sorted: counts.every((count, at) => !at || count <= counts[at - 1]), opened, sizes, all: ids.sort().join() === reports.filter(({ kind }) => functionOfKind(kind)?.id === 'sales-pick-up').map(({ id }) => id).sort().join(), picked, search, returned, kept, back: !past.querySelector('.shelf').hidden && document.activeElement.matches('.shelf .mark') && document.activeElement.dataset.row === bars[0].dataset.row, grown: innerWidth < 900 ? 0 : high() - before }; })()`;
      // Pernah gagal sesekali: Chrome melepas fokus dari tombol yang induknya sedang dipudarkan saat panel kembali ke kartunya.
      const focus = `(async () => { const lost = []; for (let at = 0; at < 8; at += 1) { const read = document.querySelector('#desk-latest [data-focus=baca]'); read.focus({ preventScroll: true }); read.click(); await until(() => document.querySelector('#reader .summary') && !document.getElementById('reader').hidden); await rest(420);
        document.getElementById('reader-close').click(); for (const ms of [40, 260, 500]) { await rest(ms); if (document.activeElement !== read) { lost.push(at + ':' + ms); break; } } } return lost; })()`;
      const steps = [];
      for (const [w, h] of [[1366, 768], [390, 844]]) {
        const ready = `!document.getElementById('loading') && ${filled} && document.querySelectorAll('#desk-agents .glance').length === 4 && document.querySelector('#desk-latest .plot')`;
        steps.push(
          { viewport: { w, h } }, { nav: `${vite.url}/?p=${w}#ruang-koordinator` },
          ...(w === 1366 ? [{ waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 }, ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' }] : []),
          { waitFor: ready, timeout: 30000 }, { wait: 1600 }, { eval: tools }, { eval: `(window.depth = history.length, window.first = card(), true)` },
          { as: `functions${w}`, eval: functions }, { as: `fitPicked${w}`, eval: fit },
          { eval: `(document.getElementById('latest-back').click(), true)` }, { as: `back${w}`, waitFor: `location.hash === '#ruang-koordinator' && card() === first && !document.querySelector('#desk-agents [aria-current]')`, timeout: 8000 }, { wait: 600 },
          { as: `focus${w}`, eval: focus },
          { as: `archive${w}`, eval: archive }, { as: `fitArchive${w}`, eval: fit },
          { as: `quiet${w}`, eval: `({ history: history.length - depth, wrong })` },
          // Alamatnya membuka pilihan yang sama, tanpa panel dan tanpa menampilkan laporan terbaru lebih dulu.
          { nav: `${vite.url}/?q=${w}#ruang-koordinator/pilihan/pricing-yielding` }, { waitFor: ready, timeout: 30000 }, { wait: 500 },
          { as: `linked${w}`, eval: `({ title: document.getElementById('latest-title').textContent, same: document.querySelector('#desk-latest .report').dataset.report === document.querySelector('[data-function=pricing-yielding]').dataset.report, panel: document.getElementById('reader').hidden, form: document.querySelector('#desk-latest .plot').dataset.form })` },
        );
      }
      const v = (await interact(steps)).named;
      const NAMES = { 'sales-pick-up': 'Sales & Pick Up', 'pricing-yielding': 'Pricing & Yielding', 'social-media': 'Social Media', operations: 'Operations' };
      for (const w of [1366, 390]) {
        const at = (name) => v[name + w];
        for (const id of FOUR) {
          const { form, title, ...state } = at('functions')[id];
          assert.deepEqual(state, { swapped: true, agrees: true, current: true, focus: true, panel: true, clear: true, inside: true, back: true, one: 1 }, `${w} ${id}`);
          assert.equal(title, `Hasil ${NAMES[id]}`);
          if (id === 'sales-pick-up') assert.equal(form, 'line', 'tren room nights');
          if (id === 'pricing-yielding') assert.equal(form, 'diverging', 'selisih terhadap harga acuan');
        }
        assert.equal(at('back'), true, `${w}: kembali ke laporan terbaru`);
        assert.deepEqual([at('focus')].flat().filter(Boolean), [], `${w}: fokus kembali setiap kali panel ditutup`);
        const { sizes, search, told, ...found } = at('archive');
        assert.match(told, /Jumlah versi/, 'grafik arsip menyebut jumlah dokumen');
        assert.ok([sizes].flat().length > 1 && [sizes].flat().every((count) => count >= 1 && count <= 5), `${w}: paling banyak lima versi: ${sizes}`);
        assert.equal(search, 'fungsi:sales-pick-up', 'pencarian mulai dari kategori yang sama');
        assert.deepEqual(found, { sum: true, sorted: true, opened: { focus: true, shelf: true, title: found.opened.title, panel: true }, all: true, picked: { shown: true, hash: true, current: true, focus: true, panel: true, title: true }, returned: true, kept: true, back: true, grown: 0 }, `${w}: arsip di tempat`);
        assert.match(found.opened.title, /^Sales & Pick Up\s+\d+$/);
        assert.deepEqual(at('quiet'), { history: 0, wrong: [] }, `${w}: tanpa riwayat Back tambahan atau galat`);
        assert.deepEqual(at('linked'), { title: 'Hasil Pricing & Yielding', same: true, panel: true, form: 'diverging' }, `${w}: alamat pilihan`);
        for (const name of ['fitPicked', 'fitArchive']) assert.deepEqual(at(name), whole, `${name} ${w}`);
      }
      assert.equal(office.state.luna, 0, 'pilihan dikirim ke Luna');
    } finally {
      await stop(vite);
      await office.stop();
      await rm(hotels, { recursive: true, force: true });
    }
  });
  await step(PRICE_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const hotels = await mkdtemp(path.join(tmpdir(), 'grun-e2e-hotels-'));
    const { on, gap } = await writeNights(hotels, wita());
    const office = await startOffice({ webPort, env: { GRUN_GOOGLE_HOTELS_SNAPSHOTS: hotels } });
    const shots = process.env.GRUN_E2E_SHOTS;
    const shot = (name) => (shots ? [{ screenshot: windowsPath(shots) + `\\${name}.png` }] : []);
    try {
      vite = await startVite(webPort, office.base);
      const loaded = `document.getElementById('reader').dataset.key === 'fungsi:pricing-yielding' && document.querySelector('.analysis .plot.calendar') && !document.querySelector('.analysis').ariaBusy`;
      const cell = (row, s) => `.analysis .plot.calendar [data-row="${row}"][data-s="${s}"]`;
      const seen = `(() => { const box = (el) => el.getBoundingClientRect(), all = (s, root = document) => [...root.querySelectorAll(s)]; const calendar = document.querySelector('.plot.calendar'), detail = document.querySelector('.plot.detailed'), frame = box(document.querySelector('.reader-scroll')); const cells = all('.cell', calendar).map(box);
        const row = (name) => { const node = all('.mark', detail).find((el) => el.firstChild.textContent === name); return node && [...node.children].map((el) => el.textContent); };
        return { hash: location.hash, filters: all('.filters.scope select').map((el) => el.value).join(), section: detail.closest('.chart').dataset.section, title: detail.closest('.chart').querySelector('figcaption').textContent, official: row('Situs Resmi'), agoda: row('Agoda'), sellers: all('.mark', detail).length,
          cells: cells.length, rows: new Set(cells.map(({ top }) => Math.round(top))).size, wide: document.documentElement.scrollWidth > innerWidth || calendar.scrollWidth > calendar.clientWidth + 1 || detail.scrollWidth > detail.clientWidth + 1, small: Math.min(...cells.map(({ width }) => width)), current: all('[aria-current=true]', calendar).map((el) => el.dataset.row + '/' + el.dataset.s).join(),
          focus: document.activeElement.dataset?.row + '/' + document.activeElement.dataset?.s, near: box(detail).top < frame.bottom - 160 && (innerWidth < 600 || box(calendar).top >= frame.top), panels: all('.reader').length, frames: all('iframe').length,
          cut: all('.mark > :is(span, small)', detail).filter((el) => el.offsetParent && el.scrollWidth > el.clientWidth + 1).map((el) => el.textContent) }; })()`;
      const steps = [];
      for (const [w, h] of [[1366, 768], [1920, 1080], [390, 844]]) {
        steps.push(
          { viewport: { w, h } }, { nav: `${vite.url}/?h=${w}#ruang-koordinator/fungsi/pricing-yielding?properti=uluwatu&rentang=30` },
          ...(w === 1366 ? [{ waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 }, ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' }] : []),
          { waitFor: loaded, timeout: 30000 }, { wait: 900 }, { as: `first${w}`, eval: seen },
          { eval: `(document.querySelector(${JSON.stringify(cell(20, 1))}).scrollIntoView({ block: 'center' }), true)` }, { wait: 300 }, ...shot(`kalender-${w}`),
          ...clickOn(cell(20, 1)), { waitFor: `location.hash.includes('malam=${on(20)}') && ${loaded}`, timeout: 15000 }, { wait: 900 }, { as: `picked${w}`, eval: seen }, ...shot(`malam-${w}`),
          // Panah kanan pindah malam, panah bawah pindah properti, Enter memilihnya.
          { key: 'ArrowRight' }, { key: 'ArrowDown' }, { as: `moved${w}`, eval: `document.activeElement.ariaLabel` }, { key: 'Enter' },
          { waitFor: `location.hash.includes('properti=ubud') && location.hash.includes('malam=${on(21)}') && ${loaded}`, timeout: 15000 }, { wait: 900 }, { as: `keyed${w}`, eval: seen },
          { eval: `(() => { const el = document.querySelector('.filters.scope [name=malam]'); el.value = '${on(2)}'; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()` },
          { waitFor: `location.hash.includes('malam=${on(2)}') && ${loaded}`, timeout: 15000 }, { wait: 500 }, { as: `chosen${w}`, eval: seen },
          { eval: `(() => { window.saved = []; const create = URL.createObjectURL; URL.createObjectURL = (blob) => { blob.text().then((text) => saved.push([blob.type, text])); return create(blob); }; for (const format of ['pdf', 'html']) document.querySelector('#reader [data-format=' + format + ']').click(); return true; })()` },
          { as: `saved${w}`, waitFor: `saved.length === 2 && saved.every(([, text]) => text.length > 3000)`, timeout: 10000 },
          { as: `html${w}`, eval: `(() => { const text = saved.find(([type]) => type.includes('html'))[1]; return ['Kalender harga 90 malam', 'Harga tampil Ubud', 'Situs Resmi', 'Selisih nominal', 'Status harga tampil', '${on(89)}'].every((word) => text.includes(word)); })()` },
        );
      }
      const v = (await interact(steps)).named;
      const percent = (value) => `${value < 0 ? '−' : value > 0 ? '+' : ''}${Math.abs(value)}%`;
      const status = (value) => (value < -2 ? 'Undercut' : value > 2 ? 'Website unggul' : 'Parity');
      const row = (name, value) => [name, percent(value), `Rp${(1_000_000 * (1 + value / 100)).toLocaleString('id-ID')}`, `${value < 0 ? '−' : ''}Rp${Math.abs(value * 10_000).toLocaleString('id-ID')}`, status(value)];
      for (const w of [1366, 1920, 390]) {
        const at = (name) => v[name + w];
        for (const name of ['first', 'picked', 'keyed', 'chosen']) assert.deepEqual([at(name).cells, at(name).wide, at(name).panels, at(name).frames, at(name).cut], [270, false, 1, 0, []], `${name} ${w}: tiga properti kali 90 malam tanpa isi yang melebar atau terpotong`);
        assert.equal(at('first').rows, { 1366: 3, 1920: 3, 390: 18 }[w], `${w}: satu baris per properti, bertumpuk hanya di layar sempit`);
        assert.deepEqual([at('first').filters, at('first').section, at('first').sellers, at('first').current], [`yielding,uluwatu,30,${on(0)}`, 'Harga tampil Uluwatu', 18, '0/0'], `${w}: seluruh penjual tampil`);
        assert.deepEqual(at('first').official, ['Situs Resmi', '0%', 'Rp1.000.000', 'Rp0', 'Acuan'], `${w}: harga website`);
        assert.deepEqual([at('picked').filters, at('picked').section, at('picked').current, at('picked').focus, at('picked').near], [`yielding,canggu,30,${on(20)}`, 'Harga tampil Canggu', '20/1', '20/1', true], `${w}: malam yang dipilih tampil di area yang sama`);
        assert.deepEqual(at('picked').agoda, row('Agoda', gap(20, 9)), `${w}: harga, selisih nominal, persen, dan status`);
        assert.match(at('moved'), /^Ubud, .*Undercut|^Ubud, .*Parity|^Ubud, .*Website unggul/, `${w}: ${at('moved')}`);
        assert.deepEqual([at('keyed').section, at('keyed').current, at('keyed').agoda], ['Harga tampil Ubud', '21/2', row('Agoda', gap(21, 20))], `${w}: lewat keyboard`);
        assert.deepEqual([at('chosen').current, at('chosen').agoda], ['2/2', row('Agoda', gap(2, 20))], `${w}: lewat filter`);
        assert.deepEqual([at('saved'), at('html')], [true, true], `${w}: unduhan memuat kalender dan malam yang sama`);
      }
      assert.equal(office.state.luna, 0, 'harga dikirim ke Luna');
    } finally {
      await stop(vite);
      await office.stop();
      await rm(hotels, { recursive: true, force: true });
    }
  });
  await step(SOCIAL_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      const loaded = `document.getElementById('reader').dataset.key === 'fungsi:social-media' && document.querySelector('.analysis > *') && !document.querySelector('.analysis').ariaBusy`;
      const view = `({ hash: location.hash, title: document.getElementById('reader-title').textContent, filters: [...document.querySelectorAll('.filters.scope select')].map((el) => el.value).join(), kpis: [...document.querySelectorAll('.analysis .kpis dt')].map((el) => el.textContent), charts: document.querySelectorAll('.analysis .chart').length, names: [...document.querySelectorAll('.analysis .chart')].map((el) => el.dataset.section), extra: ${extras}, absent: document.querySelector('.analysis .absent p')?.textContent || '', frames: document.querySelectorAll('iframe').length, wide: document.documentElement.scrollWidth > innerWidth })`;
      const pick = (name, value) => [{ eval: `(() => { const el = document.querySelector('.filters.scope [name=${name}]'); el.focus(); el.value = '${value}'; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()` }, { waitFor: `location.hash.includes('${name}=${value}') && ${loaded}`, timeout: 15000 }, { wait: 300 }];
      const steps = [];
      for (const [w, h] of [[1366, 768], [390, 844]]) {
        steps.push(
          { viewport: { w, h } },
          { nav: `${vite.url}/api/pilot/linkedin/grun-resorts` },
          ...(w === 1366 ? [{ waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 }, ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' }] : []),
          { waitFor: loaded, timeout: 30000 }, { wait: 400 }, { as: `old${w}`, eval: view },
          ...pick('brand', 'stilt-studios'), { as: `stilt${w}`, eval: view },
          { as: `focus${w}`, eval: `document.activeElement.name` },
          ...pick('periode', '30'), ...pick('brand', 'semua'), { as: `both${w}`, eval: view },
          ...pick('platform', 'pinterest'), { as: `none${w}`, eval: view },
          ...pick('platform', 'semua'), { as: `all${w}`, eval: view },
          { as: `rows${w}`, eval: `[...document.querySelectorAll('.analysis .primary-view .mark')].map((el) => el.ariaLabel.split(':')[0]).sort()` },
          { eval: `(() => { window.saved = []; const create = URL.createObjectURL; URL.createObjectURL = (blob) => { saved.push([blob.type, blob.size]); return create(blob); }; for (const format of ['pdf', 'html']) document.querySelector('#reader [data-format=' + format + ']').click(); return true; })()` },
          { as: `saved${w}`, waitFor: `saved.length === 2 && saved.every(([, size]) => size > 3000)`, timeout: 10000 },
          { nav: `${vite.url}/?r=${w}#social-media/linkedin/stilt-studios` }, { waitFor: loaded, timeout: 30000 }, { as: `refresh${w}`, eval: view },
        );
      }
      const v = (await interact(steps)).named;
      for (const w of [1366, 390]) {
        const at = (name) => v[name + w];
        assert.deepEqual([at('old').hash, at('old').title, at('old').filters], ['#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=grun-resorts', 'Social Media', 'linkedin,grun-resorts,tayangan,7'], `${w}: tautan LinkedIn lama`);
        assert.deepEqual(at('old').kpis, ['Tayangan GRÜN Resorts', 'Engagement rate GRÜN Resorts']);
        assert.deepEqual(at('stilt').kpis, ['Tayangan Stilt Studios', 'Engagement rate Stilt Studios']);
        assert.equal(at('focus'), 'brand', `${w}: fokus tetap di filter`);
        assert.equal(at('both').kpis.length, 4, `${w}: kedua brand terpisah`);
        assert.ok(at('both').charts > 4 && ['Reach', 'Engagement', 'Engagement rate', 'Pertumbuhan followers', 'Performa konten'].every((name) => at('both').names.includes(name)), `${w}: semua grafik tampil langsung: ${at('both').names.join()}`);
        assert.match(at('none').absent, /Pinterest/, `${w}: kanal tanpa akses menyebut alasannya`);
        assert.deepEqual([at('none').charts, at('none').extra], [0, 0], `${w}: tanpa angka pengganti`);
        assert.deepEqual(at('rows'), ['Instagram · GRÜN Resorts', 'LinkedIn · GRÜN Resorts', 'LinkedIn · Stilt Studios'], `${w}: tidak dijumlahkan lintas platform`);
        assert.equal(at('saved'), true);
        assert.equal(at('refresh').filters, 'linkedin,stilt-studios,tayangan,7');
        for (const name of ['old', 'stilt', 'both', 'none', 'all', 'refresh']) assert.deepEqual([at(name).frames, at(name).wide, at(name).extra], [0, false, 0], `${name} ${w}`);
      }
      assert.equal(office.state.luna, 0, 'analisis dikirim ke Luna');
    } finally {
      await stop(vite);
      await office.stop();
    }
  });
  await step(CONTEXT_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      const visit = (hash, key) => [{ eval: `(location.hash = ${JSON.stringify(hash)}, true)` }, { waitFor: `document.getElementById('reader').dataset.key === ${JSON.stringify(key)} && document.querySelector('#reader .analysis > *, #reader .report-body') && !document.querySelector('#reader [aria-busy=true]')`, timeout: 15000 }, { wait: 250 }];
      const chip = `({ text: document.getElementById('ask-about').textContent, draft: document.getElementById('input').value, open: !document.getElementById('ask').hidden })`;
      const steps = [];
      for (const [w, h] of [[1366, 768], [390, 844]]) {
        steps.push(
          { viewport: { w, h } }, { nav: `${vite.url}/?k=${w}#ruang-koordinator` },
          ...(w === 1366 ? [{ waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 }, ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' }] : []),
          { waitFor: `!document.getElementById('loading') && ${filled}`, timeout: 30000 },
          { eval: `(() => { window.bodies = []; const send = window.fetch; window.fetch = (url, init) => { if (String(url).includes('/api/chat')) bodies.push(JSON.parse(init.body)); return send(url, init); }; return true; })()` },
          { as: `closed${w}`, eval: `document.getElementById('ask').hidden` },
          ...visit('#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=stilt-studios&periode=30', 'fungsi:social-media'),
          ...clickOn('#reader-ask'), { waitFor: `!document.getElementById('ask').hidden` }, { wait: 400 },
          ...clickOn('#input'), { type: 'draf manajer' }, { as: `social${w}`, eval: chip },
          { as: `placed${w}`, eval: `(() => { const box = (el) => el.getBoundingClientRect(), of = (s) => box(document.querySelector(s)); const who = of('#ask .who'), close = of('#ask-close'), form = of('#composer'); return { row: Math.abs(who.top + who.bottom - close.top - close.bottom) < 8 && who.right <= close.left, clear: [...document.querySelectorAll('.toast')].map(box).filter((r) => r.width).every((r) => r.bottom <= form.top || r.right <= form.left || r.left >= form.right) }; })()` },
          // Berpindah modul mengganti konteksnya, bukan tulisan manajer.
          ...visit('#ruang-koordinator/fungsi/pricing-yielding?properti=uluwatu&rentang=90', 'fungsi:pricing-yielding'),
          { eval: `(document.getElementById('ask').hidden && document.getElementById('reader-ask').click(), true)` }, { wait: 400 }, { as: `pricing${w}`, eval: chip },
          ...visit('#ruang-koordinator/fungsi/sales-pick-up?laporan=pick-up&properti=canggu&periode=terakhir', 'fungsi:sales-pick-up'),
          { eval: `(document.getElementById('ask').hidden && document.getElementById('reader-ask').click(), true)` }, { wait: 400 }, { as: `sales${w}`, eval: chip },
          { eval: `(() => { const input = document.getElementById('input'); input.value = 'Berapa room nights?'; input.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('composer').requestSubmit(); return true; })()` },
          { waitFor: `!document.querySelector('#messages [aria-busy]') && document.querySelectorAll('.msg.assistant').length > 0`, timeout: 15000 },
          { as: `asked${w}`, eval: `({ body: bodies.at(-1), user: document.querySelector('.msg.user .bubble').textContent, about: document.querySelector('.msg-about')?.textContent, answer: [...document.querySelectorAll('.msg.assistant')].at(-1).innerText })` },
          // Konteks dapat dilepas; pertanyaan berikutnya tidak membawanya.
          { eval: `(document.querySelector('#ask-about button').click(), true)` }, { wait: 150 }, { as: `dropped${w}`, eval: chip },
          { eval: `(() => { const input = document.getElementById('input'); input.value = 'Halo'; input.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('composer').requestSubmit(); return true; })()` },
          { waitFor: `bodies.length === 2 && !document.querySelector('#messages [aria-busy]')`, timeout: 15000 }, { as: `free${w}`, eval: `bodies.at(-1).context ?? null` },
          // Laporan historis membawa ID dan versinya.
          { eval: `(async () => { const { reports } = await (await fetch('/api/office/feed', { headers: { 'x-access-code': sessionStorage.getItem('grun-ai-office.code') } })).json(); window.old = reports.find(({ id }) => /^\\d{4}-.*\\.revenue-yield$/.test(id)).id; location.hash = '#ruang-koordinator/laporan/' + old; return true; })()` },
          { waitFor: `document.getElementById('reader').dataset.key === 'laporan:' + old && document.querySelector('#reader .report-body')`, timeout: 10000 }, { wait: 300 },
          { eval: `(document.getElementById('ask').hidden && document.getElementById('reader-ask').click(), true)` }, { wait: 400 },
          { as: `stored${w}`, eval: `({ version: old.split('.').slice(0, 2).join('.'), ...${chip} })` },
          { eval: `(sessionStorage.removeItem('grun-ai-office.draft'), localStorage.clear(), true)` },
        );
      }
      const v = (await interact(steps)).named;
      for (const w of [1366, 390]) {
        const at = (name) => v[name + w];
        assert.equal(at('closed'), true, `${w}: percakapan tidak terbuka sendiri`);
        assert.deepEqual(at('placed'), { row: true, clear: true }, `${w}: kepala percakapan satu baris dan kolom pesannya tidak tertutup`);
        assert.match(at('social').text, /Social Media.*LinkedIn.*Stilt Studios.*2026/, `${w}: platform, brand, periode`);
        assert.match(at('pricing').text, /Pricing & Yielding.*Uluwatu.*202[67].*90 hari/, `${w}: properti dan tanggal inap`);
        assert.match(at('sales').text, /Sales & Pick Up.*Pick Up.*Canggu/, `${w}: laporan dan properti`);
        for (const name of ['social', 'pricing', 'sales']) assert.equal(at(name).draft, 'draf manajer', `${w} ${name}: tulisan manajer tidak diganti`);
        assert.equal(at('asked').body.context.module, 'sales-pick-up');
        assert.match(at('asked').body.context.query, /properti=canggu/);
        assert.equal(at('asked').body.messages.at(-1).content, 'Berapa room nights?', `${w}: pertanyaan terkirim apa adanya`);
        assert.match(at('asked').about, /Pick Up.*Canggu/);
        assert.match(at('asked').answer, /Pick Up · GRÜN Canggu[\s\S]*Room nights: \d+/);
        assert.ok(!/Canggu/.test(at('dropped').text) && at('free') === null, `${w}: ${JSON.stringify([at('dropped'), at('free')])}`);
        assert.ok(at('stored').text.includes(at('stored').version), `${w}: ${JSON.stringify(at('stored'))}`);
      }
    } finally {
      await stop(vite);
      await office.stop();
    }
  });
  await step(MOTION_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      // Hasil berikutnya dibuat dari laporan terbaru: `change` mengubah versinya, lalu halaman memeriksa seperti biasa.
      const patch = `(() => { const get = window.fetch; window.change = null; window.checks = 0;
        window.fetch = async (url, init) => { const sent = window.change; const res = await get(String(url).replace(/(reports\\/)uji-\\d+/, (_, path) => path + window.real), init); if (!String(url).endsWith('/api/office/feed')) return res; window.checks += 1; const body = await res.json(); await window.held;
          const at = body.reports.findIndex((entry) => entry.agent !== 'coordinator');
          window.real = body.reports[at].id;
          if (sent) body.reports.splice(at, 0, { ...structuredClone(body.reports[at]), property: 'GRÜN Uluwatu', period: '22 Desember 2026 · tanggal booking WITA', ...sent });
          return new Response(JSON.stringify(body), { status: 200 }); }; return true; })()`;
      const kpis = (booking, nights, revenue, adr) => ['Booking', 'Room nights', 'Revenue booked', 'ADR'].map((label, at) => ({ label, value: [booking, nights, revenue, adr][at] }));
      // Kolom digit yang pernah bergulir di Revenue booked, posisinya, dan tepi kiri ADR di sebelahnya, sampai semuanya diam.
      const update = (change) => ({ eval: `(async () => { window.change = ${JSON.stringify(change)}; const checks = window.checks; const cells = () => [...document.querySelectorAll('#desk-latest .kpis dd')]; const lefts = new Set(), places = new Set(), columns = new Set(); let read = '', glow = false;
        document.dispatchEvent(new Event('visibilitychange'));
        for (const end = performance.now() + 2300; performance.now() < end;) { await new Promise((go) => setTimeout(go, 16)); const now = cells(); if (now[3]) lefts.add(Math.round(now[3].getBoundingClientRect().left)); glow ||= document.getElementById('desk-latest').classList.contains('fresh');
          const reels = [...now[2]?.querySelectorAll('.reel') || []]; if (reels.length) { read ||= now[2].querySelector('.sr').textContent; for (const reel of reels) columns.add(reel.textContent); places.add(Math.round(reels[0].getBoundingClientRect().top * 10)); } }
        // Mesin yang sibuk menggulir lebih lama. Nilai akhirnya dibaca setelah digitnya berhenti.
        for (const limit = performance.now() + 5000; performance.now() < limit && document.querySelector('#desk-latest .kpis .reel');) await new Promise((go) => setTimeout(go, 50));
        return { rolled: columns.size, columns: [...columns].join(' '), places: places.size, read, glow, lefts: lefts.size, final: cells().map((el) => el.textContent), checked: window.checks - checks, id: document.querySelector('#desk-latest .report').dataset.report }; })()` });
      const one = { id: 'uji-1', kpis: kpis('12', '31', 'Rp120.840.255', 'Rp3.554.125') };
      const two = { id: 'uji-2', kpis: kpis('14', '35', 'Rp125.900.000', 'Rp3.597.143') };
      const other = { id: 'uji-3', property: 'GRÜN Canggu', kpis: kpis('3', '7', 'Rp14.000.000', 'Rp2.000.000') };
      const top = `document.querySelector('.reader-scroll').scrollTop`;
      const wheelAt = (selector, by) => ({ wheel: `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left + r.width / 2, y: Math.min(Math.max(r.top + 40, 120), innerHeight - 40), by: ${by} }; })()` });
      // Panggilan requestAnimationFrame per bingkai: satu untuk kantor. Loop tambahan akan menambahnya.
      const loops = `(async () => { const ask = window.requestAnimationFrame; let calls = 0, frames = 0; window.requestAnimationFrame = (run) => { calls += 1; return ask.call(window, run); };
        await new Promise((done) => { const count = () => { frames += 1; if (frames > 40) done(); else ask.call(window, count); }; ask.call(window, count); }); window.requestAnimationFrame = ask; return Math.round(calls / frames); })()`;
      // Polling 60 detik ditahan selama pengukuran, jadi yang terhitung hanya pemeriksaan yang dipicu buka-tutup.
      const cycles = `(async () => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }); const plan = window.setInterval; let timers = 0; window.setInterval = (...args) => { timers += 1; return plan(...args); }; const checks = window.checks;
        const rest = (ms) => new Promise((go) => setTimeout(go, ms));
        for (let at = 0; at < 8; at += 1) { document.getElementById('chips-more').click(); await rest(at % 2 ? 60 : 420); document.getElementById('chips-more').click(); await rest(at % 2 ? 60 : 320);
          document.getElementById('notice-button').click(); await rest(at % 2 ? 60 : 420); document.getElementById('notice-button').click(); await rest(at % 2 ? 60 : 320);
          document.getElementById('ask-open').click(); await rest(at % 2 ? 60 : 420); document.getElementById('ask-close').click(); await rest(at % 2 ? 60 : 320);
          document.querySelector('#desk-latest [data-focus=baca]').click(); await rest(at % 2 ? 60 : 420); document.getElementById('reader-close').click(); await rest(at % 2 ? 60 : 360); }
        const running = () => document.getAnimations().filter((a) => a.playState === 'running').length;
        await rest(1000); for (let at = 0; at < 30 && running(); at += 1) await rest(100); window.setInterval = plan; delete document.hidden;
        return { timers, checks: window.checks - checks, menu: document.getElementById('more-menu').hidden, notices: document.getElementById('notice-menu').hidden, ask: document.getElementById('ask').hidden, reader: document.getElementById('reader').hidden, card: document.getElementById('desk-latest').style.opacity, moving: document.getAnimations().filter((a) => a.playState === 'running').length, left: [...document.querySelectorAll('.glass[style*="width"], .glass-body[style*="clip"], #reader [style*="transform"], .desk [style*="transform"]')].map((el) => el.cloneNode().outerHTML) }; })()`;
      // Kontras teks terhadap permukaan aktualnya. Kaca dihitung di atas hitam, keadaan terburuk yang mungkin di kantor.
      const audit = `(() => {
        const parse = (text) => { const n = text.match(/[\\d.]+/g).map(Number); return { rgb: n.slice(0, 3), a: n[3] ?? 1 }; };
        const over = (top, under) => top.rgb.map((c, i) => c * top.a + under[i] * (1 - top.a));
        const light = (rgb) => { const [r, g, b] = rgb.map((c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
        const surface = (el) => { const layers = []; for (let at = el; at; at = at.parentElement) { const glass = at.matches('.glass-body') && at.parentElement.querySelector('.glass'); layers.push(parse(getComputedStyle(at).backgroundColor)); if (glass) return [...layers, parse(getComputedStyle(glass).backgroundColor)].reduceRight((under, layer) => over(layer, under), [0, 0, 0]); }
          return layers.reduceRight((under, layer) => over(layer, under), [255, 255, 255]); };
        const sizes = new Set(), weights = new Set(), heavy = new Set(), fonts = new Set(), low = []; let least = 21, soft = 21;
        const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode(); node; node = walker.nextNode()) { const el = node.parentElement; if (!node.data.trim() || el.closest('script, style, svg, .tag, :disabled') || !el.checkVisibility({ visibilityProperty: true, opacityProperty: true }) || !el.getBoundingClientRect().width) continue;
          const style = getComputedStyle(el); sizes.add(style.fontSize); weights.add(style.fontWeight); fonts.add(style.fontFamily.split(',')[0]); if (style.fontWeight === '600') heavy.add(el.tagName + (el.closest('.kpis, .figure, .totals') ? '' : '?'));
          const under = surface(el), ink = parse(style.color); const [a, b] = [light(over(ink, under)), light(under)].sort((x, y) => y - x); const ratio = (a + 0.05) / (b + 0.05);
          least = Math.min(least, ratio); if (style.color === 'rgb(82, 95, 88)') soft = Math.min(soft, ratio); if (ratio < 4.5) low.push([ratio.toFixed(2), el.className || el.tagName, node.data.trim().slice(0, 30)].join(' ')); }
        const icons = [...document.querySelectorAll('svg.ico')].filter((el) => el.checkVisibility() && el.getBoundingClientRect().width).map((el) => [getComputedStyle(el).width, getComputedStyle(el).strokeWidth].join(' '));
        return { low, sizes: [...sizes], weights: [...weights], heavy: [...heavy].filter((tag) => tag.endsWith('?')), fonts: [...fonts], icons: [...new Set(icons)], least: Math.round(least * 100) / 100, soft: Math.round(soft * 100) / 100 }; })()`;
      const AUDITS = ['auditMenu', 'auditNotices', 'auditOps', 'auditSales', 'auditAsk', 'auditPage', 'auditReader', 'auditArchive'];
      const v = (await interact([
        { viewport: { w: 1366, h: 768 } },
        ...enter(office),
        { waitFor: `!document.getElementById('loading') && document.getElementById('stage').dataset.settled === '1'`, timeout: 30000 },
        ...clickOn('#chips-more'), { wait: 500 },
        { as: 'auditMenu', eval: audit },
        { key: 'Escape' }, { as: 'menuClosed', waitFor: `document.getElementById('more-menu').hidden && document.activeElement.id === 'chips-more'` },
        ...clickOn('#notice-button'), { waitFor: `document.querySelectorAll('#notice-list .notice').length > 2` }, { wait: 500 },
        { as: 'auditNotices', eval: audit },
        { key: 'Escape' }, { as: 'noticesClosed', waitFor: `document.getElementById('notice-menu').hidden && document.activeElement.id === 'notice-button'` },
        // Analisis dua fungsi di Koordinator: laporan ruang Operations dan Sales & Pick Up.
        { eval: `(location.hash = '#operations-desk', true)` }, { waitFor: `document.getElementById('reader').dataset.key === 'fungsi:operations' && document.querySelector('#reader .analysis .summary')`, timeout: 15000 }, { wait: 900 },
        { as: 'auditOps', eval: audit },
        { eval: `(location.hash = '#reporting-desk/sales-production', true)` }, { waitFor: `document.getElementById('reader').dataset.key === 'fungsi:sales-pick-up' && document.querySelector('#reader .analysis .summary')`, timeout: 20000 }, { wait: 900 },
        { as: 'auditSales', eval: audit },
        { eval: patch },
        // Dari kantor ke halaman: kantor memudar sementara halamannya datang, lalu berhenti digambar. Tanpa GPU kantor 3D
        // hanya sempat beberapa bingkai, jadi yang diperiksa keadaan antaranya.
        { eval: `(document.getElementById('home').click(), true)` }, { wait: 900 },
        { as: 'travel', eval: `(async () => { const stage = document.getElementById('stage'); const seen = new Set(); document.getElementById('room').click(); let both = false;
          for (const end = performance.now() + 900; performance.now() < end;) { await new Promise((go) => requestAnimationFrame(go)); const at = Number(getComputedStyle(stage).opacity); if (stage.style.transform) seen.add(at.toFixed(2)); both ||= stage.style.transform !== '' && at > 0.05 && at < 0.95 && !document.getElementById('workspace').hidden; }
          return { both, steps: seen.size > 1, crossing: document.body.classList.contains('crossing'), left: stage.getAttribute('style') || '', hidden: getComputedStyle(stage).visibility }; })()` },
        { waitFor: filled, timeout: 20000 }, { wait: 600 },
        { as: 'firstTick', ...update(one) }, { as: 'moved', ...update(two) }, { as: 'same', ...update(two) }, { as: 'scoped', ...update(other) },
        // Laporan terbit saat pemeriksaan sebelumnya masih berjalan: satu pemeriksaan susulan menampilkannya, tanpa menunggu polling.
        { as: 'late', eval: `(async () => { const shown = () => document.querySelector('#desk-latest .report').dataset.report; const rest = (ms) => new Promise((go) => setTimeout(go, ms)); const was = shown(), checks = window.checks; let open; window.held = new Promise((go) => { open = go; });
          document.dispatchEvent(new Event('visibilitychange')); await rest(300); window.change = ${JSON.stringify({ ...one, id: 'uji-5' })}; for (let at = 0; at < 3; at += 1) document.dispatchEvent(new Event('visibilitychange'));
          await rest(300); const during = [window.checks - checks, shown() === was]; window.held = null; open(); for (let at = 0; at < 60 && shown() !== 'uji-5'; at += 1) await rest(50); const glow = document.getElementById('desk-latest').classList.contains('fresh'); await rest(2000); return { during, shown: shown(), checks: window.checks - checks, glow }; })()` },
        // Pemeriksaan dengan data yang sama: grafik papan dan laporan tetap simpul yang sama, tanpa animasi.
        { as: 'unmoved', eval: `(async () => { const plots = [...document.querySelectorAll('.desk .plot')], bars = [...document.querySelectorAll('.desk .plot :is(.mark i, path)')]; const checks = window.checks; document.dispatchEvent(new Event('visibilitychange')); let moving = 0; for (const end = performance.now() + 900; performance.now() < end;) { await new Promise((go) => setTimeout(go, 16)); moving = Math.max(moving, document.querySelectorAll('.desk .plot.waiting').length, document.getAnimations().filter((a) => a.effect?.target?.closest?.('.desk .plot')).length); } return { plots: plots.length > 1 && plots.every((el) => el.isConnected), drawn: bars.length > 1, lost: bars.filter((el) => !el.isConnected).length, moving, checked: window.checks - checks }; })()` },
        // Baris fungsi berpindah menjadi kepala kartu utama, lalu semuanya diam tanpa sisa gaya.
        { as: 'swappedCard', eval: `(async () => { const card = document.getElementById('desk-latest'), row = document.querySelector('#desk-agents .row'); const was = card.querySelector('.report').dataset.report; row.focus({ preventScroll: true }); row.click(); const places = new Set(); let start = null;
          for (const end = performance.now() + 1300; performance.now() < end;) { await new Promise((go) => requestAnimationFrame(go)); const title = card.querySelector('h3'); if (card.querySelector('.report').dataset.report === was) continue; const top = Math.round(title.getBoundingClientRect().top); start ??= top; places.add(top); }
          const out = { travelled: places.size > 3, below: start > card.querySelector('h3').getBoundingClientRect().top, left: [card, ...card.querySelectorAll('*'), document.getElementById('desk-agents'), document.getElementById('desk-past')].filter((el) => /transform|opacity|z-index/.test(el.getAttribute('style') || '')).length, marked: document.querySelector('.marker').hidden, focus: document.activeElement === row };
          document.getElementById('latest-back').click(); await new Promise((go) => setTimeout(go, 1100)); return { ...out, back: card.querySelector('.report').dataset.report === was }; })()` },
        // Pemeriksaan berikutnya menjaga rincian yang terbuka, posisi, dan fokus.
        { as: 'grown', eval: `(async () => { const glass = document.querySelector('#reader > .glass'), row = document.getElementById('desk-latest'); const from = row.getBoundingClientRect(); row.querySelector('[data-focus=baca]').click(); const heights = [], titles = new Set();
          for (const end = performance.now() + 700; performance.now() < end;) { heights.push(Math.round(glass.getBoundingClientRect().height)); titles.add(Math.round(document.getElementById('reader-title').getBoundingClientRect().top)); await new Promise((go) => requestAnimationFrame(go)); }
          await new Promise((go) => setTimeout(go, 500)); heights.push(Math.round(glass.getBoundingClientRect().height)); // tanpa GPU bingkainya jarang; pegasnya diberi waktu selesai
          return { start: Math.abs(heights[0] - from.height) < 6, steps: new Set(heights).size, title: titles.size, frames: heights.length, end: heights.at(-1) === Math.round(document.getElementById('reader').getBoundingClientRect().height) }; })()` },
        // Analisis fungsi lebih panjang daripada panelnya, jadi gulir dan grafiknya diuji di sana.
        { eval: `(location.hash = '#ruang-koordinator/fungsi/sales-pick-up', true)` }, { waitFor: `document.getElementById('reader').dataset.key === 'fungsi:sales-pick-up' && document.querySelector('#reader .analysis .summary')`, timeout: 15000 },
        { waitFor: `document.querySelector('.reader-scroll').dataset.scroll === 'halus'` }, { wait: 900 },
        { as: 'charted', eval: `({ bars: document.querySelectorAll('#reader .plot :is(i, path)').length > 0, waiting: [...document.querySelectorAll('#reader .plot.waiting')].filter((el) => el.getBoundingClientRect().top < document.querySelector('.reader-scroll').getBoundingClientRect().bottom).length })` },
        // Keyboard pada grafik: satu perhentian Tab, panah berpindah dan menyebut angka.
        { eval: `(window.picked = document.querySelector('#reader .plot .mark[tabindex="0"]'), picked.closest('.plot').scrollIntoView({ block: 'center' }), picked.focus({ preventScroll: true, focusVisible: true }), true)` },
        { key: 'ArrowRight' }, { key: 'ArrowLeft' }, { wait: 150 },
        { as: 'pointed', eval: `(() => { const at = document.activeElement, figure = at.closest('.chart'), tip = figure?.querySelector('.tip'); const box = tip?.getBoundingClientRect(), frame = figure?.getBoundingClientRect(); return { mark: at.matches('.mark'), stops: figure?.querySelectorAll('.mark[tabindex="0"]').length, told: tip && !tip.hidden && [...tip.querySelectorAll('b')].every((el) => at.ariaLabel.includes(el.textContent)), inside: box && box.left >= frame.left - 1 && box.right <= frame.right + 1 }; })()` },
        // Ukuran lain memakai batang yang sama dengan urutan dan angkanya sendiri.
        { as: 'switched', eval: `(async () => { const figure = [...document.querySelectorAll('#reader .chart')].find((el) => el.querySelector('.measures button')); if (!figure) return null; const read = () => [...figure.querySelectorAll('.mark')].map((el) => el.ariaLabel).join('|'); const was = read(), node = figure.querySelector('.mark'); figure.querySelectorAll('.measures button')[1].click(); await new Promise((go) => setTimeout(go, 500)); return { changed: read() !== was, kept: node.isConnected, pressed: figure.querySelectorAll('.measures [aria-pressed=true]').length }; })()` },
        { eval: `(document.querySelector('.reader-scroll').scrollTop = 0, true)` }, { wait: 300 },
        // Roda halus dan keyboard di dalam laporan; halaman di belakangnya diam.
        { eval: `(window.trace = [], document.querySelector('.reader-scroll').addEventListener('scroll', () => trace.push(${top})), true)` },
        wheelAt('.reader-scroll', 200), { wait: 900 },
        { as: 'wheeled', eval: `({ top: Math.round(${top}), steps: new Set(trace).size, page: document.getElementById('workspace').scrollTop })` },
        { eval: `(document.querySelector('.reader-scroll').scrollTop = 0, document.querySelector('.reader-scroll').focus({ preventScroll: true }), true)` }, { wait: 200 },
        { key: 'PageDown' }, { wait: 900 },
        { as: 'paged', eval: `${top} > 100` },
        { eval: `(document.querySelector('.reader-scroll').scrollTop = 120, document.querySelector('#reader-actions [data-format=pdf]').focus({ preventScroll: true }), true)` }, { wait: 200 },
        { eval: `(window.kept = { key: document.getElementById('reader').dataset.key, focus: document.activeElement, part: document.querySelector('#reader .summary') }, true)` },
        { as: 'arrive', ...update({ ...other, id: 'uji-4', findings: ['Satu temuan baru tanpa angka yang menambah tinggi laporan.', 'Temuan kedua.', 'Temuan ketiga.'] }) },
        { as: 'steady', eval: `({ focus: document.activeElement === kept.focus, open: document.getElementById('reader').dataset.key === kept.key && kept.part.isConnected, top: Math.round(${top}) })` },
        { as: 'auditReader', eval: audit },
        { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        ...clickOn('#past-open'), { wait: 700 }, { as: 'auditArchive', eval: audit }, { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        // Tombol pembaruan menandai pemeriksaan yang sedang berjalan, dan berhenti bersama pemeriksaannya.
        { as: 'checking', eval: `(async () => { const button = document.getElementById('board-update'); button.click(); await new Promise((go) => setTimeout(go, 0)); const during = [button.ariaBusy, document.getElementById('board').ariaBusy, button.disabled]; for (let at = 0; at < 200 && button.disabled; at += 1) await new Promise((go) => setTimeout(go, 50)); return { during, after: [button.ariaBusy, document.getElementById('board').ariaBusy, button.disabled] }; })()` },
        ...clickOn('#ask-open'), { wait: 500 },
        { eval: `(() => { const list = document.getElementById('messages'); list.insertAdjacentHTML('beforeend', '<div id="uji-tinggi" style="flex:none;height:3000px"></div>'); list.scrollTop = 0; window.talk = []; list.addEventListener('scroll', () => talk.push(Math.round(list.scrollTop))); return true; })()` },
        { as: 'talking', waitFor: `document.getElementById('messages').dataset.scroll === 'halus'` },
        wheelAt('#messages', 300), { wait: 900 },
        { as: 'nested', eval: `({ inner: document.getElementById('messages').scrollTop, steps: new Set(talk).size, page: document.getElementById('workspace').scrollTop })` },
        // Keyboard langsung memakai gulir bawaan, dan isi yang kembali muat mematikan Lenis.
        { eval: `(document.getElementById('messages').scrollTop = 0, document.getElementById('messages').focus({ preventScroll: true }), true)` }, { wait: 200 },
        { key: 'PageDown' }, { wait: 700 },
        { as: 'talkPaged', eval: `document.activeElement.id === 'messages' ? document.getElementById('messages').scrollTop > 100 : 'tanpa fokus'` },
        { eval: `(document.getElementById('uji-tinggi').remove(), true)` },
        { as: 'settled', waitFor: `document.getElementById('messages').dataset.scroll === 'bawaan'` },
        { as: 'auditAsk', eval: audit },
        ...clickOn('#ask-close'), { wait: 400 },
        { as: 'loopsBefore', eval: loops }, { as: 'cycled', eval: cycles }, { as: 'loopsAfter', eval: loops },
        { as: 'auditPage', eval: audit },
        // Reduced motion: gulir bawaan, angka akhir langsung, dan tidak ada animasi yang tersisa.
        { media: 'reduce' }, { wait: 300 },
        { as: 'calmTick', ...update(one) }, { as: 'calmMoved', ...update(two) },
        { as: 'calmMenu', eval: `(() => { document.getElementById('chips-more').click(); const open = [document.getElementById('more-menu').hidden, document.getAnimations().filter((a) => a.playState === 'running').length]; document.getElementById('chips-more').click(); return [...open, document.getElementById('more-menu').hidden]; })()` },
        { as: 'calmSwap', eval: `(async () => { const row = document.querySelector('#desk-agents .row'), item = row.closest('.item'); row.click(); await new Promise((go) => setTimeout(go, 400)); return [document.querySelector('#desk-latest .report').dataset.report === item.dataset.report, document.getAnimations().filter((a) => a.playState === 'running').length]; })()` },
        { as: 'calmReader', eval: `(() => { document.querySelector('#desk-latest [data-focus=baca]').click(); const glass = document.querySelector('#reader > .glass').getBoundingClientRect(), panel = document.getElementById('reader').getBoundingClientRect(); return [document.getElementById('reader').hidden, glass.height === panel.height, document.getAnimations().filter((a) => a.playState === 'running').length]; })()` },
        { eval: `(location.hash = '#ruang-koordinator/fungsi/sales-pick-up', true)` }, { waitFor: `document.getElementById('reader').dataset.key === 'fungsi:sales-pick-up' && document.querySelector('#reader .analysis .summary')`, timeout: 15000 },
        { wait: 300 },
        { as: 'calmScroll', eval: `document.querySelector('.reader-scroll').dataset.scroll` },
        { as: 'calmBars', eval: `document.querySelectorAll('#reader .waiting').length` },
        wheelAt('.reader-scroll', 200), { wait: 600 },
        { as: 'calmWheel', eval: `${top} > 100` },
      ])).named;
      assert.deepEqual([v.menuClosed, v.noticesClosed], [true, true], 'Escape menutup menu Tim dan notifikasi ke tombolnya');
      const final = (change) => change.kpis.map(({ value }) => value);
      assert.deepEqual(v.moved.final, final(two), 'nilai akhir ticker sama dengan data');
      // Rp120.840.255 ke Rp125.900.000: setiap kolom mulai dari digit lama dan berhenti di digit baru.
      assert.equal(v.moved.read, two.kpis[2].value, 'pembaca layar langsung mendapat nilai akhirnya');
      assert.ok(v.moved.rolled >= 5 && v.moved.places > 5 && v.moved.columns.includes('012') && v.moved.columns.includes('56789'), `digit bergulir: ${JSON.stringify(v.moved)}`);
      assert.equal(v.moved.glow, true, 'hasil baru disorot');
      assert.equal(v.moved.lefts, 1, 'angka di sebelahnya tidak bergeser');
      assert.deepEqual([v.same.rolled, v.same.glow && v.same.id !== 'uji-2', v.same.checked], [0, false, 1], 'data yang sama tidak memutar ulang');
      assert.deepEqual([v.scoped.final, v.scoped.rolled], [final(other), 0], 'cakupan baru langsung');
      assert.deepEqual(v.late, { during: [1, true], shown: 'uji-5', checks: 2, glow: true }, 'laporan yang terbit selama pemeriksaan berjalan');
      assert.deepEqual(v.travel, { both: true, steps: true, crossing: false, left: '', hidden: 'hidden' }, 'kantor ke halaman Koordinator');
      // Chrome uji menggambar tanpa GPU, jadi yang diperiksa adanya keadaan antara, bukan kehalusannya.
      assert.deepEqual(v.swappedCard, { travelled: true, below: true, left: 0, marked: false, focus: true, back: true }, 'baris menjadi kepala kartu utama');
      assert.deepEqual(v.calmSwap, [true, 0], 'reduced motion: kartunya langsung berganti');
      assert.ok(v.grown.start && v.grown.end && v.grown.steps > 3 && v.grown.title > 3, `kartu menjadi panel: ${JSON.stringify(v.grown)}`);
      assert.deepEqual(v.charted, { bars: true, waiting: 0 }, 'grafik yang terlihat sudah tumbuh');
      assert.deepEqual(v.unmoved, { plots: true, drawn: true, lost: 0, moving: 0, checked: 1 }, 'polling dengan data sama tidak menggambar ulang grafik');
      assert.deepEqual(v.pointed, { mark: true, stops: 1, told: true, inside: true }, 'grafik dibaca dengan keyboard');
      assert.ok(!v.switched || v.switched.changed && v.switched.kept && v.switched.pressed === 1, `sakelar ukuran: ${JSON.stringify(v.switched)}`);
      assert.deepEqual(v.checking, { during: ['true', 'true', true], after: [null, null, false] }, 'tanda pembaruan');
      assert.equal(v.arrive.id, 'uji-4');
      assert.deepEqual(v.steady, { focus: true, open: true, top: 120 }, 'posisi baca, fokus, dan laporan yang terbuka');
      assert.ok(v.wheeled.top >= 190 && v.wheeled.top <= 210 && v.wheeled.steps > 5 && v.wheeled.page === 0, `roda: ${JSON.stringify(v.wheeled)}`);
      assert.equal(v.paged, true, 'PageDown menggulir laporan');
      assert.ok(v.nested.inner >= 290 && v.nested.inner <= 310 && v.nested.steps > 5 && v.nested.page === 0, `percakapan menggulir halus sendiri: ${JSON.stringify(v.nested)}`);
      assert.deepEqual([v.talking, v.talkPaged, v.settled], [true, true, true], 'gulir percakapan: halus, keyboard, lalu bawaan saat isinya muat');
      assert.deepEqual(v.cycled, { timers: 0, checks: 0, menu: true, notices: true, ask: true, reader: true, card: '', moving: 0, left: [] }, 'buka-tutup berulang');
      assert.equal(v.loopsAfter, v.loopsBefore, 'loop animasi tidak bertambah');
      for (const key of AUDITS) {
        const seen = v[key];
        assert.deepEqual([[seen.low].flat().filter(Boolean), [seen.heavy].flat().filter(Boolean)], [[], []], `${key}: kontras 4,5:1 dan bobot 600 hanya untuk angka`);
        assert.ok([seen.sizes].flat().every((size) => ['12px', '13px', '14px', '16px', '18px', '22px', '28px', '44px'].includes(size)), `${key}: ${seen.sizes}`);
        assert.ok([seen.weights].flat().every((weight) => ['400', '500', '600'].includes(weight)), `${key}: ${seen.weights}`);
        assert.deepEqual([[seen.fonts].flat().filter((name) => !/^"?(Segoe UI|Newsreader)"?$/.test(name)), [seen.icons].flat()], [[], ['16px 1.5px']], `${key}: ${seen.fonts}`);
      }
      assert.equal(v.calmScroll, 'bawaan');
      assert.deepEqual([v.calmMoved.final, v.calmMoved.rolled], [final(two), 0], 'reduced motion langsung');
      assert.deepEqual([v.calmReader, v.calmBars], [[false, true, 0], 0], 'reduced motion: panel dan grafik langsung utuh');
      assert.deepEqual(v.calmMenu, [false, 0, true]);
      assert.equal(v.calmWheel, true);
      return `kontras terendah ${Math.min(...AUDITS.map((key) => v[key].least))}:1, teks sekunder ${Math.min(...AUDITS.map((key) => v[key].soft))}:1 (menu Tim ${v.auditMenu.soft}:1)`;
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
