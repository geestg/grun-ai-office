import './style.css';
import { AGENTS, DIVISIONS, OFFICE, FLOORS, agentById } from '../shared/roster.js';
import { summarize, boardLines, opsBriefing, opsDetails, dateLabel } from './report.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode } from './chat.js';
import { LINKEDIN_ACCOUNTS, LINKEDIN_AGENT } from './linkedin.js';
import { SALES_AGENT, SALES_VIEW } from './sales.js';
import { createBoard, createBriefing, BRIEFING_AGENT } from './briefing.js';
import { createArchive } from './conversations.js';
import { createNotifications } from './notifications.js';
import { createAsk } from './ask.js';
import { AGENT_VIEW, ARCHIVE_VIEW, clock, createDesk, PAGE, REPORT_VIEW, TOPIC_AGENT } from './desk.js';
import { createMorph, glide, movePill, slide, travel } from './motion.js';
import { forgetReports } from './reports.js';

const $ = (id) => document.getElementById(id);
applyIcons(document);

document.title = OFFICE.name;

// Laporan dibaca per ruang backend (data sama dengan sebelumnya): Sales & Marketing dan Operations.
// Di kantor satu ruang keduanya hanya area kerja; ruang dengan karakter adalah sudut Operations.
const ROOMS = FLOORS.map((f) => ({ id: f.room, name: f.name, color: f.color, board: f.character ? 'operations' : 'sales' }));
const OPS_FLOOR = FLOORS.find((f) => f.character);
const OPS = OPS_FLOOR ? { ...OPS_FLOOR.character, color: OPS_FLOOR.color } : null;
const OPS_ROOM = ROOMS.find((r) => r.board === 'operations');

let stage = null;
let tags = null;
let selectedId = ''; // agen yang laporannya terbuka, di panel atau di halaman Koordinator
let open = ''; // '' | 'report' | 'ops' di slot kanan, atau 'page' untuk halaman Koordinator
const timers = new Map();

try {
  stage = createStage($('scene'), { ops: OPS });
  tags = createTags(stage, $('tags'), { buttons: OPS ? { [OPS.id]: $('ops-tag') } : {}, onSelect: (id, from) => go(agentHash(id), from) });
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
  tags?.mark(id);
  if (status === 'done') timers.set(id, setTimeout(() => setStatus(id, 'idle'), 5000));
}
const pageHash = (...parts) => `#${[PAGE, ...parts].filter(Boolean).join('/')}`;
const agentHash = (id) => (id === BRIEFING_AGENT ? pageHash() : pageHash(AGENT_VIEW, id));
const needCode = () => lockOffice('Masukkan PIN kantor yang benar.');
const canLoad = () => $('gate').hidden;

// ---------- aktivitas agen di kantor: bubble sementara dari pekerjaan yang benar-benar terjadi ----------
const RESULT_MS = 8000;
const queue = [];
let telling = 0;
function tellNext() {
  telling = 0;
  const entry = queue.shift();
  if (!entry) return;
  tags?.say(entry.agent, `${entry.title.split(' · ')[0]} diperbarui ${clock(entry.created_at)} WITA`, { ms: RESULT_MS, action: 'Lihat hasil', onAction: () => go(pageHash(REPORT_VIEW, entry.id)) });
  telling = setTimeout(tellNext, RESULT_MS + 400); // satu per satu, supaya bubble tidak saling menutupi
}
function showActivity(id, state, task) {
  setStatus(id, state === 'WORKING' ? 'working' : state === 'COMPLETED' ? 'done' : 'idle');
  const from = task?.fromAgentId ? ` untuk ${agentById(task.fromAgentId)?.name}` : '';
  if (state === 'WORKING') tags?.say(id, id === BRIEFING_AGENT ? 'Membagi dan memeriksa tugas' : `Mengerjakan tugas${from}`, { ms: 0 });
  else if (state === 'COMPLETED') tags?.say(id, `Tugas${from} selesai${task?.partial ? ', data parsial' : ''}`, { ms: 5000 });
  else if (state === 'INPUT_REQUIRED') tags?.say(id, 'Menunggu keterangan manajer', { ms: 5000 });
  else if (state === 'FAILED') tags?.say(id, 'Tugas belum berhasil', { ms: 5000 });
  else if (state !== 'SUBMITTED') tags?.quiet(id);
}

