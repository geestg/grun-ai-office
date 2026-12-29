import './style.css';
import { AGENTS, DIVISIONS, OFFICE, FLOORS, agentById } from '../shared/roster.js';
import { summarize, boardLines, opsBriefing } from './report.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode, getHistory } from './chat.js';

const $ = (id) => document.getElementById(id);
applyIcons(document);
$('office-name').textContent = OFFICE.name;

document.title = OFFICE.name;

// Laporan dibaca per ruang backend (data sama dengan sebelumnya): Sales & Marketing dan Operations.
// Di kantor satu ruang keduanya hanya area kerja; ruang dengan karakter adalah sudut Operations.
const ROOMS = FLOORS.map((f) => ({ id: f.room, name: f.name, color: f.color, board: f.character ? 'operations' : 'sales' }));
const OPS_FLOOR = FLOORS.find((f) => f.character);
const OPS = OPS_FLOOR ? { ...OPS_FLOOR.character, color: OPS_FLOOR.color, zoneName: 'Operations' } : null;
const OPS_ROOM = ROOMS.find((r) => r.board === 'operations');

let stage = null;
let tags = null;
let selectedId = null;
let open = ''; // panel di slot kanan: '' | 'chat' | 'ops'
const timers = new Map();

try {
  stage = createStage($('scene'), { ops: OPS });
  tags = createTags(stage, $('tags'), { buttons: OPS ? { [OPS.id]: $('ops-tag') } : {} });
} catch {
  $('scene').hidden = true;
  $('banner').hidden = false;
  $('banner').textContent = 'Tampilan 3D tidak tersedia. Pilih agen melalui Tim.';
}
document.body.dataset.view = 'office';

