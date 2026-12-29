import './style.css';
import { AGENTS, DIVISIONS, OFFICE, FLOORS, agentById } from '../shared/roster.js';
import { summarize, boardLines, opsBriefing, opsDetails, dateLabel } from './report.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode, getHistory } from './chat.js';
import { LINKEDIN_ACCOUNTS, LINKEDIN_AGENT } from './linkedin.js';
import { SALES_AGENT, SALES_VIEW } from './sales.js';

const $ = (id) => document.getElementById(id);
applyIcons(document);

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
const panel = createPanel({
  onSelect: (id) => go(hashFor(id), $('input')),
  onView: (account) => go(hashFor(selectedId, account)),
  onClose: () => go(''),
  onStatus: setStatus,
  onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'),
  canLoad: () => $('gate').hidden,
});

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
      go(hashFor(agent.id), $('chips-more'));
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
$('home').onclick = () => go('', $('home'));
let returnFocus = null; // tombol atau kanvas yang membuka panel
function setMenu(show) {
  $('more-menu').hidden = !show;
  $('chips-more').setAttribute('aria-expanded', String(show));
  if (show) $('more-menu').querySelector('button')?.focus({ preventScroll: true });
}
$('chips-more').addEventListener('click', () => setMenu($('more-menu').hidden));
addEventListener('pointerdown', (e) => { if (!e.target.closest('.more-wrap')) setMenu(false); });


// ---------- slot kanan: satu panel saja (chat atau briefing Operations) ----------
function setOpen(kind) {
  if (kind !== 'chat' && selectedId) {
    if (stage) stage.office.byId.get(selectedId).selected = false;
    selectedId = null;
    panel.close();
    tags?.setSelected(null);
  }
  open = kind;
  const host = kind === 'chat' ? $('panel') : $('dock');
  if ($('composer').parentElement !== host) host.append($('composer'));
  $('dock').hidden = Boolean(kind);
  if (!kind) {
    $('input').placeholder = 'Tanya Koordinator…';
    $('input').dispatchEvent(new Event('input'));
  }
  document.body.dataset.panel = kind;
  $('panel').inert = kind !== 'chat';
  $('panel').setAttribute('aria-hidden', String(kind !== 'chat'));
  $('ops-panel').hidden = kind !== 'ops';
  $('ops-tag').setAttribute('aria-expanded', String(kind === 'ops'));
  if (!kind) stage?.setRing(null);
  mark();
  fitStage();
}
// Kanvas tetap satu ukuran; kamera menggeser ruang ke area yang tidak ditempati panel atau kolom pesan.
function fitStage() {
  if (!stage) return;
  const area = $('stage');
  const cover = open === 'chat' ? $('panel') : open === 'ops' ? $('ops-panel') : $('dock');
  if (open && !matchMedia('(max-width: 760px)').matches) stage.setInsets(area.offsetLeft + area.offsetWidth - cover.offsetLeft + 8, 0);
  else stage.setInsets(0, area.offsetTop + area.offsetHeight - cover.offsetTop + (open ? 8 : 16));
}
addEventListener('resize', fitStage);

// ---------- alamat: refresh, Back, dan masuk dengan PIN kembali ke konteks yang sama ----------
// '' kantor, '#<agen>' percakapan atau briefing, '#social-media/linkedin/<akun>' laporan LinkedIn,
// '#reporting-desk/sales-production' laporan Sales Production.
const hashFor = (id, account) => `#${id}${account ? (id === SALES_AGENT ? `/${account}` : `/linkedin/${account}`) : ''}`;
const setHash = (method, hash) => history[method](null, '', hash || location.pathname + location.search);
function go(hash, origin) {
  if (origin) returnFocus = origin;
  if (hash !== location.hash) setHash('pushState', hash);
  applyHash();
}
function applyHash() {
  let id = '';
  let view = '';
  let account = '';
  try { [id, view, account] = decodeURIComponent(location.hash.slice(1)).split('/'); } catch {}
  let hash = '';
  if (OPS && id === OPS.id) {
    hash = hashFor(id);
    showOps();
  } else if (agentById(id)) {
    if (id === SALES_AGENT) account = view === SALES_VIEW ? SALES_VIEW : '';
    else if (id !== LINKEDIN_AGENT || view !== 'linkedin') account = '';
    else if (!LINKEDIN_ACCOUNTS.some(([slug]) => slug === account)) account = LINKEDIN_ACCOUNTS[0][0];
    hash = hashFor(id, account);
    showAgent(id, account);
  } else showHome();
  if (location.hash !== hash) setHash('replaceState', hash); // tautan lama atau tidak dikenal
}
addEventListener('popstate', () => {
  setMenu(false);
  applyHash();
});

function showHome() {
  if (!open) return;
  setOpen('');
  if ($('gate').hidden) (returnFocus?.offsetWidth ? returnFocus : $('input')).focus({ preventScroll: true });
}