const panel = createPanel({
  onView: (view) => go(hashFor(selectedId, view)),
  onClose: () => go(''),
  onNeedCode: needCode,
  canLoad,
  // Laporan dari briefing dibahas dengan versi yang sama.
  onAsk: (message, version) => { if (ask.busy) return; go(pageHash()); ask.open(); ask.submit(message, { alone: true, briefing: version }); },
});
const desk = createDesk({
  canLoad,
  // Laporan yang dibuka di tempat tercatat di alamat tanpa menambah riwayat Back.
  onAddress: (view, id) => { setHash('replaceState', pageHash(view, id)); selectedId = BRIEFING_AGENT; mark(); },
  onNeedCode: needCode,
  onSeen: (id) => notifications.known(id),
  onAsk: (entry, from) => ask.about(entry, from),
  onNews: (entries) => { queue.push(...entries); if (!telling) telling = setTimeout(tellNext, 1200); },
  // Laporan dengan pilihan sendiri tetap tersedia dari agennya.
  viewsOf: (id) => (id === LINKEDIN_AGENT ? LINKEDIN_ACCOUNTS.map(([slug, name]) => ({ label: `LinkedIn ${name}`, hash: hashFor(id, slug) }))
    : id === SALES_AGENT ? [{ label: 'Buka Sales Production', hash: hashFor(id, SALES_VIEW) }] : []),
});
const board = createBoard({
  hold: desk.hold,
  reader: desk.reader,
  welcome: desk.welcome,
  onNeedCode: needCode,
  onUpdate: (refresh) => briefing.load(refresh),
  onLink: (item, version) => {
    if (item.topic === 'penjualan' || item.topic === 'sosial') go(`#${item.link}/${version.id}`);
    else if (item.topic === 'tamu') go(hashFor(OPS.id));
    else go(pageHash(AGENT_VIEW, TOPIC_AGENT[item.topic]));
  },
});
const ask = createAsk({
  archive: createArchive(),
  version: () => briefing.latest?.id,
  onOpenReport: (id) => { if (narrow.matches) ask.close(); go(pageHash(REPORT_VIEW, id)); },
  onOpenBoard: (id) => { if (narrow.matches) ask.close(); go(pageHash(REPORT_VIEW, id)); },
  onReport: (report) => { notifications.known(`laporan:${report.id}`); desk.load(); },
  onActivity: showActivity,
  onNeedCode: needCode,
  // Kolom laporan tetap selebar semula dan hanya bergeser, jadi teks yang dibaca tidak tersusun ulang.
  onToggle: (shown) => {
    glide([$('desk-main'), $('reader')], () => document.body.classList.toggle('asking', shown));
    desk.cover();
    $('ask-open').setAttribute('aria-expanded', String(shown));
  },
});
const narrow = matchMedia('(max-width: 900px)');
$('ask-open').addEventListener('click', () => (ask.shown ? ask.close() : ask.open($('ask-open'))));
const notifications = createNotifications({
  isReady: canLoad,
  onOpen: (link) => go(`#${link}`),
  onNeedCode: needCode,
});
const briefing = createBriefing({
  isReady: canLoad,
  isReading: () => open === 'page',
  openBoard: () => go(pageHash()),
  onBoard: (b) => {
    stage?.office.setBoard('sales', ['Morning Board', dateLabel(b.date), ...(b.synthetic ? ['Simulasi'] : []), b.headline]);
    board.show(b);
    desk.load();
    notifications.load();
  },
  // Koordinator terlihat bekerja selama sumber dibaca.
  onPreparing: (busy) => {
    if (ask.busy) return;
    setStatus(BRIEFING_AGENT, busy ? 'working' : 'idle');
    if (busy) tags?.say(BRIEFING_AGENT, 'Memeriksa sumber data', { ms: 0 }); else tags?.quiet(BRIEFING_AGENT);
  },
  // Peringatan lain, misalnya 3D yang tidak tersedia, tidak ditutup oleh briefing yang berhasil.
  onTrouble: (message) => {
    if (message) board.trouble(message);
    if (!message && !$('banner').textContent.startsWith('Briefing')) return;
    $('banner').hidden = !message;
    $('banner').textContent = message;
  },
  onNeedCode: needCode,
});

const directory = $('more-agents');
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
      go(OPS && agent.id === OPS.id ? hashFor(agent.id) : agentHash(agent.id), $('chips-more'));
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
  const tabs = [$('home'), $('room')];
  const before = tabs.find((tab) => tab.getAttribute('aria-current') === 'page');
  $('home').setAttribute('aria-current', open ? 'false' : 'page');
  $('room').setAttribute('aria-current', open === 'page' ? 'page' : 'false');
  movePill($('nav-pill'), before, tabs.find((tab) => tab.getAttribute('aria-current') === 'page'));
  for (const button of directory.querySelectorAll('button')) {
    button.setAttribute('aria-pressed', String(button.dataset.key === (open === 'ops' ? OPS.id : selectedId)));
  }
}
$('home').onclick = () => go('', $('home'));
$('room').onclick = () => go(pageHash(), $('room'));
let returnFocus = null; // tombol atau kanvas yang membuka panel
const menu = createMorph($('more-menu'));
function setMenu(show) {
  if (show === menu.shown) return;
  $('chips-more').setAttribute('aria-expanded', String(show));
  if (!show) { menu.close($('chips-more')); return; }
  menu.open($('chips-more'));
  directory.querySelector('button')?.focus({ preventScroll: true });
}
$('chips-more').addEventListener('click', () => setMenu(!menu.shown));
addEventListener('pointerdown', (e) => { if (!e.target.closest('.more-wrap')) setMenu(false); });


