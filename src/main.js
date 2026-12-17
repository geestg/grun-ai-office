import './style.css';
import { AGENTS, OFFICE, FLOORS, agentById, floorByLevel } from '../shared/roster.js';
import * as THREE from 'three';
import { summarize, boardLines, opsBriefing } from './report.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode, getHistory } from './chat.js';

const $ = (id) => document.getElementById(id);
applyIcons(document);
$('office-name').textContent = OFFICE.name;
$('office-subtitle').textContent = OFFICE.subtitle;
document.title = OFFICE.name + ' · Sales & Marketing';

const SALES_FLOOR = FLOORS[0].level;
const OPS_FLOOR = FLOORS.find((f) => f.character)?.level;
const OPS = floorByLevel(OPS_FLOOR)?.character;
let selectedId = null;
let stage = null;
let tags = null;
let floor = SALES_FLOOR;
let opsOpen = false;
const timers = new Map();

try {
  stage = createStage($('scene'));
  tags = createTags(stage, $('tags'), { onFloor: (level) => setFloor(level, true) });
} catch {
  $('scene').hidden = true;
  $('hint').textContent = 'Tampilan 3D tidak tersedia. Gunakan tab agen atau tombol lantai.';
}

function setStatus(id, status) {
  const c = stage?.office.byId.get(id);
  if (!c) return;
  clearTimeout(timers.get(id));
  c.status = status;
  if (status === 'done') timers.set(id, setTimeout(() => { if (c.status === 'done') c.status = 'idle'; }, 5000));
}
const panel = createPanel({ onSelect: selectAgent, onClose: closeChat, onStatus: setStatus, onNeedCode: () => showGate('Kode akses salah atau belum diisi.'), isDemo: () => false });

// ---------- tab agen, dikelompokkan per lantai ----------
function chip(text, onClick, extra = {}) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = extra.className || 'chip';
  b.textContent = text;
  Object.assign(b.dataset, extra.data || {});
  b.addEventListener('click', onClick);
  return b;
}
function chipGroup(f) {
  const g = document.createElement('div');
  g.className = 'chip-group';
  g.dataset.level = f.level;
  g.style.setProperty('--c', f.color);
  g.setAttribute('role', 'group');
  g.setAttribute('aria-label', `Lantai ${f.level} · ${f.name}`);
  const label = document.createElement('span');
  label.className = 'group-label';
  label.textContent = `L${f.level}`;
  label.title = `Lantai ${f.level} · ${f.name}`;
  g.append(label);
  return g;
}
$('chips').append(chip('Kantor', () => { closeChat(); closeOps(false); }, { data: { home: '1' } }));
{
  const sales = chipGroup(floorByLevel(SALES_FLOOR));
  for (const a of AGENTS) sales.append(chip(a.name, () => selectAgent(a.id), { data: { id: a.id } }));
  $('chips').append(sales);
  if (OPS) {
    const ops = chipGroup(floorByLevel(OPS_FLOOR));
    ops.append(chip(OPS.name, () => openOps(), { className: 'chip ops-chip', data: { ops: OPS.id } }));
    $('chips').append(ops);
  }
}
function mark() {
  for (const b of $('chips').querySelectorAll('button')) {
    const on = b.dataset.ops ? opsOpen : b.dataset.home ? !selectedId && !opsOpen : b.dataset.id === selectedId;
    b.setAttribute('aria-pressed', String(on));
  }
  const rail = $('chips');
  const active = rail.querySelector('[aria-pressed="true"]');
  // Geser rail saja (bukan halaman) supaya tab aktif terlihat.
  if (active) {
    const r = rail.getBoundingClientRect();
    const b = active.getBoundingClientRect();
    if (b.left < r.left || b.right > r.right) rail.scrollBy({ left: b.left - r.left - (r.width - b.width) / 2, behavior: 'smooth' });
  }
}
// Tab tidak pernah terpotong diam-diam: tepi memudar dan tombol geser muncul bila tidak muat.
function updateRail() {
  const el = $('chips');
  const max = el.scrollWidth - el.clientWidth;
  $('chips-prev').hidden = el.scrollLeft <= 2;
  $('chips-next').hidden = el.scrollLeft >= max - 2;
  el.classList.toggle('fade-left', el.scrollLeft > 2);
  el.classList.toggle('fade-right', el.scrollLeft < max - 2);
}
const scrollRail = (dir) => $('chips').scrollBy({ left: dir * $('chips').clientWidth * 0.7, behavior: 'smooth' });
$('chips-prev').addEventListener('click', () => scrollRail(-1));
$('chips-next').addEventListener('click', () => scrollRail(1));
$('chips').addEventListener('scroll', updateRail, { passive: true });
new ResizeObserver(updateRail).observe($('chips'));

