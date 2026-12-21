import './style.css';
import { AGENTS, OFFICE, FLOORS, agentById } from '../shared/roster.js';
import { summarize, boardLines, opsBriefing } from './report.js';
import { renderMarkdown } from './md.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode, getHistory, streamChat } from './chat.js';

const $ = (id) => document.getElementById(id);
applyIcons(document);
$('office-name').textContent = OFFICE.name;
$('office-subtitle').textContent = 'Kantor satu ruang';
document.title = OFFICE.name;

// Laporan dibaca per ruang backend (data sama dengan sebelumnya): Sales & Marketing dan Operations.
// Di kantor satu ruang keduanya hanya area kerja; ruang dengan karakter adalah sudut Operations.
const ROOMS = FLOORS.map((f) => ({ id: f.room, name: f.name, color: f.color, board: f.character ? 'operations' : 'sales' }));
const SALES_ROOM = ROOMS[0];
const OPS_FLOOR = FLOORS.find((f) => f.character);
const OPS = OPS_FLOOR ? { ...OPS_FLOOR.character, color: OPS_FLOOR.color, zoneName: 'Operations' } : null;
const OPS_ROOM = ROOMS.find((r) => r.board === 'operations');

let stage = null;
let tags = null;
let selectedId = null;
let open = ''; // panel di slot kanan: '' | 'chat' | 'ops' | 'report'
let reportRoom = SALES_ROOM.id;
const timers = new Map();

try {
  stage = createStage($('scene'), { ops: OPS });
  tags = createTags(stage, $('tags'), { buttons: OPS ? { [OPS.id]: $('ops-tag') } : {} });
} catch {
  $('scene').hidden = true;
  $('welcome').querySelector('p').textContent = 'Tampilan 3D tidak tersedia. Pilih agen lewat tab di atas.';
}
document.body.dataset.view = 'office';

function setStatus(id, status) {
  const c = stage?.office.byId.get(id);
  if (!c) return;
  clearTimeout(timers.get(id));
  c.status = status;
  if (status === 'done') timers.set(id, setTimeout(() => { if (c.status === 'done') c.status = 'idle'; }, 5000));
}
const panel = createPanel({ onSelect: selectAgent, onClose: closeChat, onStatus: setStatus, onNeedCode: () => showGate('Masukkan PIN kantor yang benar.'), isDemo: () => false });

// ---------- tab agen + menu "Lainnya" untuk tab yang tidak muat ----------
const entries = [
  { key: 'home', label: 'Kantor', run: () => closeSlot() },
  ...AGENTS.map((a) => ({ key: a.id, label: a.name, run: () => selectAgent(a.id) })),
  ...(OPS ? [{ key: OPS.id, label: OPS.name, ops: true, run: () => openOps() }] : []),
];
for (const e of entries) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = e.ops ? 'chip ops-chip' : 'chip';
  b.textContent = e.label;
  b.dataset.key = e.key;
  if (e.ops) b.style.setProperty('--c', OPS.color);
  b.addEventListener('click', e.run);
  e.chip = b;
  $('chips').append(b);
}
const activeKey = () => (open === 'chat' ? selectedId : open === 'ops' ? OPS?.id : open === 'report' ? null : 'home');
function mark() {
  const key = activeKey();
  for (const e of entries) e.chip.setAttribute('aria-pressed', String(e.key === key));
  for (const item of $('more-menu').children) item.setAttribute('aria-checked', String(item.dataset.key === key));
  $('chips-more').classList.toggle('has-active', entries.some((e) => e.key === key && e.chip.hidden));
  $('report-btn').setAttribute('aria-expanded', String(open === 'report'));
  $('report-btn').classList.toggle('on', open === 'report');
}
// Tab tidak pernah terpotong: yang tidak muat dipindah utuh ke menu "Lainnya".
function fitChips() {
  const nav = $('chips');
  const more = $('chips-more');
  for (const e of entries) e.chip.hidden = false;
  more.hidden = true;
  if (nav.scrollWidth > nav.clientWidth + 1) {
    more.hidden = false;
    for (let i = entries.length - 1; i > 0 && nav.scrollWidth > nav.clientWidth + 1; i -= 1) entries[i].chip.hidden = true;
  }
  const menu = $('more-menu');
  menu.replaceChildren();
  for (const e of entries.filter((x) => x.chip.hidden)) {
    const item = document.createElement('button');
    item.type = 'button';
    item.setAttribute('role', 'menuitemradio');
    item.dataset.key = e.key;
    item.textContent = e.label;
    item.addEventListener('click', () => { setMenu(false); e.run(); });
    menu.append(item);
  }
  if (more.hidden) setMenu(false);
  mark();
}
function setMenu(show) {
  $('more-menu').hidden = !show;
  $('chips-more').setAttribute('aria-expanded', String(show));
  if (show) $('more-menu').querySelector('button')?.focus({ preventScroll: true });
}
$('chips-more').addEventListener('click', () => setMenu($('more-menu').hidden));
addEventListener('pointerdown', (e) => { if (!e.target.closest('.more-wrap')) setMenu(false); });
new ResizeObserver(fitChips).observe($('topbar'));

