import 'dotenv/config';
import express from 'express';

import { randomUUID, timingSafeEqual } from 'node:crypto';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { agentById } from '../shared/roster.js';
import { isLocal, streamLocal, localBase } from './local.js';
import { TaskRuntime, TaskStore, state } from './tasks.js';
import { installA2A } from './a2a.js';

// ---------- Konfigurasi (lihat .env.example) ----------
const PORT = Number(process.env.PORT || 3001);
const ACCESS_CODE = process.env.ACCESS_CODE || '';
const MODEL_LEADER = process.env.MODEL_LEADER || 'local:qwen3.5:9b-q4_K_M';
const MODEL_TEAM = process.env.MODEL_TEAM || 'local:qwen3.5:9b-q4_K_M';
const MAX_TOKENS = Number(process.env.MAX_TOKENS || 1500);
const RATE_PER_MINUTE = Number(process.env.RATE_PER_MINUTE || 15);
const DAILY_MAX_REQUESTS = Number(process.env.DAILY_MAX_REQUESTS || 300);
for (const [name,value] of Object.entries({PORT,MAX_TOKENS,RATE_PER_MINUTE,DAILY_MAX_REQUESTS})) {
 if (!Number.isInteger(value) || value < 1 || (name === 'PORT' && value > 65535)) throw new Error(`${name} harus bilangan bulat positif yang valid.`);
}
const MAX_HISTORY = 20;
const MAX_CHARS = 4000;


if (!isLocal(MODEL_LEADER) || !isLocal(MODEL_TEAM)) throw new Error('Kedua model wajib berawalan local:. Cloud dinonaktifkan.');

const app = express();
app.set('trust proxy', false);
const allowed = new Set([`http://127.0.0.1:${PORT}`,`http://localhost:${PORT}`,'http://127.0.0.1:5173','http://localhost:5173', ...(process.env.ALLOWED_ORIGINS || '').split(',').map(s=>s.trim()).filter(Boolean)]);
app.use((req,res,next)=>{
 res.setHeader('X-Content-Type-Options','nosniff');
 res.setHeader('Referrer-Policy','same-origin');
 const origin=req.get('origin');
 if(origin && !allowed.has(origin)) return res.status(403).json({error:'Origin ditolak.'});
 next();
});
app.use(express.json({ limit: '100kb', type: ['application/json', 'application/a2a+json'] }));

// ---------- Pembatas: akses, rate limit per IP, batas harian ----------
function safeEqual(a, b) {
  const x = Buffer.from(String(a));
  const y = Buffer.from(String(b));
  return x.length === y.length && timingSafeEqual(x, y);
}

function requireAccess(req, res, next) {
  if (!ACCESS_CODE) return next();
  const bearer = req.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];
  if (safeEqual(req.get('x-access-code') || bearer || '', ACCESS_CODE)) return next();
  res.status(401).json({ error: 'Kode akses salah atau belum diisi.' });
}

const hits = new Map(); // ip -> [timestamp]
function rateLimit(req, res, next) {
  const now = Date.now();
  const list = (hits.get(req.ip) || []).filter((t) => now - t < 60_000);
  if (list.length >= RATE_PER_MINUTE) {
    return res.status(429).json({ error: 'Terlalu cepat. Tunggu sebentar lalu coba lagi.' });
  }
  list.push(now);
  hits.set(req.ip, list);
  next();
}
setInterval(() => {
  const now = Date.now();
  for (const [ip, list] of hits) {
    if (!list.some((t) => now - t < 60_000)) hits.delete(ip);
  }
}, 5 * 60_000).unref();

const today = () => new Date().toLocaleDateString('en-CA', { timeZone: 'Asia/Makassar' });
let daily = { day: today(), count: 0 };
function dailyCap(req, res, next) {
  if (daily.day !== today()) daily = { day: today(), count: 0 };
  if (daily.count >= DAILY_MAX_REQUESTS) {
    return res.status(429).json({ error: 'Batas pemakaian harian tercapai. Coba lagi besok.' });
  }
  daily.count += 1;
  next();
}

