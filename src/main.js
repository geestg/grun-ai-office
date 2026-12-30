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
import { createBriefing, BRIEFING_AGENT, BOARD_VIEW } from './briefing.js';
import { createArchive } from './conversations.js';
import { createNotifications } from './notifications.js';
import { createWorkspace, PAGE } from './workspace.js';
import { forgetReports, REPORT_VIEW } from './reports.js';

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
let open = ''; // '' | 'chat' | 'ops' di slot kanan, atau 'page' untuk halaman Koordinator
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
const archive = createArchive();
const pageHash = (view) => `#${PAGE}${view ? `/${view}` : ''}`;
const panel = createPanel({
  archive,
  onSelect: (id) => go(hashFor(id), $('input')),
  onView: (account) => go(open === 'page' ? pageHash(account) : hashFor(selectedId, account)),
  onReport: (report) => notifications.known(`laporan:${report.id}`),
  onOpenReport: (id) => go(pageHash(`${REPORT_VIEW}/${id}`)),
  onTalk: (id) => { if (id === BRIEFING_AGENT) workspace.history(); },
  onClose: () => go(''),
  onStatus: setStatus,
  onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'),
  canLoad: () => $('gate').hidden,
  // Rincian dibuka pada versi yang sama; panel tanpa salinan tersimpan dibuka seperti biasa.
  onLink: (item, version) => {
    const versioned = item.topic === 'penjualan' || item.topic === 'sosial';
    go(`#${item.link}${versioned ? `/${version.id}` : ''}`);
    // Paritas Tarif belum punya panel: siapkan permintaan untuk snapshot yang sama, tanpa menimpa draf.
    if (item.topic === 'yielding' && !$('input').value) {
      $('input').value = `/harga-tampil Uluwatu ${item.period_start}`;
      $('input').dispatchEvent(new Event('input'));
    }
  },
  onBriefing: (refresh) => briefing.load(refresh),
});
const workspace = createWorkspace({
  go: (hash) => go(hash),
  archive,
  conversation: panel.conversation,
  ask: (text) => { go(pageHash()); panel.submit(text); },
  canLoad: () => $('gate').hidden,
  onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'),
  onSeen: (id) => notifications.known(id),
});
const notifications = createNotifications({
  isReady: () => $('gate').hidden,
  onOpen: (link) => go(`#${link}`),
  onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'),
});
const briefing = createBriefing({
  isReady: () => $('gate').hidden,
  addMessage: panel.addMessage,
  // Dibuka otomatis hanya saat kantor sedang diam: tanpa panel, menu, atau draf.
  isIdle: () => !open && $('gate').hidden && $('more-menu').hidden && !$('input').value,
  isReading: () => ['chat', 'page'].includes(open) && panel.isReading(BRIEFING_AGENT),
  openChat: ({ quiet }) => go(open === 'page' ? pageHash() : hashFor(BRIEFING_AGENT), undefined, quiet),
  onBoard: (b) => {
    stage?.office.setBoard('sales', ['Morning Board', dateLabel(b.date), ...(b.synthetic ? ['Simulasi'] : []), b.headline]);
    notifications.load();
  },
  // Koordinator terlihat bekerja selama sumber dibaca.
  onPreparing: (busy) => { if (busy || stage?.office.byId.get(BRIEFING_AGENT)?.status === 'working') setStatus(BRIEFING_AGENT, busy ? 'working' : 'idle'); },
  // Peringatan lain, misalnya 3D yang tidak tersedia, tidak ditutup oleh briefing yang berhasil.
  onTrouble: (message) => {
    if (!message && !$('banner').textContent.startsWith('Briefing')) return;
    $('banner').hidden = !message;
    $('banner').textContent = message;
  },
  onNeedCode: () => lockOffice('Masukkan PIN kantor yang benar.'),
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
  $('room').setAttribute('aria-current', open === 'page' ? 'page' : 'false');
  for (const button of directory.querySelectorAll('button')) {
    button.setAttribute('aria-pressed', String(button.dataset.key === (open === 'ops' ? OPS.id : selectedId)));
  }
}
$('home').onclick = () => go('', $('home'));
$('room').onclick = () => go(pageHash(), $('room'));
$('btn-expand').onclick = () => go(pageHash(panel.view));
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
  if (kind !== 'chat' && kind !== 'page' && selectedId) {
    if (stage) stage.office.byId.get(selectedId).selected = false;
    selectedId = null;
    panel.close();
    tags?.setSelected(null);
  }
  open = kind;
  const host = { chat: $('panel'), page: $('ws-main') }[kind] || $('dock');
  // Satu percakapan untuk panel dan halaman: elemennya dipindah, bukan digandakan.
  const reader = kind === 'page' ? $('ws-main') : $('panel');
  if ($('thread').parentElement !== reader) reader.append($('board'), $('thread'));
  if ($('composer').parentElement !== host || host.lastElementChild !== $('composer')) host.append($('composer'));
  $('workspace').hidden = kind !== 'page';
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
  if (!stage || open === 'page') return;
  const area = $('stage');
  const cover = open === 'chat' ? $('panel') : open === 'ops' ? $('ops-panel') : $('dock');
  if (open && !matchMedia('(max-width: 760px)').matches) stage.setInsets(area.offsetLeft + area.offsetWidth - cover.offsetLeft + 8, 0);
  else stage.setInsets(0, area.offsetTop + area.offsetHeight - cover.offsetTop + (open ? 8 : 16));
}
addEventListener('resize', fitStage);