// ---------- slot kanan: satu panel saja (chat, briefing Operations, atau laporan) ----------
function setOpen(kind) {
  if (open === 'report' && kind !== 'report') resetRoomChat();
  open = kind;
  document.body.dataset.panel = kind;
  document.body.classList.toggle('slot-open', Boolean(kind));
  $('panel').inert = kind !== 'chat';
  $('panel').setAttribute('aria-hidden', String(kind !== 'chat'));
  $('ops-panel').hidden = kind !== 'ops';
  $('report-panel').hidden = kind !== 'report';
  $('ops-tag').setAttribute('aria-expanded', String(kind === 'ops'));
  if (kind !== 'chat' && selectedId) {
    if (stage) stage.office.byId.get(selectedId).selected = false;
    selectedId = null;
    panel.close();
    tags?.setSelected(null);
  }
  if (!kind || kind === 'report') stage?.setRing(null);
  mark();
  if (kind !== 'chat') history.replaceState(null, '', location.pathname + location.search);
}
function closeSlot(focus) {
  if (!open) return;
  setOpen('');
  (focus || $('start-chat')).focus({ preventScroll: true });
}

// ---------- chat Sales ----------
function selectAgent(id) {
  const a = agentById(id);
  if (!a) return;
  if (open !== 'chat') setOpen('chat');
  if (selectedId && stage) stage.office.byId.get(selectedId).selected = false;
  selectedId = id;
  panel.open(id);
  const c = stage?.office.byId.get(id);
  if (c) {
    c.selected = true;
    c.wave();
    stage.setRing(c, '#52796f');
    tags.setSelected(id);
  }
  mark();
  history.replaceState(null, '', '#' + id);
}
function closeChat() {
  if (open === 'chat') closeSlot();
}
$('start-chat').addEventListener('click', () => selectAgent('coordinator'));

stage?.onClick((id) => {
  if (OPS && id === OPS.id) openOps();
  else if (id) selectAgent(id);
});
stage?.onHover((id) => tags?.setHovered(id));
// Kotak layar ruang (px kanvas) untuk uji "seluruh ruang terlihat utuh"; diperbarui berkala, bukan tiap frame.
// settled = kotak itu tidak berubah sejak sampel sebelumnya (kamera tidak sedang zoom/geser).
stage?.onFrame(() => {
  if (stage.frames % 10) return;
  const r = stage.roomBox();
  const fit = [r.l, r.t, r.r, r.b, r.w, r.h].map((n) => Math.round(n)).join(',');
  $('stage').dataset.settled = fit === $('stage').dataset.roomFit ? '1' : '0';
  $('stage').dataset.roomFit = fit;
  // pelat papan nama dalam koordinat viewport (px), untuk uji E2E terhadap kotak tag nama
  const c = stage.renderer.domElement.getBoundingClientRect();
  $('stage').dataset.signs = JSON.stringify(stage.signBoxes().map((s) => [s.id, ...[s.l + c.left, s.t + c.top, s.r + c.left, s.b + c.top].map((n) => Math.round(n * 10) / 10)]));
});

