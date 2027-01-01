// Klien chat: simpan riwayat per karyawan (localStorage, opsional) dan baca stream SSE dari /api/chat.

const KEY_HISTORY = 'grun-ai-office.history.v1';
const KEY_CODE = 'grun-ai-office.code';

const safe = {
  get(k) {
    try { return localStorage.getItem(k); } catch { return null; }
  },
  set(k, v) {
    try { localStorage.setItem(k, v); } catch { /* abaikan */ }
  },
  del(k) {
    try { localStorage.removeItem(k); } catch { /* abaikan */ }
  },
};

let histories = {};
const read = () => { try { histories = JSON.parse(safe.get(KEY_HISTORY) || '{}') || {}; } catch { histories = {}; } };
read();
// Tab lain memakai riwayat yang sama; tanpa ini, tulisan berikutnya dari tab ini menghapus pesannya.
export function onHistoryChange(changed) {
  addEventListener('storage', (event) => {
    if (event.key !== KEY_HISTORY && event.key !== null) return;
    read();
    changed();
  });
}

const persist = () => safe.set(KEY_HISTORY, JSON.stringify(histories));

export const getHistory = (id) => histories[id] || [];
export function setHistory(id, list) {
  histories[id] = list.slice(-40);
  persist();
}
export function clearHistory(id) {
  delete histories[id];
  persist();
}

export const getCode = () => { try { return sessionStorage.getItem(KEY_CODE) || ''; } catch { return ''; } };
export const setCode = c => { try { if(c) sessionStorage.setItem(KEY_CODE,c); else sessionStorage.removeItem(KEY_CODE); } catch {} };

export async function fetchConfig() {
  try {
    const r = await fetch('/api/config');
    if (!r.ok) throw new Error('config');
    return await r.json();
  } catch {
    return { demo: false, needsCode: false, offline: true };
  }
}

// Backend mengirim tanda hidup setiap 15 detik selama jawaban dikerjakan. Lebih lama dari ini tanpa satu byte pun
// berarti koneksinya mati tanpa pernah ditutup; tanpa batas ini agen tampak bekerja selamanya.
const SILENT_MS = 45_000;
async function next(reader, ms) {
  let timer;
  const silent = new Promise((_, fail) => { timer = setTimeout(() => fail(new Error('Respons terputus. Silakan coba lagi.')), ms); });
  try { return await Promise.race([reader.read(), silent]); }
  catch (error) { reader.cancel().catch(() => { /* koneksinya memang sudah mati */ }); throw error; }
  finally { clearTimeout(timer); }
}

// Mengirim riwayat + pesan baru. Memanggil onText(potongan) saat streaming.
// Melempar Error dengan .code === 401 bila kode akses salah.
export async function streamChat(agentId, messages, {
  onText, onTask, onStage, onPhase, onReport, onDecided, onRoomReport, onReportEvidence, signal, taskId, room, briefing, context, silentMs = SILENT_MS,
}) {
  const headers = { 'Content-Type': 'application/json', 'x-access-code': getCode() };
  const sent = messages.map(({ role, content }) => ({ role, content }));
  const body = room ? { agentId, messages: sent, room } : { agentId, messages: sent, taskId, briefing, context };
  let res;
  try {
    res = await fetch('/api/chat', {
      method: 'POST',
      headers,
      body: JSON.stringify(body),
      signal,
    });
  } catch (e) {
    if (e.name === 'AbortError') throw e;
    throw new Error('Tidak bisa menghubungi server. Cek koneksi atau pastikan backend jalan.');
  }

  if (!res.ok) {
    let msg = 'Terjadi kesalahan.';
    try { msg = (await res.json()).error || msg; } catch { /* abaikan */ }
    const err = new Error(msg);
    err.code = res.status;
    throw err;
  }

  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  let full = '';
  let completed = false;

  for (;;) {
    const { value, done } = await next(reader, silentMs);
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    let idx;
    while ((idx = buffer.indexOf('\n\n')) >= 0) {
      const raw = buffer.slice(0, idx).trim();
      buffer = buffer.slice(idx + 2);
      if (!raw.startsWith('data:')) continue;
      let evt;
      try { evt = JSON.parse(raw.slice(5).trim()); } catch { continue; }
      if (evt.task) onTask?.(evt.task);
      if (evt.stage) onStage?.(evt.stage);
      if (evt.activity) onPhase?.(evt.activity);
      if (evt.report) onReport?.(evt.report);
      if (evt.decided) onDecided?.();
      if (room && evt.roomReport?.room === room) onRoomReport?.(evt.roomReport);
      if (room && evt.reportEvidence?.room === room && evt.reportEvidence.report?.room === room) {
        onReportEvidence?.(evt.reportEvidence);
      }
      if (evt.error) throw new Error(evt.error);
      if (evt.done) completed = true;
      if (evt.t) {
        full += evt.t;
        onText(evt.t, full);
      }
    }
  }
  if (!completed) throw new Error('Respons terputus. Silakan coba lagi.');
  return full;
}