// ---------- indikator lantai fokus (kolom kiri; lantai 2 di atas) ----------
for (const f of [...FLOORS].reverse()) {
  const b = document.createElement('button');
  b.type = 'button';
  b.dataset.level = f.level;
  b.style.setProperty('--c', f.color);
  const n = document.createElement('b');
  n.textContent = f.level;
  const t = document.createElement('span');
  t.textContent = f.name;
  b.append(n, t);
  b.setAttribute('aria-label', `Fokus ke Lantai ${f.level}: ${f.name}`);
  b.addEventListener('click', () => setFloor(f.level, true));
  $('floor-focus').append(b);
}

// ---------- chat Sales (lantai 1) ----------
function setPanelOpen(open) {
  document.body.classList.toggle('chatting', open);
  $('panel').inert = !open;
  $('panel').setAttribute('aria-hidden', String(!open));
}
function selectAgent(id) {
  const a = agentById(id);
  if (!a) return;
  closeOps(false);
  if (floor !== SALES_FLOOR) setFloor(SALES_FLOOR);
  if (selectedId && stage) stage.office.byId.get(selectedId).selected = false;
  selectedId = id;
  setPanelOpen(true);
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
  if (!selectedId) return;
  if (stage) stage.office.byId.get(selectedId).selected = false;
  selectedId = null;
  panel.close();
  setPanelOpen(false);
  stage?.setRing(null);
  tags?.setSelected(null);
  mark();
  history.replaceState(null, '', floor === SALES_FLOOR ? location.pathname + location.search : `#lantai-${floor}`);
  $('start-chat').focus({ preventScroll: true });
}
$('start-chat').addEventListener('click', () => selectAgent('coordinator'));

// ---------- fokus lantai ----------
const reports = new Map();
function setFloor(level, fromUser = false) {
  const f = floorByLevel(level);
  if (!f) return;
  if (level !== OPS_FLOOR) closeOps(false);
  if (selectedId && level !== SALES_FLOOR) closeChat();
  floor = level;
  document.body.dataset.floor = String(level);
  $('ops-tag').classList.toggle('far', level !== OPS_FLOOR);
  $('office-subtitle').textContent = `Lantai ${level} · ${f.name}`;
  document.title = `${OFFICE.name} · ${f.name}`;
  for (const b of $('floor-focus').querySelectorAll('button')) b.setAttribute('aria-pressed', String(Number(b.dataset.level) === level));
  $('report-open').querySelector('span').textContent = `Laporan Lantai ${level}`;
  stage?.focusFloor(level);
  if (fromUser && !selectedId) history.replaceState(null, '', level === SALES_FLOOR ? location.pathname + location.search : `#lantai-${level}`);
  showReport(level);
}
stage?.onClick((hit) => {
  if (OPS && hit.agentId === OPS.id) openOps();
  else if (hit.agentId) selectAgent(hit.agentId);
  else if (hit.level && hit.level !== floor) setFloor(hit.level, true);
});
stage?.onHover((hit) => { tags?.setHovered(hit.agentId); tags?.setRoom(hit.room); });