// ---------- laporan ruang (panel lewat tombol "Laporan") ----------
const reports = new Map();
const roomCodes = new Map();
const reportRequests = new Map();
let roomChat = null;

function resetRoomChat() {
  roomChat?.abort();
  roomChat = null;
  $('room-question').value = '';
  $('room-chat').querySelector('button').disabled = false;
  for (const id of ['room-chat-status', 'room-narration']) {
    $(id).textContent = '';
    $(id).hidden = true;
  }
  delete $('room-chat-status').dataset.status;
  $('room-evidence').hidden = true;
  for (const id of ['evidence-title', 'evidence-source', 'evidence-text', 'evidence-json']) {
    $(id).textContent = '';
  }
}

function selectReport(roomId) {
  resetRoomChat();
  $('room-code').value = '';
  reportRoom = roomId;
  showReport(roomId);
}
for (const r of ROOMS) {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('role', 'tab');
  b.dataset.room = r.id;
  b.textContent = r.name;
  b.addEventListener('click', () => selectReport(r.id));
  $('report-tabs').append(b);
}
function renderReport(roomId, state) {
  const room = ROOMS.find((r) => r.id === roomId);
  const s = state.report ? summarize(state.report) : null;
  stage?.office.setBoard(room.board, s ? boardLines(s) : [state.error || 'Memuat laporan…']);
  if (room === OPS_ROOM && open === 'ops') fillOps(state);
  if (roomId !== reportRoom) return;
  for (const t of $('report-tabs').children) t.setAttribute('aria-selected', String(t.dataset.room === roomId));
  const card = $('report-panel');
  card.classList.toggle('error', Boolean(state.error));
  card.style.setProperty('--c', room.color);
  $('report-kicker').textContent = 'Laporan ruang';
  $('report-title').textContent = state.error || s?.title || 'Memuat laporan…';
  $('room-access').hidden = !state.denied;
  $('room-chat').hidden = !roomCodes.has(roomId) || !(state.report || state.unavailable);
  const badges = $('report-badges');
  const meta = $('report-meta');
  const list = $('report-sources');
  badges.replaceChildren();
  meta.replaceChildren();
  list.replaceChildren();
  const reportText = $('report-text');
  if (room === SALES_ROOM) reportText.innerHTML = renderMarkdown(s?.text || '');
  else reportText.textContent = s?.text || '';
  if (!s) return;
  for (const b of s.badges) {
    const el = document.createElement('span');
    el.textContent = b;
    badges.append(el);
  }
  for (const [k, v] of s.meta) {
    const dt = document.createElement('dt');
    const dd = document.createElement('dd');
    dt.textContent = k;
    dd.textContent = v;
    meta.append(dt, dd);
  }
  for (const src of s.sources) {
    const li = document.createElement('li');
    const a = document.createElement('span');
    const b = document.createElement('span');
    a.textContent = src.title;
    b.textContent = [src.status, src.freshness].filter(Boolean).join(' · ');
    li.classList.toggle('bad', src.status !== 'ok');
    li.append(a, b);
    list.append(li);
  }
}
async function loadReport(roomId, code = roomCodes.get(roomId)) {
  const request = Symbol();
  reportRequests.set(roomId, request);
  let state;
  try {
    const headers = { 'x-access-code': getCode(), 'x-office-room-code': code || '' };
    const response = await fetch(`/api/office/rooms/${encodeURIComponent(roomId)}/report`, { headers });
    const payload = await response.json();
    if (response.ok && payload.room === roomId) state = { report: payload };
    else if (response.status === 401) state = { denied: true, error: 'Masukkan kode Visual yang sah untuk ruang ini.' };
    else if (response.status === 503 && payload.roomReport?.room === roomId
      && payload.roomReport.status === 'unavailable') {
      state = { unavailable: true, error: 'Laporan ruang tidak tersedia.' };
    } else state = { error: 'Laporan ruang tidak dapat dibaca.' };
  } catch {
    state = { error: 'Backend tidak dapat dihubungi.' };
  }
  if (reportRequests.get(roomId) !== request) return;
  if (code && (state.report || state.unavailable)) roomCodes.set(roomId, code);
  else roomCodes.delete(roomId);
  if (state.report) reports.set(roomId, state);
  else reports.delete(roomId);
  renderReport(roomId, state);
}
function showReport(roomId) {
  const cached = reports.get(roomId);
  if (cached) renderReport(roomId, cached);
  else { renderReport(roomId, {}); loadReport(roomId); }
}
$('report-btn').addEventListener('click', () => {
  if (open === 'report') return closeSlot($('report-btn'));
  setOpen('report');
  showReport(reportRoom);
  $('report-close').focus({ preventScroll: true });
});
$('report-close').addEventListener('click', () => closeSlot($('report-btn')));
$('room-access').addEventListener('submit', (event) => {
  event.preventDefault();
  const input = $('room-code');
  const code = input.value.trim();
  input.value = '';
  if (code) loadReport(reportRoom, code);
});
$('room-chat').addEventListener('submit', async (event) => {
  event.preventDefault();
  const question = $('room-question').value.trim();
  const room = reportRoom;
  const roomCode = roomCodes.get(room);
  if (!question || !roomCode || roomChat) return;
  resetRoomChat();
  const turn = new AbortController();
  roomChat = turn;
  const submit = $('room-chat').querySelector('button');
  const status = $('room-chat-status');
  submit.disabled = true;
  status.hidden = false;
  status.textContent = 'Menunggu jawaban…';
  try {
    await streamChat('coordinator', [{ role: 'user', content: question }], {
      room, roomCode, signal: turn.signal,
      onText: (_, full) => {
        if (roomChat !== turn) return;
        $('room-narration').hidden = false;
        $('room-narration').textContent = full;
      },
      onRoomReport: (event) => {
        if (roomChat !== turn) return;
        status.dataset.status = event.status;
        status.textContent = event.status === 'unavailable' ? 'Laporan ruang tidak tersedia.' : 'Laporan ruang tersedia.';
      },
      onReportEvidence: ({ status: availability, report }) => {
        if (roomChat !== turn || availability !== 'available') return;
        $('evidence-title').textContent = report.title || 'Laporan ruang';
        $('evidence-source').textContent = report.source || '';
        $('evidence-text').textContent = typeof report.report === 'string' ? report.report : '';
        $('evidence-json').textContent = JSON.stringify(report, null, 2);
        $('room-evidence').hidden = false;
      },
    });
  } catch (error) {
    if (roomChat !== turn) return;
    status.textContent = error.message;
    if (error.code === 401) {
      roomCodes.delete(room);
      reports.delete(room);
      renderReport(room, { denied: true, error: 'Masukkan kode Visual yang sah untuk ruang ini.' });
    }
  } finally {
    if (roomChat === turn) {
      roomChat = null;
      submit.disabled = false;
    }
  }
});