function setStatus(id, status) {
  const c = stage?.office.byId.get(id);
  if (!c) return;
  clearTimeout(timers.get(id));
  c.status = status;
  if (status === 'done') timers.set(id, setTimeout(() => { if (c.status === 'done') c.status = 'idle'; }, 5000));
}
const panel = createPanel({ onSelect: selectAgent, onClose: closeChat, onStatus: setStatus, onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'), isDemo: () => false });

const directory = $('more-menu');
function addGroup(name, agents) {
  const group = document.createElement('section');
  const heading = document.createElement('h2');
  heading.textContent = name;
  if (name) group.append(heading);
  for (const agent of agents) {
    const button = document.createElement('button');
    button.dataset.key = agent.id;
    button.textContent = agent.name;
    button.onclick = () => {
      setMenu(false);
      if (agent === OPS) openOps();
      else selectAgent(agent.id);
      returnFocus = $('chips-more');
    };
    group.append(button);
  }
  if (!name) group.className = 'individual-agents';
  directory.append(group);
}
const individualAgents = [];
for (const division of DIVISIONS) {
  const agents = AGENTS.filter(agent => agent.division === division.id);
  if (agents.length > 1) addGroup(division.name, agents);
  else individualAgents.push(...agents);
}
if (OPS) individualAgents.push(OPS);
addGroup('', individualAgents);
function mark() {
  $('home').setAttribute('aria-current', open ? 'false' : 'page');
  for (const button of directory.querySelectorAll('button')) {
    button.setAttribute('aria-pressed', String(button.dataset.key === (open === 'ops' ? OPS.id : selectedId)));
  }
}
$('home').onclick = () => closeSlot($('home'));
let returnFocus = $('input');
function setMenu(show) {
  $('more-menu').hidden = !show;
  $('chips-more').setAttribute('aria-expanded', String(show));
  if (show) $('more-menu').querySelector('button')?.focus({ preventScroll: true });
}
$('chips-more').addEventListener('click', () => setMenu($('more-menu').hidden));
addEventListener('pointerdown', (e) => { if (!e.target.closest('.more-wrap')) setMenu(false); });


// ---------- slot kanan: satu panel saja (chat atau briefing Operations) ----------
function setOpen(kind) {
  if (!open && kind) returnFocus = document.activeElement;
  open = kind;
  const host = kind === 'chat' ? $('panel') : $('dock');
  host.append($('composer'));
  $('dock').hidden = Boolean(kind);
  if (!kind) {
    $('input').placeholder = 'Tanya Koordinator…';
    $('input').dispatchEvent(new Event('input'));
  }
  document.body.dataset.panel = kind;
  document.body.classList.toggle('slot-open', Boolean(kind));
  $('panel').inert = kind !== 'chat';
  $('panel').setAttribute('aria-hidden', String(kind !== 'chat'));
  $('ops-panel').hidden = kind !== 'ops';
  $('ops-tag').setAttribute('aria-expanded', String(kind === 'ops'));
  if (kind !== 'chat' && selectedId) {
    if (stage) stage.office.byId.get(selectedId).selected = false;
    selectedId = null;
    panel.close();
    tags?.setSelected(null);
  }
  if (!kind) stage?.setRing(null);
  mark();
  if (kind !== 'chat') history.replaceState(null, '', location.pathname + location.search);
}
function closeSlot(focus) {
  if (!open) return;
  setOpen('');
  (focus || (returnFocus?.offsetWidth && returnFocus !== document.body ? returnFocus : $('input'))).focus({ preventScroll: true });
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

// ---------- ringkasan untuk papan 3D dan pintasan Operations ----------
const reports = new Map();
const reportRequests = new Map();
let needsOfficePin = false;

function renderReport(room, state) {
  const summary = state.report ? summarize(state.report) : null;
  stage?.office.setBoard(room.board, summary ? boardLines(summary) : [state.error || 'Memuat laporan…']);
  if (room === OPS_ROOM && open === 'ops') fillOps(state);
}

async function loadReport(room) {
  if (!$('gate').hidden || reportRequests.has(room.id)) return;
  const request = Symbol();
  reportRequests.set(room.id, request);
  let state;
  try {
    const headers = { 'x-access-code': getCode() };
    const response = await fetch(`/api/office/rooms/${encodeURIComponent(room.id)}/report`, { headers });
    if (reportRequests.get(room.id) !== request) return;
    if (response.status === 401 && needsOfficePin) {
      lockOffice('Masukkan PIN kantor yang benar.');
      return;
    }
    const payload = await response.json();
    state = response.ok && payload.room === room.id ? { report: payload } : { error: 'Laporan ruang tidak tersedia.' };
  } catch {
    state = { error: 'Backend tidak dapat dihubungi.' };
  }
  if (reportRequests.get(room.id) !== request) return;
  reportRequests.delete(room.id);
  if (state.report) reports.set(room.id, state);
  else reports.delete(room.id);
  renderReport(room, state);
}

// ---------- karakter Operations (sudut kanan) ----------
// Klik karakter, tag namanya, atau tab Operations membuka briefing.
function fillOps(state) {
  const b = state.report ? opsBriefing(state.report) : null;
  const report = state.report;
  $('ops-source').textContent = report?.synthetic && !/sintetis/i.test(b.source) ? 'Fixture sintetis · ' + b.source : b?.source || state.error || 'Memuat laporan…';
  $('ops-date').textContent = b?.businessDate || '—';
  $('ops-rules').hidden = !b;
  $('ops-rules').textContent = b ? (b.proposal ? `[USULAN] ${b.rules.replace(/^usulan[: ]*/i, '')}` : b.rules) : '';
  const list = $('ops-priority');
  list.replaceChildren();
  for (const p of b?.priorities || []) {
    const li = document.createElement('li');
    li.textContent = p.category || 'Kasus Operations';
    const id = document.createElement('small');
    id.textContent = p.id;
    li.append(id);
    list.append(li);
  }
  const details = $('ops-details');
  details.replaceChildren();
  if (!report) return;
  const d = report.derived || {};
  const sources = summarize(report).sources;
  const sections = [
    ['Ringkasan harian', [report.title, ...sources.map(x => x.title + ' · ' + (x.freshness || x.status))]],
    ['Guest Happiness dan insiden', (report.cases || []).map(x => [x.category, x.id, x.derived?.status].filter(Boolean).join(' · '))],
    ['Check-out dan follow-up', (report.checkouts || []).map(x => [x.case_id, x.departure, x.derived?.followup_status].filter(Boolean).join(' · '))],
    ['Kesiapan dan hari sibuk', [['Tamu menginap', d.readiness?.in_house], ['Kedatangan', d.readiness?.arrivals], ['Keberangkatan', d.readiness?.departures]].map(([label,value]) => label + ' · ' + (value ?? 'belum tersedia'))],
    ['Indikator Operations', Object.entries(d.indicators || {}).map(([key,x]) => key.replaceAll('_', ' ') + ' · ' + (x.value?.count ?? (typeof x.value === 'number' ? x.value : 'belum tersedia')) + ' · ' + x.status)],
    ['Kekosongan data dan keputusan', [...(d.gaps || []), ...(d.conflicts || []).map(x => typeof x === 'string' ? x : x.note || x.id || 'Konflik tercatat')]],
  ];
  for (const [title, lines] of sections) {
    const item = document.createElement('details');
    const heading = document.createElement('summary');
    heading.textContent = title;
    const body = document.createElement('p');
    body.textContent = lines.filter(Boolean).join('\n') || 'Data belum tersedia';
    item.append(heading, body);
    details.append(item);
  }

}
function openOps() {
  if (!OPS) return;
  setOpen('ops');

  fillOps(reports.get(OPS_ROOM.id) || {});
  if (!reports.has(OPS_ROOM.id)) loadReport(OPS_ROOM);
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
    selectAgent('coordinator');
    const input = $('input');
    const context = 'Ringkas prioritas Operations & Performance.';
    if (!input.value.includes(context)) {
      input.value = [context, input.value.trim()].filter(Boolean).join('\n\n');
      input.dispatchEvent(new Event('input'));
    }
    input.focus({ preventScroll: true });
  });
  if (!stage) { tag.textContent = OPS.name; tag.classList.add('static'); }
} else {
  $('ops-tag').hidden = true;
}

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (!$('more-menu').hidden) { setMenu(false); $('chips-more').focus(); return; }
  if (open === 'ops') closeSlot($('ops-tag'));
  else if (open === 'chat') closeSlot();
});

