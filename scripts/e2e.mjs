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
const PAGE_STEP = 'Halaman Koordinator satu layar: panel laporan, Hasil agen, Arsip, unduhan, laporan khusus, riwayat, dan notifikasi pada 1366×768 dan 390×844';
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
  if (only.test(PAGE_STEP) || only.test(MOTION_STEP)) {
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
    for (const agent of AGENTS) assert.ok(html.includes(`data-key="${agent.id}"`));
    assert.match(html, /data-key="operations-desk"/);
    // Satu tombol per karakter (9 agen + Operations), tanpa label ruang.
    assert.equal(new Set(html.match(/data-agent="[^"]+"/g) || []).size, 10);
    assert.doesNotMatch(html, /id="(?:report-panel|report-btn|room-chat)"/);
    assert.match(html, /<aside id="ops-panel"[^>]*hidden/);
  });
  await step('Navigasi: #lantai-2 dialihkan ke tampilan biasa, #coordinator membuka dashboard tanpa percakapan', async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const lift = await dom('#lantai-2');
    assert.equal(bodyAttr(lift, 'data-panel'), '', '#lantai-2 tidak membuka panel apa pun');
    assert.match(lift, /<aside id="ops-panel"[^>]*hidden/);
    const html = await dom('#coordinator');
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
      { as: 'agentPage', waitFor: `document.body.dataset.panel === 'page' && location.hash === '#ruang-koordinator/agen/social-media' && document.querySelector('#desk-agents .rows')` },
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
      { as: 'askLayout', eval: `(() => { const a = document.getElementById('ask').getBoundingClientRect(); return [...document.querySelectorAll('.desk-head, #desk-latest')].every((el) => { const r = el.getBoundingClientRect(); return r.right <= a.left || r.bottom <= a.top; }); })()` },
      { as: 'icons', eval: `[...document.querySelectorAll('svg.ico')].filter((s) => s.checkVisibility()).map((s) => { const r = s.getBoundingClientRect(); return r.width ? Math.round(r.width) + 'x' + Math.round(r.height) : null; }).filter(Boolean)` },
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
    assert.ok(v.icons.length >= 4 && v.icons.every((s) => s === '16x16'), `ikon seragam 16px: ${v.icons}`);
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
        { as: `blocks${w}`, eval: `({ inputs: document.querySelectorAll('#panel textarea').length, properties: document.getElementById('sales-property').length, periods: document.getElementById('sales-period').length, titles: [...document.querySelectorAll('#sales-report h3')].map((h) => h.textContent).join('|'), totals: [...document.querySelectorAll('#sales-report .totals dd')].map((d) => d.textContent).join('|'), lines: document.querySelectorAll('#sales-report .plot.line').length, charts: document.querySelectorAll('#sales-report .chart').length, wide: document.getElementById('sales').scrollWidth > document.getElementById('sales').clientWidth })` },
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
      assert.deepEqual(v[`blocks${w}`], { inputs: 0, properties: 3, periods: 7, titles: 'Pick Up|Fill-up target|Channels|Property × Channel|Price check Google Hotels|Sales by Channels|Day by day|Room Production|On the books|Today, hour by hour', totals: '5|17|Rp2.510.455|Rp147.674', lines: 0, charts: 7, wide: false }, `${w}: blok acuan`);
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
          return { hash: location.hash, title: document.querySelector('#workspace h1') && document.body.dataset.panel, panel: document.getElementById('panel').getAttribute('aria-hidden'), inputs: document.querySelectorAll('#panel textarea').length }; })()` },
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
        { as: `glance${w}`, eval: `(() => { const box = (s) => document.querySelector(s).getBoundingClientRect(); const board = document.getElementById('board-report'), page = document.getElementById('workspace');
          return { seen: ${w} === 390 || box('.board-main .context').bottom < innerHeight, order: box('#desk-latest').top < innerHeight / 2, next: ${w} === 390 || [...board.querySelectorAll('.board-item, .board-foot')].every((el) => el.getBoundingClientRect().bottom <= innerHeight), scroll: ${w} === 390 ? 0 : page.scrollHeight - page.clientHeight,
            figures: (board.innerText.match(/17/g) || []).length, topics: [...board.querySelectorAll('[data-topic]')].map((el) => el.dataset.topic).join(),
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
        { waitFor: `document.querySelector('.msg.error')`, timeout: 10000 },
        { as: `dropped${w}`, eval: `({ stuck: document.querySelectorAll('.say[data-from="rate-parity"], .say[data-from="coordinator"]').length, working: document.querySelectorAll('.tag.working').length, activity: !document.getElementById('task-activity').hidden, draft: document.getElementById('input').value })` },
        // Kabar selesai dari agen lain boleh terbaca sebentar, lalu hilang sendiri.
        { as: `quiet${w}`, waitFor: `!document.querySelector('.say')`, timeout: 8000 },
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
      assert.deepEqual(v[`glance${w}`], { seen: true, next: true, order: true, scroll: 0, figures: 1, topics: 'penjualan,b2b,yielding', tabs: 0, ask: true, saved: null }, `${w}: viewport pertama`);
      assert.equal(v[`draft${w}`], 'ok', `${w}: draf bertahan`);
      assert.deepEqual([v[`busy${w}`], v[`half${w}`]], [true, false], `${w}: teks tampil sebelum selesai`);
      assert.deepEqual(v[`talk${w}`], { same: true, sent: 1, arrived: 'msg user new|msg assistant new', short: true, sides: true, above: true }, `${w}: bubble`);
      assert.deepEqual(v[`history${w}`], { all: 4, moving: 0 }, `${w}: riwayat langsung tampil`);
      assert.equal(v[`delegated${w}`], true, `${w}: agen yang mendapat tugas terlihat bekerja`);
      assert.deepEqual(v[`dropped${w}`], { stuck: 0, working: 0, activity: false, draft: 'periksa paritas' }, `${w}: aktivitas hilang setelah koneksi putus`);
      assert.equal(v[`quiet${w}`], true, `${w}: semua bubble hilang sendiri`);
      assert.equal(v[`handed${w}`], true, `${w}: agen kedua terlihat bekerja`);
      assert.deepEqual(v[`finished${w}`], { stuck: 0, working: 0, activity: false }, `${w}: aktivitas hilang setelah jawaban selesai`);
    }
  });
  await step('Briefing pembuka: bubble Koordinator sementara, Morning Board, rincian, refresh, versi baru, hari baru, dan fokus pada 1366×768 dan 390×844', async () => {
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
        ...clickOn('[data-topic="penjualan"] h3 button'),
        { waitFor: `document.getElementById('reader').dataset.key === 'papan:penjualan' && !document.getElementById('reader').hidden` }, { wait: 500 },
        { as: `items${w}`, eval: `({ id: ${version}, text: document.querySelector('#board [data-topic="penjualan"]').textContent + document.getElementById('reader').textContent, wide: document.getElementById('workspace').scrollWidth > document.getElementById('workspace').clientWidth })` },
        ...clickOn('#reader-actions .primary'),
        { as: `detail${w}`, waitFor: `!document.getElementById('sales-report').hidden && !document.getElementById('sales-version').hidden && location.hash.startsWith('#reporting-desk/sales-production/')`, timeout: 8000 },
        { as: `target${w}`, eval: `({ rows: [...document.querySelectorAll('#sales-report .fill-row')].map((row) => row.textContent).join('|'), lines: document.querySelectorAll('#sales-report .plot[data-form=bullet]').length, text: document.getElementById('sales-report').textContent })` },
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
    return { zoom: devicePixelRatio, scrolled: document.getElementById('workspace').scrollTop, seen: ['h3', '.facts', '.data-status', '.kpis', '.primary'].every((s) => { const r = box('#desk-latest ' + s); return r.top >= 0 && r.bottom <= innerHeight; }), board: box('.board-main').top >= 0 && box('.board-main .context').bottom <= innerHeight, beside: board.right <= report.left && Math.abs(board.top - report.top) < 4 }; })()`;
  // Tinggi dokumen dan halaman di luar layar; panel dan arsip yang terbuka tidak boleh menambahnya.
  const rise = `(() => { const page = document.getElementById('workspace'); return { document: document.documentElement.scrollHeight - innerHeight, page: page.scrollHeight - page.clientHeight, top: page.scrollTop }; })()`;
  const whole = { wide: 0, page: 0, out: [], covered: [] };
  const enter = (office, hash = '') => [
    { nav: `${vite.url}/${hash}` },
    { waitFor: `document.getElementById('gate') && !document.getElementById('gate').hidden`, timeout: 45000 },
    ...clickOn('#gate-input'), { type: office.pin }, { key: 'Enter' },
    { waitFor: `document.getElementById('gate').hidden` },
  ];
  const filled = `document.querySelector('#desk-latest .primary') && !document.getElementById('board-report').hidden`;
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
        // Hasil agen yang baru terbit disebut sebentar di atas karakternya.
        { as: 'said', waitFor: `document.querySelector('.say button')`, timeout: 15000 },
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
          facts: [...document.querySelectorAll('#desk-latest .facts dt')].map((el) => el.textContent), reader: document.getElementById('reader').hidden, body: document.querySelectorAll('.desk-main table').length, plots: document.querySelectorAll('.desk-main .plot').length, actions: [...document.querySelectorAll('#desk-latest .report-actions button')].map((el) => el.innerText.trim().replace(/\\s+/g, ' ')), frames: document.querySelectorAll('iframe').length,
          counts: [...document.querySelectorAll('.list .count')].map((el) => el.textContent).join('|'), kinds: document.querySelectorAll('#desk-past .item').length,
          expected: new Set(found.agents.map(({ report }) => report).filter(Boolean)).size + '|' + found.reports.length, wanted: Math.min(new Set(found.reports.map(({ kind }) => kind)).size, 5) }; })()` },
        { as: 'latest', eval: `({ id: document.querySelector('#desk-latest .report').dataset.report, facts: [...document.querySelectorAll('#desk-latest .facts dd')].map((el) => el.textContent), status: document.querySelector('#desk-latest .data-status').textContent, kpis: document.querySelectorAll('#desk-latest .kpis dd').length })` },
        { as: 'first', eval: firstView },
        { as: 'fitDesk', eval: fit }, { as: 'riseDesk', eval: rise },
        { viewport: { w: 1920, h: 1080 } }, { wait: 400 },
        { as: 'firstWide', eval: firstView }, { as: 'fitWide', eval: fit }, { as: 'riseWide', eval: rise },
        ...clickOn('#desk-latest .primary'), { waitFor: `document.querySelector('#reader .reading')` }, { wait: 600 }, { as: 'riseWideDetail', eval: rise }, { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        { viewport: { w: 1366, h: 768 } }, { wait: 400 },
        // Kartunya menjadi panel dengan gulir sendiri; alamatnya ikut, tanpa menambah riwayat Back atau tinggi halaman.
        { eval: `(window.depth = history.length, window.card = JSON.stringify(document.getElementById('desk-latest').getBoundingClientRect()), true)` },
        ...clickOn('#desk-latest .primary'),
        { as: 'read', waitFor: `location.hash.startsWith('#ruang-koordinator/laporan/') && document.querySelector('#reader .reading') && document.querySelector('#reader table') && document.querySelector('#reader .plot')` },
        { wait: 700 },
        { as: 'detail', eval: `({ heads: [...document.querySelectorAll('#reader h4')].map((el) => el.textContent), actions: [...document.querySelectorAll('#reader-actions button')].map((el) => el.ariaLabel || el.innerText.trim().replace(/\\s+/g, ' ')), kpis: document.querySelectorAll('#reader .kpis').length, depth: history.length - depth, own: (() => { const el = document.querySelector('.reader-scroll'); return el.scrollHeight > el.clientHeight; })(), behind: document.getElementById('desk-main').inert, focus: document.activeElement.matches('.reader-scroll') })` },
        { as: 'fitDetail', eval: fit }, { as: 'riseDetail', eval: rise },
        // Ditutup: kembali ke kartunya, dan fokus kembali ke tombol asalnya.
        ...clickOn('#reader-close'), { waitFor: `document.getElementById('reader').hidden` },
        { as: 'closed', eval: `({ focus: document.activeElement === document.querySelector('#desk-latest .primary'), text: document.activeElement.innerText, same: JSON.stringify(document.getElementById('desk-latest').getBoundingClientRect()) === card, veil: document.getElementById('desk-latest').style.opacity, hash: location.hash, behind: document.getElementById('desk-main').inert })` },
        // Hasil agen: satu baris per laporan, dibuka di panel yang sama.
        { as: 'agents', waitFor: `document.querySelectorAll('#desk-agents .item[data-report]').length` },
        { as: 'agentRows', eval: `[...document.querySelectorAll('#desk-agents .item[data-report]')].map((el) => [el.querySelectorAll('.row-title').length, el.querySelectorAll('.finding').length, el.querySelectorAll('.data-status').length].join())` },
        ...clickOn('#desk-agents .row'),
        { as: 'expanded', waitFor: `location.hash.endsWith(document.querySelector('#desk-agents .item').dataset.report) && document.querySelector('#reader .reading')` },
        { eval: `(document.querySelector('#reader [data-format=pdf]').click(), document.querySelector('#reader [data-format=html]').click(), true)` },
        { as: 'savedResult', waitFor: `saved.length === 2` },
        { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        { as: 'folded', eval: `document.activeElement === document.querySelector('#desk-agents .row')` },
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
        { as: 'reading', waitFor: `/^#ruang-koordinator\\/laporan\\/[0-9a-f-]{36}$/.test(location.hash) && document.querySelectorAll('#reader table').length >= 2` }, { wait: 600 }, { as: 'fitBoth', eval: fit },
        // Laporan baru terbit saat yang lama dibaca: yang dibaca tetap, yang baru menunggu di tombolnya.
        { as: 'seeded', eval: `(async () => { window.held = document.getElementById('reader').dataset.key; for (const property of ['Canggu', 'Uluwatu', 'Canggu', 'Uluwatu']) await (await fetch('/api/chat', { method: 'POST', headers: { 'content-type': 'application/json', 'x-access-code': sessionStorage.getItem('grun-ai-office.code') }, body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Buat laporan Pick Up ' + property + ' kemarin' }] }) })).text(); document.dispatchEvent(new Event('visibilitychange')); return true; })()` },
        { as: 'waiting', waitFor: `!document.getElementById('desk-fresh').hidden && document.getElementById('reader').dataset.key === held && document.querySelector('#reader .reading') && 'laporan:' + document.querySelector('#desk-latest .report').dataset.report !== held`, timeout: 10000 },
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
        ...clickOn('#desk-latest [data-focus=tanya]'),
        { as: 'about', waitFor: `!document.getElementById('ask').hidden && /^Tentang laporan .+: $/.test(document.getElementById('input').value) && document.activeElement.id === 'input'` },
        // Revisi dikerjakan dengan cakupan laporan itu, tanpa menyebut jenis atau periodenya lagi.
        { eval: `(window.cards = document.querySelectorAll('.report-card').length, true)` },
        { type: 'jadikan PDF saja' }, { key: 'Enter' },
        { as: 'revised', waitFor: `${idle} && document.querySelectorAll('.report-card').length === cards + 1`, timeout: 30000 },
        { as: 'revision', eval: `({ title: [...document.querySelectorAll('.msg.assistant .bubble')].at(-1).innerText.includes('Prioritas B2B'), files: [...[...document.querySelectorAll('.report-card')].at(-1).querySelectorAll('[data-format]')].map((el) => el.dataset.format) })` },
        ...clickOn('#ask-close'), { wait: 300 },
        { viewport: { w: 390, h: 844 } }, { wait: 400 },
        ...into('#past-open'), ...clickOn('#past-open'), { wait: 600 },
        { as: 'fitPastMobile', eval: fit }, ...clickOn('#reader-close'), { waitFor: `document.getElementById('reader').hidden` },
        ...into('#desk-agents .row'), ...clickOn('#desk-agents .row'), { waitFor: `document.querySelector('#reader .reading')` }, { wait: 600 },
        { as: 'fitAgentsMobile', eval: fit },
        ...clickOn('#room'), { waitFor: `document.getElementById('reader').hidden` }, { wait: 300 },
        { as: 'fitMobile', eval: fit },
        { as: 'order', eval: `(() => { const tops = ['desk-latest', 'board', 'desk-agents', 'desk-past'].map((id) => document.getElementById(id).getBoundingClientRect().top); return tops.every((top, at) => !at || top > tops[at - 1]); })()` },
        ...into('#desk-latest .primary'), { eval: `(window.long = document.getElementById('workspace').scrollHeight, window.at = document.getElementById('workspace').scrollTop, true)` }, ...clickOn('#desk-latest .primary'),
        { waitFor: `document.querySelector('#reader .reading')` }, { wait: 600 },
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
      for (const key of ['toast', 'said', 'noticeOpened', 'filled', 'read', 'agents', 'expanded', 'savedResult', 'asked', 'reported', 'newest', 'saved', 'reading', 'seeded', 'waiting', 'swapped', 'noticed', 'second', 'restored', 'past', 'about', 'revised', 'again']) assert.equal(v[key], true, key);
      const toasts = [v.toasts].flat();
      assert.ok(toasts.length >= 1 && toasts.length <= 2 && toasts.every(({ id }) => !id.startsWith('briefing:')), JSON.stringify(toasts));
      assert.match(toasts[0].text, /Prioritas tinggi.*WITA[\s\S]*Belum dibaca/);
      assert.equal(new Set(v.notices.ids).size, v.notices.ids.length, 'notifikasi berulang');
      assert.deepEqual([v.notices.badge, v.notices.toasts], [String(v.notices.unread), 0]);
      assert.equal(Number(v.badgeAfter), v.notices.unread - 1, 'yang dibuka tercatat dibaca');
      const { counts, expected, kinds, wanted, facts, ...desk } = v.desk;
      assert.deepEqual([counts, kinds], [expected, wanted], 'jumlah sesuai data');
      assert.deepEqual(desk, { asked: 0, ask: true, tabs: 0, input: 0, reader: true, body: 0, plots: 1, actions: ['Baca laporan', 'Unduh PDF', 'Unduh HTML', 'Tanya atau revisi'], frames: 0 });
      assert.deepEqual(facts.slice(0, 3), ['Periode', 'Terakhir diperiksa', 'Sumber']);
      assert.match(v.latest.facts[1], /\d{2}\.\d{2} WITA/);
      assert.match(v.latest.status, /^(Lengkap|Parsial)( · \d+ bagian belum tersedia)? · data contoh$/);
      assert.ok(v.latest.kpis > 0, JSON.stringify(v.latest));
      for (const key of ['first', 'firstWide']) assert.deepEqual(v[key], { zoom: 1, scrolled: 0, seen: true, board: true, beside: true }, `${key}: judul, periode, status, KPI, dan Baca laporan terlihat tanpa menggulir`);
      assert.ok(['Analisis', 'Rekomendasi', 'Sumber dan proses'].every((name) => v.detail.heads.includes(name)), v.detail.heads.join());
      assert.deepEqual({ ...v.detail, heads: 0 }, { heads: 0, actions: ['Unduh PDF', 'Unduh HTML', 'Tanya atau revisi'], kpis: 1, depth: 0, own: true, behind: true, focus: true });
      assert.deepEqual(v.closed, { focus: true, text: 'Baca laporan', same: true, veil: '', hash: '#ruang-koordinator', behind: false }, 'panel kembali ke kartunya');
      for (const key of ['riseDesk', 'riseWide', 'riseWideDetail', 'riseDetail', 'riseAgents', 'risePast']) assert.deepEqual(v[key], { document: 0, page: 0, top: 0 }, `${key}: halaman desktop tetap satu layar`);
      assert.equal(v.folded, true, 'fokus kembali ke baris agen');
      assert.ok([v.agentRows].flat().every((parts) => parts === '1,1,1'), 'satu nama, satu temuan, satu status');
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
  await step(MOTION_STEP, async () => {
    if (!canInteract(bin)) return { skipped: 'runner CDP butuh Chrome Windows dan PowerShell dari WSL' };
    const webPort = await freePort();
    const office = await startOffice({ webPort });
    try {
      vite = await startVite(webPort, office.base);
      // Hasil berikutnya dibuat dari laporan terbaru: `change` mengubah versinya, lalu halaman memeriksa seperti biasa.
      const patch = `(() => { const get = window.fetch; window.change = null; window.checks = 0;
        window.fetch = async (url, init) => { const res = await get(String(url).replace(/(reports\\/)uji-\\d+/, (_, path) => path + window.real), init); if (!String(url).endsWith('/api/office/feed')) return res; window.checks += 1; const body = await res.json();
          const at = body.reports.findIndex((entry) => entry.agent !== 'coordinator');
          window.real = body.reports[at].id;
          if (window.change) body.reports.splice(at, 0, { ...structuredClone(body.reports[at]), property: 'GRÜN Uluwatu', period: '22 Desember 2026 · tanggal booking WITA', ...window.change });
          return new Response(JSON.stringify(body), { status: 200 }); }; return true; })()`;
      const kpis = (booking, nights, revenue, adr) => ['Booking', 'Room nights', 'Revenue booked', 'ADR'].map((label, at) => ({ label, value: [booking, nights, revenue, adr][at] }));
      // Kolom digit yang pernah bergulir di Revenue booked, posisinya, dan tepi kiri ADR di sebelahnya, sampai semuanya diam.
      const update = (change) => ({ eval: `(async () => { window.change = ${JSON.stringify(change)}; const checks = window.checks; const cells = () => [...document.querySelectorAll('#desk-latest .kpis dd')]; const lefts = new Set(), places = new Set(), columns = new Set(); let read = '', glow = false;
        document.dispatchEvent(new Event('visibilitychange'));
        for (const end = performance.now() + 2300; performance.now() < end;) { await new Promise((go) => setTimeout(go, 16)); const now = cells(); if (now[3]) lefts.add(Math.round(now[3].getBoundingClientRect().left)); glow ||= document.getElementById('desk-latest').classList.contains('fresh');
          const reels = [...now[2]?.querySelectorAll('.reel') || []]; if (reels.length) { read ||= now[2].querySelector('.sr').textContent; for (const reel of reels) columns.add(reel.textContent); places.add(Math.round(reels[0].getBoundingClientRect().top * 10)); } }
        return { rolled: columns.size, columns: [...columns].join(' '), places: places.size, read, glow, lefts: lefts.size, final: cells().map((el) => el.textContent), checked: window.checks - checks, id: document.querySelector('#desk-latest .report').dataset.report }; })()` });
      const one = { id: 'uji-1', kpis: kpis('12', '31', 'Rp120.840.255', 'Rp3.554.125') };
      const two = { id: 'uji-2', kpis: kpis('14', '35', 'Rp125.900.000', 'Rp3.597.143') };
      const other = { id: 'uji-3', property: 'GRÜN Canggu', kpis: kpis('3', '7', 'Rp14.000.000', 'Rp2.000.000') };
      const top = `document.querySelector('.reader-scroll').scrollTop`;
      const wheelAt = (selector, by) => ({ wheel: `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left + r.width / 2, y: Math.min(Math.max(r.top + 40, 120), innerHeight - 40), by: ${by} }; })()` });
      // Panggilan requestAnimationFrame per bingkai: satu untuk kantor. Loop tambahan akan menambahnya.
      const loops = `(async () => { const ask = window.requestAnimationFrame; let calls = 0, frames = 0; window.requestAnimationFrame = (run) => { calls += 1; return ask.call(window, run); };
        await new Promise((done) => { const count = () => { frames += 1; if (frames > 40) done(); else ask.call(window, count); }; ask.call(window, count); }); window.requestAnimationFrame = ask; return Math.round(calls / frames); })()`;
      const cycles = `(async () => { const plan = window.setInterval; let timers = 0; window.setInterval = (...args) => { timers += 1; return plan(...args); }; const checks = window.checks;
        const rest = (ms) => new Promise((go) => setTimeout(go, ms));
        for (let at = 0; at < 8; at += 1) { document.getElementById('chips-more').click(); await rest(at % 2 ? 60 : 420); document.getElementById('chips-more').click(); await rest(at % 2 ? 60 : 320);
          document.getElementById('notice-button').click(); await rest(at % 2 ? 60 : 420); document.getElementById('notice-button').click(); await rest(at % 2 ? 60 : 320);
          document.getElementById('ask-open').click(); await rest(at % 2 ? 60 : 420); document.getElementById('ask-close').click(); await rest(at % 2 ? 60 : 320);
          document.querySelector('#desk-latest .primary').click(); await rest(at % 2 ? 60 : 420); document.getElementById('reader-close').click(); await rest(at % 2 ? 60 : 360); }
        await rest(1000); window.setInterval = plan;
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
        // Panel di samping kantor: briefing Operations dan Sales Production.
        { eval: `(location.hash = '#operations-desk', true)` }, { waitFor: `!document.getElementById('ops-panel').hidden` }, { wait: 600 },
        { as: 'auditOps', eval: audit },
        { eval: `(location.hash = '#reporting-desk/sales-production', true)` }, { waitFor: `!document.getElementById('sales-report').hidden && !document.querySelector('#sales-report.waiting')`, timeout: 20000 }, { wait: 600 },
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
        // Pemeriksaan dengan data yang sama: grafik papan dan laporan tetap simpul yang sama, tanpa animasi.
        { as: 'unmoved', eval: `(async () => { const plots = [...document.querySelectorAll('.desk .plot')], bars = [...document.querySelectorAll('.desk .plot :is(.mark i, path)')]; const checks = window.checks; document.dispatchEvent(new Event('visibilitychange')); let moving = 0; for (const end = performance.now() + 900; performance.now() < end;) { await new Promise((go) => setTimeout(go, 16)); moving = Math.max(moving, document.querySelectorAll('.desk .plot.waiting').length, document.getAnimations().filter((a) => a.effect?.target?.closest?.('.desk .plot')).length); } return { plots: plots.length > 1 && plots.every((el) => el.isConnected), drawn: bars.length > 1, lost: bars.filter((el) => !el.isConnected).length, moving, checked: window.checks - checks }; })()` },
        // Pemeriksaan berikutnya menjaga rincian yang terbuka, posisi, dan fokus.
        { as: 'grown', eval: `(async () => { const glass = document.querySelector('#reader > .glass'), row = document.querySelector('#desk-agents .row'); const from = row.getBoundingClientRect(); row.click(); const heights = [], titles = new Set();
          for (const end = performance.now() + 700; performance.now() < end;) { heights.push(Math.round(glass.getBoundingClientRect().height)); titles.add(Math.round(document.getElementById('reader-title').getBoundingClientRect().top)); await new Promise((go) => requestAnimationFrame(go)); }
          return { start: Math.abs(heights[0] - from.height) < 6, steps: new Set(heights).size, title: titles.size, frames: heights.length, end: heights.at(-1) === Math.round(document.getElementById('reader').getBoundingClientRect().height) }; })()` },
        { waitFor: `document.querySelector('#reader .reading') && document.querySelector('.reader-scroll').dataset.scroll === 'halus'` }, { wait: 900 },
        { as: 'charted', eval: `({ bars: document.querySelectorAll('#reader .plot :is(i, path)').length > 0, waiting: [...document.querySelectorAll('#reader .plot.waiting')].filter((el) => el.getBoundingClientRect().top < innerHeight).length })` },
        // Keyboard pada grafik: satu perhentian Tab, panah berpindah dan menyebut angka, Enter menandai baris tabel yang sama.
        { eval: `(window.picked = document.querySelector('#reader .plot .mark[tabindex="0"]'), picked.closest('.plot').scrollIntoView({ block: 'center' }), picked.focus({ preventScroll: true, focusVisible: true }), true)` },
        { key: 'ArrowRight' }, { key: 'ArrowLeft' }, { wait: 150 },
        { as: 'pointed', eval: `(() => { const at = document.activeElement, figure = at.closest('.chart'), tip = figure?.querySelector('.tip'); const box = tip?.getBoundingClientRect(), frame = figure?.getBoundingClientRect(); return { mark: at.matches('.mark'), stops: figure?.querySelectorAll('.mark[tabindex="0"]').length, told: tip && !tip.hidden && [...tip.querySelectorAll('b')].every((el) => at.ariaLabel.includes(el.textContent)), inside: box && box.left >= frame.left - 1 && box.right <= frame.right + 1 }; })()` },
        { key: 'Enter' }, { wait: 500 },
        { as: 'rowPicked', eval: `(() => { const figure = picked.closest('.chart'), rows = [...document.querySelectorAll('#reader tr.picked')]; return { rows: rows.length, same: rows.length === 1 && [...figure.querySelectorAll('.tip b')].every((el) => rows[0].textContent.includes(el.textContent)) }; })()` },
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
        { eval: `(window.kept = { key: document.getElementById('reader').dataset.key, focus: document.activeElement, part: document.querySelector('#reader .reading') }, true)` },
        { as: 'arrive', ...update({ ...other, id: 'uji-4', findings: ['Satu temuan baru tanpa angka yang menambah tinggi laporan.', 'Temuan kedua.', 'Temuan ketiga.'] }) },
        { as: 'steady', eval: `({ focus: document.activeElement === kept.focus, open: document.getElementById('reader').dataset.key === kept.key && kept.part.isConnected, top: Math.round(${top}) })` },
        { as: 'auditReader', eval: audit },
        { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        ...clickOn('#past-open'), { wait: 700 }, { as: 'auditArchive', eval: audit }, { key: 'Escape' }, { waitFor: `document.getElementById('reader').hidden` },
        // Tombol pembaruan menandai pemeriksaan yang sedang berjalan, dan berhenti bersama pemeriksaannya.
        { as: 'checking', eval: `(async () => { const button = document.getElementById('board-update'); button.click(); await new Promise((go) => setTimeout(go, 0)); const during = [button.ariaBusy, document.getElementById('board').ariaBusy, button.disabled]; for (let at = 0; at < 200 && button.disabled; at += 1) await new Promise((go) => setTimeout(go, 50)); return { during, after: [button.ariaBusy, document.getElementById('board').ariaBusy, button.disabled] }; })()` },
        ...clickOn('#ask-open'), { wait: 500 },
        { eval: `(() => { const list = document.getElementById('messages'); list.insertAdjacentHTML('beforeend', '<div id="uji-tinggi" style="flex:none;height:3000px"></div>'); list.scrollTop = 0; return true; })()` },
        wheelAt('#messages', 300), { wait: 700 },
        { as: 'nested', eval: `({ inner: document.getElementById('messages').scrollTop > 200, page: document.getElementById('workspace').scrollTop })` },
        { eval: `(document.getElementById('uji-tinggi').remove(), true)` },
        { as: 'auditAsk', eval: audit },
        ...clickOn('#ask-close'), { wait: 400 },
        { as: 'loopsBefore', eval: loops }, { as: 'cycled', eval: cycles }, { as: 'loopsAfter', eval: loops },
        { as: 'auditPage', eval: audit },
        // Reduced motion: gulir bawaan, angka akhir langsung, dan tidak ada animasi yang tersisa.
        { media: 'reduce' }, { wait: 300 },
        { as: 'calmTick', ...update(one) }, { as: 'calmMoved', ...update(two) },
        { as: 'calmMenu', eval: `(() => { document.getElementById('chips-more').click(); const open = [document.getElementById('more-menu').hidden, document.getAnimations().filter((a) => a.playState === 'running').length]; document.getElementById('chips-more').click(); return [...open, document.getElementById('more-menu').hidden]; })()` },
        { as: 'calmReader', eval: `(() => { document.querySelector('#desk-agents .row').click(); const glass = document.querySelector('#reader > .glass').getBoundingClientRect(), panel = document.getElementById('reader').getBoundingClientRect(); return [document.getElementById('reader').hidden, glass.height === panel.height, document.getAnimations().filter((a) => a.playState === 'running').length]; })()` },
        { waitFor: `document.querySelector('#reader .reading')` }, { wait: 300 },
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
      assert.deepEqual(v.travel, { both: true, steps: true, crossing: false, left: '', hidden: 'hidden' }, 'kantor ke halaman Koordinator');
      // Chrome uji menggambar tanpa GPU, jadi yang diperiksa adanya keadaan antara, bukan kehalusannya.
      assert.ok(v.grown.start && v.grown.end && v.grown.steps > 3 && v.grown.title > 3, `baris menjadi panel: ${JSON.stringify(v.grown)}`);
      assert.deepEqual(v.charted, { bars: true, waiting: 0 }, 'grafik yang terlihat sudah tumbuh');
      assert.deepEqual(v.unmoved, { plots: true, drawn: true, lost: 0, moving: 0, checked: 1 }, 'polling dengan data sama tidak menggambar ulang grafik');
      assert.deepEqual(v.pointed, { mark: true, stops: 1, told: true, inside: true }, 'grafik dibaca dengan keyboard');
      assert.deepEqual(v.rowPicked, { rows: 1, same: true }, 'elemen grafik membuka baris tabelnya');
      assert.ok(!v.switched || v.switched.changed && v.switched.kept && v.switched.pressed === 1, `sakelar ukuran: ${JSON.stringify(v.switched)}`);
      assert.deepEqual(v.checking, { during: ['true', 'true', true], after: [null, null, false] }, 'tanda pembaruan');
      assert.equal(v.arrive.id, 'uji-4');
      assert.deepEqual(v.steady, { focus: true, open: true, top: 120 }, 'posisi baca, fokus, dan laporan yang terbuka');
      assert.ok(v.wheeled.top >= 190 && v.wheeled.top <= 210 && v.wheeled.steps > 5 && v.wheeled.page === 0, `roda: ${JSON.stringify(v.wheeled)}`);
      assert.equal(v.paged, true, 'PageDown menggulir laporan');
      assert.deepEqual(v.nested, { inner: true, page: 0 }, 'percakapan menggulir sendiri');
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