// ---------- karakter Operations (sudut kanan) ----------
// Klik karakter, tag namanya, atau tab Operations membuka briefing.
function fillOps(state) {
  const b = state.report ? opsBriefing(state.report) : null;
  $('ops-title').textContent = state.error || b?.title || 'Memuat laporan…';
  $('ops-source').textContent = b?.source || '—';
  $('ops-date').textContent = b?.businessDate || '—';
  $('ops-rules').hidden = !b;
  $('ops-rules').textContent = b ? (b.proposal ? `Aturan masih usulan · ${b.rules}` : b.rules) : '';
  const list = $('ops-priority');
  list.replaceChildren();
  for (const p of b?.priorities || []) {
    const li = document.createElement('li');
    li.textContent = p.id;
    if (p.category) {
      const c = document.createElement('small');
      c.textContent = p.category;
      li.append(c);
    }
    list.append(li);
  }
}
function openOps() {
  if (!OPS) return;
  setOpen('ops');
  $('ops-kicker').textContent = OPS_FLOOR.name;
  fillOps(reports.get(OPS_ROOM.id) || {});
  if (!reports.has(OPS_ROOM.id)) loadReport(OPS_ROOM.id);
  $('ops-panel').style.setProperty('--c', OPS.color);
  const c = stage?.office.byId.get(OPS.id);
  if (c) { c.wave(); stage.setRing(c, OPS.color); }
  $('ops-close').focus({ preventScroll: true });
}
if (OPS) {
  const tag = $('ops-tag');
  tag.setAttribute('aria-label', `${OPS.name}: buka briefing Operations`);
  tag.addEventListener('click', openOps);
  $('ops-close').addEventListener('click', () => closeSlot(tag));
  $('ops-report').addEventListener('click', () => {
    setOpen('report');
    selectReport(OPS_ROOM.id);
    $('report-close').focus({ preventScroll: true });
  });
  if (!stage) { tag.textContent = OPS.name; tag.classList.add('static'); }
} else {
  $('ops-tag').hidden = true;
}

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (!$('more-menu').hidden) { setMenu(false); $('chips-more').focus(); return; }
  if (open === 'ops') closeSlot($('ops-tag'));
  else if (open === 'report') closeSlot($('report-btn'));
  else if (open === 'chat') closeSlot();
});