// ---------- gerbang PIN kantor ----------
function showGate(message = '') {
  $('gate').hidden = false;
  $('gate-error').hidden = !message;
  $('gate-error').textContent = message;
  setTimeout(() => $('gate-input').focus(), 50);
}
function lockOffice(message) {
  setCode('');
  reports.clear();
  reportRequests.clear();
  showGate(message);
  for (const room of ROOMS) renderReport(room, { error: 'Akses laporan memerlukan PIN kantor.' });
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
    reportRequests.clear();
    for (const room of ROOMS) loadReport(room);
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
  $('connection').textContent = cfg.offline ? 'Offline' : 'Terhubung';
  $('connection').dataset.online = String(!cfg.offline);
  if (cfg.offline) {
    $('banner').hidden = false;
    $('banner').textContent = 'Backend belum terhubung. Jalankan npm run dev atau npm start.';
  }
  needsOfficePin = cfg.needsCode;
  if (needsOfficePin) {
    let valid = false;
    if (getCode()) { try { valid = (await fetch('/api/verify', { headers: { 'x-access-code': getCode() } })).ok; } catch {} }
    if (!valid) lockOffice();
  }
  let id = '';
  try { id = decodeURIComponent(location.hash.slice(1)); } catch {}
  // Tautan lama #lantai-N dialihkan ke tampilan kantor biasa.
  if (/^lantai-\d+$/.test(id)) history.replaceState(null, '', location.pathname + location.search);
  setOpen('');
  for (const room of ROOMS) loadReport(room);
  if (agentById(id)) selectAgent(id);
  mark();
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
})();