// ---------- Util ----------
function cleanMessages(raw) {
  if (!Array.isArray(raw)) return [];
  const out = raw
    .filter((m) => m && (m.role === 'user' || m.role === 'assistant') && typeof m.content === 'string')
    .map((m) => ({ role: m.role, content: m.content.trim().slice(0, MAX_CHARS) }))
    .filter((m) => m.content)
    .slice(-MAX_HISTORY);
  while (out.length && out[0].role !== 'user') out.shift();
  return out;
}

const runtime = new TaskRuntime(
  new TaskStore(process.env.TASK_DATA_DIR || fileURLToPath(new URL('../data/tasks', import.meta.url))),
  ({ agent, ...args }) => streamLocal({ ...args, model: agent.leader ? MODEL_LEADER : MODEL_TEAM }),
  MAX_TOKENS,
);

app.get('/api/config', (_req, res) => res.json({ needsCode: Boolean(ACCESS_CODE), provider: 'ollama' }));
app.get('/api/verify', requireAccess, (_req, res) => res.json({ ok: true }));
installA2A(app, { runtime, requireAccess, rateLimit, dailyCap, port: PORT, protectedAccess: Boolean(ACCESS_CODE) });

app.post('/api/chat', requireAccess, rateLimit, async (req, res) => {
  const agent = agentById(req.body?.agentId);
  if (!agent?.active) return res.status(400).json({ error: 'Agen tidak ditemukan.' });
  const messages = cleanMessages(req.body?.messages);
  if (messages.at(-1)?.role !== 'user') return res.status(400).json({ error: 'Pesan kosong.' });
  const taskId = req.body?.taskId;
  if (taskId !== undefined && (typeof taskId !== 'string' || taskId.length > 128)) {
    return res.status(400).json({ error: 'ID tugas tidak valid.' });
  }
  let allowed = false;
  dailyCap(req, res, () => { allowed = true; });
  if (!allowed) return;

  const initial = [];
  const send = (event) => {
    if (res.destroyed || res.writableEnded) return;
    if (!res.headersSent) initial.push(event);
    else res.write(`data: ${JSON.stringify(event)}\n\n`);
  };
  let job;
  try {
    job = runtime.submit({
      agentId: agent.id, conversation: messages, notify: send,
      message: { messageId: randomUUID(), role: 'ROLE_USER', parts: [{ text: messages.at(-1).content }], ...(taskId && { taskId }) },
    });
  } catch (cause) {
    return res.status(cause.rpcCode === -32001 ? 404 : cause.rpcCode === -32602 ? 409 : 503)
      .json({ error: cause.rpcCode ? cause.message : 'Tugas tidak dapat disimpan.' });
  }

  res.writeHead(200, {
    'Content-Type': 'text/event-stream; charset=utf-8',
    'Cache-Control': 'no-cache, no-transform',
    'X-Accel-Buffering': 'no',
  });
  for (const event of initial) send(event);
  const heartbeat = setInterval(() => {
    if (!res.destroyed && !res.writableEnded) res.write(': masih berjalan\n\n');
  }, 15000);
  res.once('close', () => clearInterval(heartbeat));
  try {
    const task = await job.done;
    if (task.status.state === state('FAILED') || task.status.state === state('CANCELED')) {
      send({ error: task.status.message.parts[0].text });
    } else send({ done: true });
  } catch {
    send({ error: 'Status tugas tidak dapat disimpan atau dipulihkan.' });
  } finally {
    clearInterval(heartbeat);
    res.end();
  }
});

app.use((err,req,res,next) => {
 if (res.headersSent) return next(err);
 res.status(err.status === 413 ? 413 : 400).json({error:'Format permintaan tidak valid atau terlalu besar.'});
});

// ---------- Frontend hasil build (produksi) ----------
const dist = fileURLToPath(new URL('../dist', import.meta.url));
if (existsSync(dist)) {
  app.use(express.static(dist, { maxAge: '1h' }));
  app.use((req, res, next) => {
    if (req.method !== 'GET' || req.path.startsWith('/api/') || req.path.startsWith('/.well-known/')) return next();
    res.sendFile(`${dist}/index.html`);
  });
}

export const server = app.listen(PORT, '127.0.0.1', () => {
  console.log(`GRÜN AI Office berjalan di http://localhost:${PORT}`);
  console.log(`Ollama: ${localBase()} | ${MODEL_LEADER}`);
  console.log(ACCESS_CODE ? 'Kode akses aktif.' : 'Akses lokal tanpa kode.');
});
