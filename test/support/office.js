// Backend Rust dalam mode fixture untuk uji laporan dan notifikasi. Semua sumber di loopback.
import { spawn } from 'node:child_process';
import { randomInt } from 'node:crypto';
import { once } from 'node:events';
import { mkdtemp, rm, symlink } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
export const binary = resolve(root, process.env.CARGO_TARGET_DIR || 'backend/target', 'debug',
  process.platform === 'win32' ? 'grun-ai-office.exe' : 'grun-ai-office');

async function listen(server, port = 0) {
  server.listen(port, '127.0.0.1');
  await once(server, 'listening');
  return server.address().port;
}

export const wita = (offset = 0) => new Date(Date.now() + 8 * 3600e3 + offset * 86400e3).toISOString().slice(0, 10);

const CHANNELS = [['OTA', 3, 1], ['RSV BY WHATSAPP', 2, 2], ['Website', 1, 3], ['TRAVEL AGENT', 1, 5]];
// Produksi sintetis per tanggal: tetap, dan tidak sama setiap hari.
export function produced(property, date) {
  const seed = [...`${property}${date}`].reduce((sum, c) => sum + c.charCodeAt(0), 0);
  const channels = CHANNELS.map(([source_of_business, bookings, weight]) => {
    const nights = bookings + ((seed * weight) % 6);
    return { source_of_business, bookings, room_nights: nights, revenue_booked_idr: `${nights * (1400000 + ((seed * weight) % 7) * 90000)}.00` };
  });
  const sum = (pick) => channels.reduce((total, row) => total + Number(pick(row)), 0);
  const last_loaded_at = `${date}T15:30:00Z`;
  return { property, business_date: date, bookings: sum((row) => row.bookings), room_nights: sum((row) => row.room_nights),
    revenue_booked_idr: `${sum((row) => row.revenue_booked_idr)}.00`, last_loaded_at, is_complete: true, pick_up: { last_loaded_at, channels } };
}

// `state.missing`: tanggal tanpa baris. `state.down`: sumber gagal. `state.properties`: properti yang boleh dibaca.
// `state.adjust(baris)`: mengubah satu baris harian, misalnya koreksi angka atau waktu pemuatan.
// `dist`: hasil build frontend yang ikut dilayani backend.
export async function startOffice({ port = 0, webPort = 5173, env = {}, dist } = {}) {
  const state = { missing: new Set(), down: false, properties: ['GRÜN Uluwatu', 'GRÜN Canggu', 'GRÜN Ubud'], reads: 0, luna: 0, adjust: (row) => row };
  const supabase = http.createServer((req, res) => {
    state.reads += 1;
    if (state.down) { res.writeHead(400); res.end(); return; }
    const query = new URL(req.url, 'http://x').searchParams;
    const property = query.get('property').slice(3);
    const bounds = query.getAll('business_date').map((value) => value.split('.'));
    const start = bounds[0][1];
    const end = bounds.at(-1)[1];
    const rows = [];
    for (let day = new Date(`${start}T00:00:00Z`); day <= new Date(`${end}T00:00:00Z`); day.setUTCDate(day.getUTCDate() + 1)) {
      const date = day.toISOString().slice(0, 10);
      if (!state.missing.has(date) && state.properties.includes(property)) rows.push(state.adjust(produced(property, date)));
    }
    res.end(JSON.stringify(rows));
  });
  // Luna hanya dihitung. Laporan tidak boleh memanggilnya.
  const luna = http.createServer((req, res) => { state.luna += 1; req.resume(); res.writeHead(500); res.end('{}'); });
  const [supabasePort, lunaPort] = [await listen(supabase), await listen(luna)];
  if (!port) {
    const probe = http.createServer();
    port = await listen(probe);
    await new Promise((done) => probe.close(done));
  }
  const pin = String(randomInt(1000, 10000));
  const directory = await mkdtemp(resolve(tmpdir(), 'grun-office-report-test-'));
  if (dist) await symlink(dist, resolve(directory, 'dist'));
  const settings = { PATH: process.env.PATH, PORT: String(port), ACCESS_CODE: pin, TASK_DATA_DIR: directory, RATE_PER_MINUTE: '200',
    ALLOWED_ORIGINS: `http://127.0.0.1:${webPort}`, GRUN_HERMES_FIXTURE: '1',
    GRUN_SUPABASE_RO_MOCK_URL: `http://127.0.0.1:${supabasePort}`, GRUN_SUPABASE_RO_VIEW: 'ai_office_sales_daily_v3',
    GRUN_RUST_OPENAI_MOCK_URL: `http://127.0.0.1:${lunaPort}/v1/chat/completions`, ...env };
  const child = spawn(binary, [], {
    cwd: directory,
    env: settings,
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  let log = '';
  child.stderr.on('data', (data) => { log += data; });
  const stop = async () => {
    if (child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); }
    await Promise.all([supabase, luna].map((server) => { server.closeAllConnections(); return new Promise((done) => server.close(done)); }));
    await rm(directory, { recursive: true, force: true });
  };
  const base = `http://127.0.0.1:${port}`;
  const headers = { 'Content-Type': 'application/json', 'X-Access-Code': pin };
  let ready;
  for (let attempt = 0; attempt < 100 && !ready && child.exitCode === null; attempt += 1) {
    ready = await fetch(`${base}/api/config`).then((response) => response.ok, () => false);
    if (!ready) await delay(50);
  }
  if (!ready) { await stop(); throw new Error(`Backend fixture tidak siap. ${log}`); }
  const ask = async (content, { taskId, history = [], agentId = 'coordinator', report, context } = {}) => {
    const response = await fetch(`${base}/api/chat`, { method: 'POST', headers,
      body: JSON.stringify({ agentId, taskId, report, context, messages: [...history, { role: 'user', content }] }) });
    const events = (await response.text()).split('\n').filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)));
    return { status: response.status, events, last: events.at(-1), text: events.map((event) => event.t ?? '').join(''),
      tasks: events.filter((event) => event.task).map((event) => event.task), report: events.find((event) => event.report)?.report };
  };
  const get = (path, options = {}) => fetch(base + path, { headers, ...options });
  return { base, port, pin, headers, directory, state, env: settings, ask, get, stop, log: () => log };
}

// `node test/support/office.js [PORT]` sesudah `npm run build`: kantor fixture untuk memeriksa tampilan secara manual.
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const app = await startOffice({ port: Number(process.argv[2] || 43110), dist: resolve(root, 'dist') });
  console.log(JSON.stringify({ base: app.base, pin: app.pin }));
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => app.stop().then(() => process.exit(0)));
}