// ---------- alamat: refresh, Back, dan masuk dengan PIN kembali ke konteks yang sama ----------
// '' kantor, '#<agen>' percakapan atau briefing, '#social-media/linkedin/<akun>' laporan LinkedIn,
// '#reporting-desk/sales-production' laporan Sales Production, '#coordinator/morning-board' rincian briefing.
// Laporan yang dibuka dari briefing membawa versinya di akhir alamat.
const hashFor = (id, view) => `#${id}${view ? (id === LINKEDIN_AGENT ? `/linkedin/${view}` : `/${view}`) : ''}`;
const setHash = (method, hash) => history[method](null, '', hash || location.pathname + location.search);
function go(hash, origin, quiet = false) {
  if (origin) returnFocus = origin;
  if (hash !== location.hash) setHash('pushState', hash);
  applyHash(quiet);
}
function applyHash(quiet = false) {
  let id = '';
  let view = '';
  let rest = [];
  let account = '';
  try { [id, view, ...rest] = decodeURIComponent(location.hash.slice(1)).split('/'); } catch {}
  const versioned = (name, version) => [name, /^\d{4}-\d{2}-\d{2}\.\d+$/.test(version || '') && version].filter(Boolean).join('/');
  let hash = '';
  if (OPS && id === OPS.id) {
    hash = hashFor(id);
    showOps();
  } else if (id === PAGE) {
    const known = view === REPORT_VIEW ? [view, /^[0-9a-f-]{36}$/.test(rest[0] || '') && rest[0]].filter(Boolean).join('/') : view === BOARD_VIEW ? versioned(view, rest[0]) : '';
    hash = pageHash(known);
    showPage(known, quiet);
  } else if (agentById(id)) {
    if (id === LINKEDIN_AGENT && view === 'linkedin') {
      const known = LINKEDIN_ACCOUNTS.some(([slug]) => slug === rest[0]);
      account = known ? versioned(rest[0], rest[1]) : LINKEDIN_ACCOUNTS[0][0];
    } else if ((id === SALES_AGENT && view === SALES_VIEW) || (id === BRIEFING_AGENT && view === BOARD_VIEW)) account = versioned(view, rest[0]);
    hash = hashFor(id, account);
    showAgent(id, account, quiet);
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

// ---------- halaman Koordinator ----------
function showPage(known, quiet) {
  const [view, id] = known.split('/');
  const moved = open !== 'page';
  if (selectedId && stage) stage.office.byId.get(selectedId).selected = false;
  if (moved) setOpen('page');
  selectedId = BRIEFING_AGENT;
  panel.open(BRIEFING_AGENT, view === BOARD_VIEW ? known : '');
  if (moved) panel.moved();
  workspace.show(view, id);
  briefing.hideBubble();
  if (!quiet && $('gate').hidden) { if (view === REPORT_VIEW) $('ws-main').focus({ preventScroll: true }); else panel.focus(); }
  mark();
}

// ---------- chat Sales ----------
function showAgent(id, account, quiet) {
  const focused = document.activeElement;
  const again = selectedId === id;
  if (selectedId && stage) stage.office.byId.get(selectedId).selected = false;
  tags?.setSelected(id);
  const back = open === 'page';
  if (open !== 'chat') setOpen('chat');
  selectedId = id;
  panel.open(id, account);
  if (back) panel.moved();
  // Dibuka oleh briefing: fokus tetap di tempat manager bekerja.
  if (quiet) { if (focused === $('input')) focused.focus({ preventScroll: true }); } else if ($('gate').hidden) panel.focus();
  if (id === BRIEFING_AGENT) briefing.hideBubble();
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
  // Papan sales menampilkan briefing begitu tersedia.
  if (room.board !== 'sales' || !briefing.latest) stage?.office.setBoard(room.board, summary ? boardLines(summary, room.name) : [room.name, state.error ? 'Laporan belum tersedia' : 'Memuat laporan…']);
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
  if (notifications.open) { notifications.close(); $('notice-button').focus(); return; }
  if (open && open !== 'page') go(''); // halaman penuh ditutup lewat navigasi, supaya Escape saat menulis tidak mengeluarkan manajer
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
  briefing.reset();
  notifications.reset();
  forgetReports();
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
    workspace.load();
    notifications.load();
    if (open === 'chat' || open === 'page') panel.focus();
    else (open ? $('ops-close') : $('input')).focus({ preventScroll: true });
    briefing.start();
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
  notifications.load();
  setTimeout(briefing.start, 700); // sesudah layar pemuatan memudar
})();