// ---------- kartu laporan lantai (kolom kanan) ----------
function renderReport(level, state) {
  const s = state.report ? summarize(state.report) : null;
  stage?.office.setBoard(level, s ? boardLines(s) : [state.error || 'Memuat laporan…']);
  if (level === OPS_FLOOR && opsOpen) fillOps(state);
  if (level !== floor) return;
  const f = floorByLevel(level);
  const card = $('floor-report');
  card.classList.toggle('error', Boolean(state.error));
  card.style.setProperty('--c', f.color);
  $('report-floor').textContent = `Lantai ${level} · ${f.name}`;
  $('report-title').textContent = state.error || s?.title || 'Memuat laporan…';
  const badges = $('report-badges');
  const meta = $('report-meta');
  const list = $('report-sources');
  badges.replaceChildren();
  meta.replaceChildren();
  list.replaceChildren();
  $('report-text').textContent = s?.text || '';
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
async function loadReport(level) {
  const f = floorByLevel(level);
  let state;
  try {
    const r = await fetch(`/api/office/rooms/${encodeURIComponent(f.room)}/report`, { headers: { 'x-access-code': getCode() } });
    if (r.status === 401) { state = { error: 'Masukkan kode akses untuk melihat laporan.' }; showGate(); }
    else if (r.status === 503) state = { error: 'Mode fixture sintetis belum aktif di backend.' };
    else if (!r.ok) state = { error: 'Laporan ruang tidak dapat dibaca.' };
    else state = { report: await r.json() };
  } catch {
    state = { error: 'Backend tidak dapat dihubungi.' };
  }
  if (state.report) reports.set(level, state);
  renderReport(level, state);
}
function showReport(level) {
  const cached = reports.get(level);
  if (cached) renderReport(level, cached);
  else { renderReport(level, {}); loadReport(level); }
}
function setReportOpen(open) {
  document.body.classList.toggle('report-closed', !open);
  $('report-open').hidden = open;
  (open ? $('report-close') : $('report-open')).focus({ preventScroll: true });
}
$('report-close').addEventListener('click', () => setReportOpen(false));
$('report-open').addEventListener('click', () => setReportOpen(true));

// ---------- karakter Operations (lantai 2) ----------
// Klik karakter, tombol namanya, atau tab Operations membuka briefing. Chat Operations sengaja belum ada.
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
  closeChat();
  if (floor !== OPS_FLOOR) setFloor(OPS_FLOOR, true);
  opsOpen = true;
  $('ops-floor').textContent = `Lantai ${OPS_FLOOR} · ${floorByLevel(OPS_FLOOR).name}`;
  fillOps(reports.get(OPS_FLOOR) || {});
  if (!reports.has(OPS_FLOOR)) loadReport(OPS_FLOOR);
  $('ops-panel').style.setProperty('--c', floorByLevel(OPS_FLOOR).color);
  $('ops-panel').hidden = false;
  $('ops-tag').setAttribute('aria-expanded', 'true');
  document.body.classList.add('ops-open');
  const c = stage?.office.byId.get(OPS.id);
  if (c) { c.wave(); stage.setRing(c, floorByLevel(OPS_FLOOR).color); }
  mark();
  $('ops-close').focus({ preventScroll: true });
}
function closeOps(restoreFocus = true) {
  if (!opsOpen) return;
  opsOpen = false;
  $('ops-panel').hidden = true;
  $('ops-tag').setAttribute('aria-expanded', 'false');
  document.body.classList.remove('ops-open');
  stage?.setRing(null);
  mark();
  if (restoreFocus) $('ops-tag').focus({ preventScroll: true });
}
if (OPS) {
  const tag = $('ops-tag');
  tag.querySelector('.n').textContent = OPS.name;
  tag.querySelector('small').textContent = OPS.role;
  tag.setAttribute('aria-label', `${OPS.name}: buka laporan Operations`);
  tag.addEventListener('click', openOps);
  $('ops-close').addEventListener('click', () => closeOps());
  const head = new THREE.Vector3();
  const body = new THREE.Vector3();
  // Tombol nama mengikuti kepala karakter (koordinat kanvas); data-body-x/y mencatat titik tubuh
  // dalam koordinat viewport sebagai sasaran klik kanvas.
  stage?.onFrame(() => {
    const c = stage.office.byId.get(OPS.id);
    if (!c) return;
    c.root.getWorldPosition(head);
    body.copy(head);
    head.y += 1.9;
    body.y += 0.9;
    const p = stage.project(head);
    const q = stage.project(body);
    const r = $('scene').getBoundingClientRect();
    tag.style.transform = `translate3d(${p.x.toFixed(1)}px, ${p.y.toFixed(1)}px, 0) translate(-50%, -100%)`;
    tag.dataset.bodyX = (r.left + q.x).toFixed(1);
    tag.dataset.bodyY = (r.top + q.y).toFixed(1);
    tag.classList.toggle('far', floor !== OPS_FLOOR);
  });
  if (!stage) tag.classList.add('static');
} else {
  $('ops-tag').hidden = true;
}

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (opsOpen) closeOps();
  else if (selectedId) closeChat();
});

// ---------- gerbang kode akses ----------
function showGate(message = '') {
  $('gate').hidden = false;
  $('gate-error').hidden = !message;
  $('gate-error').textContent = message;
  setTimeout(() => $('gate-input').focus(), 50);
}
$('gate-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const code = $('gate-input').value.trim();
  if (!code) return;
  try {
    const r = await fetch('/api/verify', { headers: { 'x-access-code': code } });
    if (!r.ok) return showGate('Kode akses salah atau server belum siap.');
    setCode(code);
    $('gate').hidden = true;
    $('gate-input').value = '';
    reports.clear();
    for (const f of FLOORS) loadReport(f.level);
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
  $('connection').textContent = cfg.offline ? 'Backend offline' : cfg.configured ? 'GPT-6 Luna' : 'GPT-6 Luna belum dikonfigurasi';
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
  const lift = /^lantai-(\d+)$/.exec(id);
  setFloor(lift && floorByLevel(Number(lift[1])) ? Number(lift[1]) : SALES_FLOOR);
  for (const f of FLOORS) if (f.level !== floor) loadReport(f.level);
  if (agentById(id)) selectAgent(id);
  else mark();
  updateRail();
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
})();