// ---------- gerbang PIN kantor ----------
function showGate(message = '') {
  $('gate').hidden = false;
  $('gate-error').hidden = !message;
  $('gate-error').textContent = message;
  setTimeout(() => $('gate-input').focus(), 50);
}
$('gate-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const input = $('gate-input');
  const pin = input.value;
  if (!/^[0-9]{4}$/.test(pin)) return showGate('Masukkan tepat 4 angka.');
  input.value = '';
  try {
    const r = await fetch('/api/verify', { headers: { 'x-access-code': pin } });
    if (r.status === 401) return showGate('PIN kantor salah.');
    if (!r.ok) return showGate('Server belum siap.');
    setCode(pin);
    $('gate').hidden = true;
    reports.clear();
    roomCodes.clear();
    resetRoomChat();
    for (const r2 of ROOMS) loadReport(r2.id);
  } catch {
    showGate('Backend tidak dapat dihubungi.');
  }
});
$('btn-export').addEventListener('click', () => {
  if (!selectedId) return;
  const text = getHistory(selectedId).map((m) => `## ${m.role === 'user' ? 'Anda' : agentById(selectedId).name}\n\n${m.content}`).join('\n\n');
  const url = URL.createObjectURL(new Blob([text], { type: 'text/markdown;charset=utf-8' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = `chat-${selectedId}.md`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
});

(async () => {
  const cfg = await fetchConfig();
  $('connection').textContent = cfg.offline ? 'Backend offline' : cfg.configured ? 'GPT-6 Luna' : 'Luna belum diatur';
  $('connection').title = cfg.offline ? 'Backend offline' : cfg.configured ? 'Terhubung ke GPT-6 Luna' : 'GPT-6 Luna belum dikonfigurasi';
  if (cfg.offline) {
    $('banner').hidden = false;
    $('banner').textContent = 'Backend belum terhubung. Jalankan npm run dev atau npm start.';
  }
  if (cfg.needsCode) {
    let valid = false;
    if (getCode()) { try { valid = (await fetch('/api/verify', { headers: { 'x-access-code': getCode() } })).ok; } catch {} }
    if (!valid) showGate();
  }
  let id = '';
  try { id = decodeURIComponent(location.hash.slice(1)); } catch {}
  // Tautan lama #lantai-N dialihkan ke tampilan kantor biasa.
  if (/^lantai-\d+$/.test(id)) history.replaceState(null, '', location.pathname + location.search);
  setOpen('');
  for (const r of ROOMS) loadReport(r.id);
  if (agentById(id)) selectAgent(id);
  fitChips();
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
})();