// ---------- slot kanan: satu panel saja (laporan atau briefing Operations) ----------
function setOpen(kind) {
  if (kind !== 'report') panel.close();
  if (kind !== 'page') { selectedId = ''; ask.close(true); desk.reader.close({ silent: true, instant: true }); }
  const [from, to] = [open, kind];
  open = kind;
  cross(from, to);
  document.body.dataset.panel = kind;
  $('panel').inert = kind !== 'report';
  $('panel').setAttribute('aria-hidden', String(kind !== 'report'));
  slide($('panel'), kind === 'report');
  slide($('ops-panel'), kind === 'ops');
  $('ops-tag').setAttribute('aria-expanded', String(kind === 'ops'));
  if (!kind) stage?.setRing(null);
  mark();
  fitStage();
}
// Dari kantor ke halaman Koordinator kamera masuk ke mejanya; kembali dari titik yang sama. Kantor tetap digambar
// selama perpindahan, dan berhenti digambar setelah tertutup halaman.
let started = false;
function cross(from, to) {
  const page = $('workspace');
  const settle = () => { page.hidden = open !== 'page'; page.inert = false; document.body.classList.remove('crossing'); stage?.setDrawn(open !== 'page'); };
  if ((from === 'page') === (to === 'page') || !stage || !started) { settle(); return; }
  const desk = document.querySelector(`.tag[data-agent="${BRIEFING_AGENT}"]`);
  const frame = $('stage').getBoundingClientRect();
  const known = !$('stage').style.transform && desk?.dataset.bodyX;
  page.hidden = false;
  page.inert = to !== 'page';
  document.body.classList.add('crossing');
  stage.setDrawn(true);
  travel($('stage'), page, { to: to === 'page' ? 'page' : 'office', at: known && { x: desk.dataset.bodyX - frame.left, y: desk.dataset.bodyY - frame.top }, done: settle });
}
// Kanvas tetap satu ukuran; kamera menggeser ruang ke area yang tidak ditempati panel.
function fitStage() {
  if (!stage || open === 'page') return;
  const area = $('stage');
  const cover = { report: $('panel'), ops: $('ops-panel') }[open];
  if (!cover) stage.setInsets(0, 0);
  else if (!matchMedia('(max-width: 760px)').matches) stage.setInsets(area.offsetLeft + area.offsetWidth - cover.offsetLeft + 8, 0);
  else stage.setInsets(0, area.offsetTop + area.offsetHeight - cover.offsetTop + 8);
}
addEventListener('resize', fitStage);

