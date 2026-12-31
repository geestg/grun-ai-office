// Backend lokal GRÜN AI Office Visual: Node murni (node:http + fetch), tanpa dependensi tambahan.
// Memenuhi kontrak HTTP yang dipakai frontend, sebagaimana dicatat di contracts/backend-220b58e.json
// (backend Rust geestg/grun-ai-office @ 220b58e, hanya dibaca sebagai acuan):
//   /api/config, /api/verify, /api/office/rooms/{room}/report, /api/agents, /api/chat (SSE),
//   /api/a2a/{agent}/agent-card.json, /api/a2a/{agent} (JSON-RPC), /.well-known/agent-card.json.
// Laporan hanya dari fixture sintetis di test/fixtures. Chat lewat klien Luna (OpenAI-compatible).
import http from 'node:http';
import { randomUUID, timingSafeEqual } from 'node:crypto';
import { existsSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const ROSTER = JSON.parse(readFileSync(path.join(root, 'shared/roster.json'), 'utf8'));
const FIXTURES = path.join(root, 'test/fixtures');
export const MODEL = 'gpt-6-luna';
const BODY_LIMIT = 100 * 1024;
// Ruang yang dilayani dan fixture bawaannya. Operations dapat memakai fixture lain dari test/fixtures (opsFixture).
const ROOMS = { 'sales-marketing': 'sales-marketing', 'operations-performance': 'operations-performance' };
export const OPS_FIXTURES = ['operations-performance', 'operations-lengkap', 'operations-gagal-dibaca'];

export const activeAgents = () => ROSTER.agents.filter((agent) => agent.active);
const findAgent = (id) => activeAgents().find((agent) => agent.id === id);

export function readFixture(name) {
  return JSON.parse(readFileSync(path.join(FIXTURES, `${name}.json`), 'utf8'));
}

function systemPrompt(agent) {
  return [
    `Kamu ${agent.name}, ${agent.role} di ${ROSTER.office.name}. Tanggung jawab: ${agent.focus}.`,
    'Jawab dalam bahasa pengguna, dengan Bahasa Indonesia sebagai standar. Nyatakan sumber, periode, asumsi, data yang belum tersedia, dan langkah yang dapat diambil.',
    'Data di kantor ini sintetis. Jangan mengaku mengambil data platform atau menjalankan tindakan eksternal. Jangan meminta token atau kata sandi.',
  ].join('\n');
}

/**
 * Buat backend. Semua opsi punya nilai bawaan yang aman untuk dev lokal.
 * @param {object} o
 * @param {number} [o.port] port yang dipakai (0 = bebas)
 * @param {string} [o.accessCode] kode akses kantor; kosong = tanpa gerbang
 * @param {string[]} [o.origins] origin tambahan yang diizinkan
 * @param {string} [o.publicUrl] URL publik untuk kartu A2A
 * @param {string} [o.opsFixture] nama fixture Operations di test/fixtures
 * @param {boolean} [o.fixtures] false meniru backend di luar mode fixture (laporan 503)
 * @param {object} o.luna klien dari createLuna()
 * @param {string} [o.staticDir] folder build (dist) yang dilayani untuk path di luar /api
 */
export function createBackend(o) {
  const port = o.port ?? 0;
  const accessCode = o.accessCode ?? '';
  const opsFixture = o.opsFixture || 'operations-performance';
  if (!OPS_FIXTURES.includes(opsFixture)) throw new Error(`OPS_FIXTURE harus salah satu dari: ${OPS_FIXTURES.join(', ')}`);
  const fixtures = o.fixtures !== false;
  // Dinyalakan oleh langkah E2E briefing, supaya langkah lain dimulai dari kantor yang diam.
  let briefingRevision = 0;
  const rate = o.ratePerMinute ?? 15;
  const daily = o.dailyMax ?? 300;
  const tasks = new Map();
  const visits = new Map();
  let day = { date: '', count: 0 };
  let publicUrl = (o.publicUrl || '').replace(/\/$/, '');
  const origins = new Set(['http://127.0.0.1:5173', 'http://localhost:5173', ...(o.origins || [])]);
  const allowSelf = (p) => {
    origins.add(`http://127.0.0.1:${p}`);
    origins.add(`http://localhost:${p}`);
    if (!o.publicUrl) publicUrl = `http://127.0.0.1:${p}`;
  };
  if (port) allowSelf(port);

  const send = (res, status, body, headers = {}) => {
    res.writeHead(status, { 'content-type': 'application/json', ...headers });
    res.end(JSON.stringify(body));
  };
  const fail = (res, status, message, headers) => send(res, status, { error: message }, headers);

  function authorized(req) {
    if (!accessCode) return true;
    const bearer = /^bearer (.+)$/i.exec(req.headers.authorization || '')?.[1] || '';
    const token = req.headers['x-access-code'] || bearer;
    const a = Buffer.from(String(token));
    const b = Buffer.from(accessCode);
    return a.length === b.length && timingSafeEqual(a, b);
  }
  const deny = (res) => fail(res, 401, 'Kode akses salah atau belum diisi.', { 'www-authenticate': 'Bearer' });

  function limited(req) {
    const now = Date.now();
    const ip = req.socket.remoteAddress || '';
    const list = (visits.get(ip) || []).filter((t) => now - t < 60_000);
    if (list.length >= rate) return 'Terlalu cepat. Tunggu sebentar lalu coba lagi.';
    list.push(now);
    visits.set(ip, list);
    return '';
  }
  function dailyLimited() {
    const today = new Date(Date.now() + 8 * 3600_000).toISOString().slice(0, 10); // WITA
    if (day.date !== today) day = { date: today, count: 0 };
    if (day.count >= daily) return 'Batas pemakaian harian tercapai. Coba lagi besok.';
    day.count += 1;
    return '';
  }

  function card(agent) {
    const value = {
      name: agent.name, description: agent.focus, version: '1.0.0',
      provider: { organization: ROSTER.office.name, url: publicUrl },
      supportedInterfaces: [{ url: `${publicUrl}/api/a2a/${agent.id}`, protocolBinding: 'JSONRPC', protocolVersion: '1.0' }],
      capabilities: {}, defaultInputModes: ['text/plain'], defaultOutputModes: ['text/plain'],
      skills: agent.skills.map((s) => ({ id: s.id, name: s.name, tags: s.tags, description: agent.focus, examples: agent.quick })),
    };
    if (accessCode) {
      value.securitySchemes = { token: { httpAuthSecurityScheme: { scheme: 'Bearer' } } };
      value.securityRequirements = [{ schemes: { token: { list: [] } } }];
    }
    return value;
  }

  async function readBody(req) {
    let size = 0;
    const chunks = [];
    // Baca sampai habis (tanpa menyimpan kelebihan) supaya koneksi tetap bisa menerima jawaban 413.
    for await (const chunk of req) {
      size += chunk.length;
      if (size <= BODY_LIMIT) chunks.push(chunk);
      else if (size > 20 * BODY_LIMIT) { req.destroy(); return { error: 413 }; }
    }
    if (size > BODY_LIMIT) return { error: 413 };
    try {
      return { value: JSON.parse(Buffer.concat(chunks).toString('utf8')) };
    } catch {
      return { error: 400 };
    }
  }
  const bodyError = (res, code) => fail(res, code, 'Format permintaan tidak valid atau terlalu besar.');

  // Riwayat chat dari browser: hanya user/assistant berisi teks, maksimal 20 terakhir, diakhiri pesan user.
  function cleanMessages(raw) {
    if (!Array.isArray(raw)) return [];
    const list = raw
      .filter((m) => m && ['user', 'assistant'].includes(m.role) && typeof m.content === 'string' && m.content.trim())
      .map((m) => ({ role: m.role, content: [...m.content.trim()].slice(0, 4000).join('') }))
      .slice(-20);
    while (list.length && list.at(-1).role !== 'user') list.pop();
    return list;
  }

  const newTask = (agent, contextId) => {
    const id = randomUUID();
    return { id, contextId: contextId || randomUUID(), state: 'TASK_STATE_SUBMITTED', agentId: agent.id, rootTaskId: id, createdAt: new Date().toISOString() };
  };

  async function chat(req, res) {
    if (!authorized(req)) return deny(res);
    const slow = limited(req);
    if (slow) return fail(res, 429, slow);
    const body = await readBody(req);
    if (body.error) return bodyError(res, body.error);
    const agent = typeof body.value?.agentId === 'string' && findAgent(body.value.agentId);
    if (!agent) return fail(res, 400, 'Agen tidak ditemukan.');
    const messages = cleanMessages(body.value.messages);
    if (!messages.length) return fail(res, 400, 'Pesan kosong.');
    const taskId = body.value.taskId;
    if (taskId !== undefined && (typeof taskId !== 'string' || [...taskId].length > 128)) return fail(res, 400, 'ID tugas tidak valid.');
    const over = dailyLimited();
    if (over) return fail(res, 429, over);

    res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache, no-transform', 'x-accel-buffering': 'no' });
    const emit = (value) => res.write(`data: ${JSON.stringify(value)}\n\n`);
    const abort = new AbortController();
    res.on('close', () => { if (!res.writableFinished) abort.abort(); });
    const task = newTask(agent);
    task.state = 'TASK_STATE_WORKING';
    emit({ task });
    try {
      const text = await o.luna.complete({ system: systemPrompt(agent), messages, signal: abort.signal, onDelta: (t) => emit({ t }) });
      if (!text.trim()) throw new Error('Luna mengembalikan hasil kosong.');
      emit({ task: { ...task, state: 'TASK_STATE_COMPLETED' } });
      emit({ done: true });
    } catch (error) {
      if (abort.signal.aborted) return;
      emit({ task: { ...task, state: 'TASK_STATE_FAILED' } });
      emit({ error: error.message || 'Luna tidak dapat dihubungi.' });
    }
    res.end();
  }

  // A2A JSON-RPC minimum: SendMessage (sinkron) dan GetTask. Frontend tidak memanggilnya; tersedia untuk klien A2A.
  async function rpc(req, res, agentId) {
    if (!authorized(req)) return deny(res);
    const slow = limited(req);
    if (slow) return fail(res, 429, slow);
    const agent = findAgent(agentId);
    if (!agent) return fail(res, 404, 'Agen tidak ditemukan.');
    const body = await readBody(req);
    if (body.error) return bodyError(res, body.error);
    const b = body.value || {};
    const id = typeof b.id === 'string' || typeof b.id === 'number' ? b.id : null;
    const reply = (result, error) => send(res, 200, { jsonrpc: '2.0', id, ...(error ? { error } : { result }) });
    const err = (code, message) => reply(null, { code, message });
    if (b.jsonrpc !== '2.0' || id === null || typeof b.method !== 'string') return err(-32600, 'Permintaan JSON-RPC tidak valid.');
    const version = req.headers['a2a-version'] || new URL(req.url, 'http://x').searchParams.get('A2A-Version');
    if (version !== '1.0') return err(-32009, 'Gunakan header A2A-Version: 1.0.');
    const params = b.params ?? {};
    if (typeof params !== 'object' || Array.isArray(params)) return err(-32602, 'params harus objek.');
    if (b.method === 'SendMessage') {
      if (params.configuration?.pushNotificationConfig) return err(-32003, 'Push notifications tidak tersedia.');
      const m = params.message;
      const text = Array.isArray(m?.parts) ? m.parts.map((p) => p?.text).filter((t) => typeof t === 'string').join('') : '';
      if (!m?.messageId || m.role !== 'ROLE_USER' || !text.trim() || [...text].length > 4000) {
        return err(-32602, 'Kirim messageId, role ROLE_USER, dan parts teks hingga 4.000 karakter.');
      }
      const over = dailyLimited();
      if (over) return fail(res, 429, over);
      const t = newTask(agent, m.contextId);
      const task = { id: t.id, contextId: t.contextId, status: { state: 'TASK_STATE_WORKING' }, metadata: { agentId: agent.id, rootTaskId: t.id, createdAt: t.createdAt }, history: [m], artifacts: [] };
      tasks.set(task.id, task);
      try {
        const out = await o.luna.complete({ system: systemPrompt(agent), messages: [{ role: 'user', content: text }] });
        task.status = { state: 'TASK_STATE_COMPLETED' };
        task.artifacts = [{ artifactId: randomUUID(), parts: [{ text: out }] }];
      } catch (error) {
        task.status = { state: 'TASK_STATE_FAILED', message: { role: 'ROLE_AGENT', parts: [{ text: error.message }] } };
      }
      return reply({ task });
    }
    if (b.method === 'GetTask') {
      const task = tasks.get(params.id);
      if (!task || task.metadata.agentId !== agent.id) return err(-32001, 'Tugas tidak ditemukan.');
      return reply(task);
    }
    return err(-32601, 'Metode tidak didukung.');
  }

  function report(req, res, room) {
    if (!authorized(req)) return deny(res);
    if (!ROOMS[room]) return fail(res, 404, 'Ruang tidak ditemukan.');
    if (!fixtures) return fail(res, 503, 'Laporan fixture sintetis belum tersedia.');
    return send(res, 200, readFixture(room === 'operations-performance' ? opsFixture : ROOMS[room]));
  }

  const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json', '.ico': 'image/x-icon', '.woff2': 'font/woff2' };
  function serveStatic(res, pathname) {
    const dir = o.staticDir && path.resolve(o.staticDir);
    if (!dir || !existsSync(dir)) return fail(res, 404, 'Build frontend belum ada. Jalankan npm run build.');
    let file = path.resolve(dir, '.' + path.posix.normalize(decodeURIComponent(pathname)));
    if (!file.startsWith(dir + path.sep) && file !== dir) return fail(res, 404, 'Berkas tidak ditemukan.');
    if (!existsSync(file) || statSync(file).isDirectory()) file = path.join(dir, 'index.html');
    res.writeHead(200, { 'content-type': TYPES[path.extname(file)] || 'application/octet-stream' });
    res.end(readFileSync(file));
  }

  async function route(req, res) {
    const { pathname, searchParams } = new URL(req.url, 'http://localhost');
    const origin = req.headers.origin;
    if (origin !== undefined && !origins.has(origin)) return fail(res, 403, 'Origin ditolak.');
    const get = req.method === 'GET' || req.method === 'HEAD';
    let m;
    if (pathname === '/.well-known/agent-card.json' && get) return send(res, 200, card(findAgent('coordinator')));
    if (pathname.startsWith('/.well-known/')) return fail(res, 404, 'Dokumen discovery tidak ditemukan.');
    if (!pathname.startsWith('/api/') && pathname !== '/api') return get ? serveStatic(res, pathname) : fail(res, 404, 'Endpoint tidak ditemukan.');
    if (pathname === '/api/config' && get) return send(res, 200, { needsCode: Boolean(accessCode), provider: 'openai', model: MODEL, configured: o.luna.configured });
    if (pathname === '/api/verify' && get) return authorized(req) ? send(res, 200, { ok: true }) : deny(res);
    if ((m = /^\/api\/office\/rooms\/([^/]+)\/report$/.exec(pathname)) && get) return report(req, res, decodeURIComponent(m[1]));
    // Briefing sintetis: tanggal mengikuti jam server, dan POST menerbitkan versi berikutnya.
    if ((m = /^\/api\/office\/briefing(?:\/([^/]+))?$/.exec(pathname)) && (get || (req.method === 'POST' && !m[1]))) {
      if (accessCode && req.headers['x-access-code'] !== accessCode) return fail(res, 401, 'Kode akses salah atau belum diisi.');
      if (req.method === 'POST') briefingRevision += 1;
      if (!briefingRevision) return fail(res, 503, 'Briefing belum tersedia.');
      const today = new Date(Date.now() + 8 * 3600_000).toISOString().slice(0, 10);
      const id = m[1] ? decodeURIComponent(m[1]) : `${today}.${briefingRevision}`;
      const [date, revision] = id.split('.');
      const text = JSON.stringify(readFixture('briefing')).replaceAll('2026-12-30.1', id).replace('"date":"2026-12-30"', `"date":"${date}"`);
      return send(res, 200, { ...JSON.parse(text), revision: Number(revision) });
    }
    if (pathname === '/api/office/sales-production' && get) {
      if (accessCode && req.headers['x-access-code'] !== accessCode) return fail(res, 401, 'Kode akses salah atau belum diisi.');
      return send(res, 200, { ...readFixture('sales-production-report'), property: `GRÜN ${searchParams.get('property') || 'Uluwatu'}` });
    }
    // Laporan pilot LinkedIn sintetis dengan struktur HTML backend Rust (backend/src/linkedin_report.rs).
    if ((m = /^\/api\/pilot\/linkedin\/(grun-resorts|stilt-studios)$/.exec(pathname)) && get) {
      if (req.headers['sec-fetch-mode'] === 'navigate') return void res.writeHead(307, { location: `/#ruang-koordinator/fungsi/social-media?platform=linkedin&brand=${m[1]}` }).end();
      const [name, id, days] = m[1] === 'grun-resorts' ? ['GRÜN Resorts', '89683553', [100, 120, 80]] : ['Stilt Studios', '14539215', [40, 0, 60]];
      const rows = days.map((n, i) => `<tr><th scope="row">2026-12-0${i + 1}</th><td>${n}</td></tr>`).join('');
      res.writeHead(200, { 'content-type': TYPES['.html'] });
      return res.end(`<!doctype html><main><p>GRÜN AI Office · Sales &amp; Marketing</p><h1>${name}</h1><p>Tayangan organik LinkedIn · 2026-12-01 sampai 2026-12-03 (inklusif, UTC)</p>
<p>Kelengkapan Lengkap · 0 tanggal tanpa baris · 0 baris tanpa nilai</p><table><tbody>${rows}</tbody><tfoot><tr><th scope="row">Total tayangan</th><td>${days.reduce((a, b) => a + b)}</td></tr></tfoot></table>
<footer><p>Sumber data Fixture sintetis · format ekspor LinkedIn · Akun ${id}<br>Snapshot dibuat 2026-12-04 08:00:00 WITA</p></footer></main>`);
    }
    if (pathname === '/api/agents' && get) {
      const q = [...(searchParams.get('skill') || '')].slice(0, 100).join('').trim().toLowerCase();
      const match = (a) => !q || a.skills.some((s) => [s.id, s.name, ...s.tags].some((v) => v.toLowerCase().includes(q)));
      return send(res, 200, { agents: activeAgents().filter(match).map((a) => ({ id: a.id, division: a.division, card: card(a) })) });
    }
    if ((m = /^\/api\/a2a\/([^/]+)\/agent-card\.json$/.exec(pathname)) && get) {
      const agent = findAgent(decodeURIComponent(m[1]));
      return agent ? send(res, 200, card(agent)) : fail(res, 404, 'Agen tidak ditemukan.');
    }
    if (pathname === '/api/chat' && req.method === 'POST') return chat(req, res);
    if ((m = /^\/api\/a2a\/([^/]+)$/.exec(pathname)) && req.method === 'POST') return rpc(req, res, decodeURIComponent(m[1]));
    return fail(res, 404, 'Endpoint tidak ditemukan.');
  }

  const server = http.createServer((req, res) => {
    res.setHeader('x-content-type-options', 'nosniff');
    res.setHeader('referrer-policy', 'same-origin');
    route(req, res).catch(() => { if (!res.headersSent) fail(res, 500, 'Kesalahan server.'); else res.end(); });
  });
  return {
    server,
    listen(host = '127.0.0.1') {
      return new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, host, () => {
          const actual = server.address().port;
          allowSelf(actual);
          resolve(`http://${host}:${actual}`);
        });
      });
    },
    close: () => new Promise((resolve) => { server.closeAllConnections?.(); server.close(() => resolve()); }),
  };
}