// ---------- chat Sales ----------
function showAgent(id, account) {
  const again = selectedId === id;
  if (selectedId && stage) stage.office.byId.get(selectedId).selected = false;
  tags?.setSelected(id);
  if (open !== 'chat') setOpen('chat');
  selectedId = id;
  panel.open(id, account);
  if ($('gate').hidden) panel.focus();
  const c = stage?.office.byId.get(id);
  if (c) {
    c.selected = true;
    if (!again) c.wave();
    stage.setRing(c, '#52796f');
  }
  mark();
}

stage?.onClick((id) => {
  if (id) go(hashFor(id), OPS && id === OPS.id ? $('ops-tag') : $('scene'));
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
  stage?.office.setBoard(room.board, summary ? boardLines(summary, room.name) : [room.name, state.error ? 'Laporan belum tersedia' : 'Memuat laporan…']);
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
    state = response.ok && payload.room === room.id ? { report: payload } : { error: payload.error || 'Laporan ruang tidak tersedia.' };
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
function detailRow({ label, value, id, note }) {
  const row = document.createElement('li');
  for (const [tag, content] of [['span', label], ['b', value], ['small', [id, note].filter(Boolean).join(' · ')]]) {
    if (!content) continue;
    const part = document.createElement(tag);
    part.textContent = content;
    row.append(part);
  }
  return row;
}
function fillOps({ report, error }) {
  const b = opsBriefing(report);
  $('ops-status').hidden = Boolean(b);
  $('ops-status').textContent = b ? '' : error || 'Memuat laporan…';
  $('ops-date').textContent = report?.business_date ? dateLabel(report.business_date) : '';
  $('ops-date').dateTime = report?.business_date || '';
  $('ops-source').hidden = !summarize(report)?.badges.includes('Sintetis');

  const priorities = b?.priorities || [];
  $('ops-priorities').hidden = !b;
  $('ops-none').hidden = Boolean(priorities.length);
  $('ops-none').textContent = b?.noPriorities || 'Belum ada prioritas pada laporan ini.';
  $('ops-priority').hidden = !priorities.length;
  $('ops-priority').replaceChildren(...priorities.map((p) => {
    const row = detailRow({ label: p.category || p.id, id: p.category && p.id, note: p.status });
    row.dataset.id = p.id;
    return row;
  }));
  $('ops-rules').hidden = !b?.proposal || !priorities.length;
  $('ops-rules').textContent = b?.proposal ? `[USULAN] Urutan prioritas ${b.rules.replace(/^usulan[: ]*/i, '')}.` : '';

  const details = opsDetails(report);
  const stale = details.find((section) => section.title === 'Sumber')?.rows.filter((row) => row.value).length;
  $('ops-more').hidden = !details.length;
  $('ops-more-label').textContent = stale ? `Rincian · ${stale} sumber tidak terkini` : 'Rincian';
  $('ops-details').replaceChildren(...details.map(({ title, rows }) => {
    const section = document.createElement('section');
    const heading = document.createElement('h3');
    heading.textContent = title;
    const list = document.createElement('ul');
    list.append(...rows.map(detailRow));
    section.append(heading, list);
    return section;
  }));
}
function showOps() {
  setOpen('ops');
  $('ops-more').open = false;
  fillOps(reports.get(OPS_ROOM.id) || {});
  if (!reports.has(OPS_ROOM.id)) loadReport(OPS_ROOM);
  const c = stage?.office.byId.get(OPS.id);
  if (c) { c.wave(); stage.setRing(c, OPS.color); }
  if ($('gate').hidden) $('ops-close').focus({ preventScroll: true });
}
if (OPS) {
  const tag = $('ops-tag');
  tag.setAttribute('aria-label', `${OPS.name}: buka briefing Operations`);
  tag.addEventListener('click', () => go(hashFor(OPS.id), tag));
  $('ops-close').addEventListener('click', () => go(''));
  $('ops-report').addEventListener('click', () => {
    go(hashFor('coordinator'));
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
  if (open) go('');
});

// ---------- gerbang PIN kantor ----------
function showGate(message = '') {
  $('gate').hidden = false;
  $('gate-error').hidden = !message;
  $('gate-error').textContent = message;
  $('gate-input').focus();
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
    panel.load();
    if (open === 'chat') panel.focus();
    else (open ? $('ops-close') : $('input')).focus({ preventScroll: true });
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
  if (cfg.offline) {
    $('banner').hidden = false;
    $('banner').textContent = 'Server kantor tidak dapat dihubungi. Muat ulang halaman untuk mencoba lagi.';
  }
  needsOfficePin = cfg.needsCode;
  if (needsOfficePin) {
    let valid = false;
    if (getCode()) { try { valid = (await fetch('/api/verify', { headers: { 'x-access-code': getCode() } })).ok; } catch {} }
    if (!valid) lockOffice();
  }
  setOpen('');
  for (const room of ROOMS) loadReport(room);
  applyHash();
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
})();