// ---------- alamat: refresh, Back, dan masuk dengan PIN kembali ke konteks yang sama ----------
// '' kantor, '#ruang-koordinator' halaman Koordinator, '.../agen' dan '.../arsip' membuka bagiannya di tempat,
// '.../laporan/<id>' membuka satu laporan, '.../agen/<agen>' hasil satu agen, '#social-media/linkedin/<akun>' laporan LinkedIn,
// '#reporting-desk/sales-production' laporan Sales Production, '#operations-desk' briefing Operations.
// Laporan yang dibuka dari briefing membawa versinya di akhir alamat.
const VERSION = /^\d{4}-\d{2}-\d{2}\.\d+$/;
const REPORT_ID = /^(?:[0-9a-f-]{36}|\d{4}-\d{2}-\d{2}\.\d+(?:\.[a-z-]+)?)$/;
const hashFor = (id, view) => `#${id}${view ? (id === LINKEDIN_AGENT ? `/linkedin/${view}` : `/${view}`) : ''}`;
const setHash = (method, hash) => history[method](null, '', hash || location.pathname + location.search);
function go(hash, from) {
  if (from) returnFocus = from;
  if (hash !== location.hash) setHash('pushState', hash);
  applyHash();
}
function applyHash() {
  let id = '';
  let view = '';
  let rest = [];
  try { [id, view, ...rest] = decodeURIComponent(location.hash.slice(1)).split('/'); } catch {}
  const versioned = (name, version) => [name, VERSION.test(version || '') && version].filter(Boolean).join('/');
  // Alamat lama Morning Board membuka versi itu sebagai laporan; tanpa versi, papannya selalu tampil di halaman.
  const page = (name, value) => (name === 'morning-board' && VERSION.test(value || '') ? [REPORT_VIEW, value]
    : name === REPORT_VIEW && REPORT_ID.test(value || '') ? [name, value]
      : name === AGENT_VIEW ? [name, agentById(value) && value !== BRIEFING_AGENT ? value : '']
        : name === ARCHIVE_VIEW ? [name] : []);
  let hash = '';
  if (OPS && id === OPS.id) {
    hash = hashFor(id);
    showOps();
  } else if (id === LINKEDIN_AGENT && view === 'linkedin') {
    const known = LINKEDIN_ACCOUNTS.some(([slug]) => slug === rest[0]);
    const account = known ? versioned(rest[0], rest[1]) : panel.first(id);
    hash = hashFor(id, account);
    showReport(id, account);
  } else if (id === SALES_AGENT && view === SALES_VIEW) {
    hash = hashFor(id, versioned(view, rest[0]));
    showReport(id, versioned(view, rest[0]));
  } else if (id === PAGE || agentById(id)) {
    // Alamat percakapan agen dari kantor sebelumnya membuka hasil kerjanya.
    const known = id === PAGE || id === BRIEFING_AGENT ? page(view, rest[0]) : page(AGENT_VIEW, id);
    hash = pageHash(...known);
    showPage(...known);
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
  if ($('gate').hidden) (returnFocus?.offsetWidth ? returnFocus : $('home')).focus({ preventScroll: true });
}

// ---------- halaman Koordinator ----------
function showPage(view, id) {
  if (open !== 'page') { setOpen('page'); notifications.clear(); } // temuannya tampil di dashboard dan tetap ada di lonceng
  selectedId = view === AGENT_VIEW && id ? id : BRIEFING_AGENT;
  briefing.hideBubble();
  // Tombol halaman yang baru dipakai tetap memegang fokus.
  if ($('gate').hidden && !ask.shown && !$('workspace').contains(document.activeElement)) $('workspace').focus({ preventScroll: true });
  desk.show(view, id);
  mark();
}

// ---------- laporan di samping kantor ----------
function showReport(id, view) {
  const again = open === 'report' && selectedId === id;
  if (open !== 'report') setOpen('report');
  selectedId = id;
  panel.open(id, view);
  if (!again && $('gate').hidden) panel.focus();
  const c = stage?.office.byId.get(id);
  if (c) {
    if (!again) c.wave();
    stage.setRing(c, '#52796f');
  }
  mark();
}

// Klik karakter: agennya melambai dan menyebut hasil terakhirnya. Laporannya dibuka bila manajer memilihnya.
let ring = 0;
function greet(id) {
  const c = stage.office.byId.get(id);
  const { entry, reason } = desk.latestOf(id);
  c.wave();
  stage.setRing(c, '#52796f');
  clearTimeout(ring);
  ring = setTimeout(() => { if (!open) stage.setRing(null); }, RESULT_MS);
  if (id === BRIEFING_AGENT) tags.say(id, briefing.latest ? `Morning Board ${dateLabel(briefing.latest.date)}` : 'Morning Board belum tersedia', { ms: RESULT_MS, action: 'Buka laporan', onAction: () => go(agentHash(id)) });
  else if (entry) tags.say(id, `${entry.title.split(' · ')[0]}, terbit ${clock(entry.created_at)} WITA`, { ms: RESULT_MS, action: 'Lihat hasil', onAction: () => go(pageHash(AGENT_VIEW, id)) });
  else tags.say(id, reason.split('. ')[0].replace(/\.$/, '') || 'Belum ada hasil', { ms: RESULT_MS, action: 'Lihat agen', onAction: () => go(pageHash(AGENT_VIEW, id)) });
}

stage?.onClick((id) => {
  if (OPS && id === OPS.id) go(hashFor(id), $('ops-tag'));
  else if (id) greet(id);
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
    go(pageHash());
    ask.prepare('Ringkas prioritas Operations & Performance.');
  });
  if (!stage) { tag.textContent = OPS.name; tag.classList.add('static'); }
} else {
  $('ops-tag').hidden = true;
}

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (menu.shown) { setMenu(false); $('chips-more').focus(); return; }
  if (notifications.open) { notifications.close(); $('notice-button').focus(); return; }
  if (ask.shown) { ask.close(); return; }
  if (desk.reader.shown) { desk.reader.back(); return; }
  if (open && open !== 'page') go(''); // dashboard ditutup lewat navigasi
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
  board.reset();
  desk.reset();
  ask.close();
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
    desk.load();
    notifications.load();
    ({ report: $('panel'), page: $('workspace'), ops: $('ops-close') }[open] || $('home')).focus({ preventScroll: true });
    briefing.start();
  } catch {
    showGate('Backend tidak dapat dihubungi.');
  }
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
  started = true;
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
  desk.load();
  notifications.load();
  setTimeout(briefing.start, 700); // sesudah layar pemuatan memudar
})();
