import './style.css';
import { AGENTS, DIVISIONS, OFFICE, FLOORS, agentById } from '../shared/roster.js';
import { dateLabel } from './report.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { applyIcons } from './icons.js';
import { fetchConfig, getCode, setCode } from './chat.js';
import { createBoard, createBriefing, BRIEFING_AGENT } from './briefing.js';
import { createArchive } from './conversations.js';
import { createNotifications } from './notifications.js';
import { createAsk } from './ask.js';
import { clock, createDesk } from './desk.js';
import { AGENT_VIEW, FUNCTION_VIEW, REPORT_VIEW, functionById, functionOfKind, pageHash, readHash } from './functions.js';
import { createMorph, glide, movePill, travel } from './motion.js';
import { forgetReports } from './reports.js';

// Dua tempat saja. Kantor menampilkan siapa yang sedang bekerja. Koordinator memuat semua percakapan, laporan, analisis,
// unduhan, dan arsip. Kantor tidak punya panel, formulir, atau percakapan, dan alamat apa pun selain '' membuka
// Koordinator (functions.js). test/architecture.test.js menjaga aturan ini.
const $ = (id) => document.getElementById(id);
applyIcons(document);

document.title = OFFICE.name;

const OPS_FLOOR = FLOORS.find((f) => f.character);
const OPS = OPS_FLOOR ? { ...OPS_FLOOR.character, color: OPS_FLOOR.color } : null;
const RING = '#52796f';

let stage = null;
let tags = null;
let selectedId = ''; // agen yang hasilnya sedang dibuka di Koordinator
let open = ''; // '' untuk Kantor, 'page' untuk halaman Koordinator
let approach = BRIEFING_AGENT; // karakter yang didekati kamera saat berpindah ke Koordinator
const timers = new Map();

try {
  stage = createStage($('scene'), { ops: OPS });
  tags = createTags(stage, $('tags'), { onSelect: (id, from) => visitAgent(id, from) });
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
  tags?.say(entry.agent, entry.text, { ms: RESULT_MS, action: 'Lihat hasil', onAction: () => { approach = entry.agent; go(entry.hash); } });
  telling = setTimeout(tellNext, RESULT_MS + 400); // satu per satu, supaya bubble tidak saling menutupi
}
function tell(...entries) {
  queue.push(...entries);
  if (!telling) telling = setTimeout(tellNext, 1200);
}
function showActivity(id, state, task) {
  setStatus(id, state === 'WORKING' ? 'working' : state === 'COMPLETED' ? 'done' : 'idle');
  const from = task?.fromAgentId ? ` untuk ${agentById(task.fromAgentId)?.name}` : '';
  if (state === 'WORKING') tags?.say(id, id === BRIEFING_AGENT ? 'Membagi tugas' : `Mengerjakan tugas${from}`, { ms: 0 });
  else if (state === 'COMPLETED') tags?.say(id, `Tugas${from} selesai${task?.partial ? ', data parsial' : ''}`, { ms: 5000 });
  else if (state === 'INPUT_REQUIRED') tags?.say(id, 'Menunggu keterangan manajer', { ms: 5000 });
  else if (state === 'FAILED') tags?.say(id, 'Tugas gagal', { ms: 5000 });
  else if (state !== 'SUBMITTED') tags?.quiet(id);
}
// Tahap yang sedang berjalan pada satu tugas, dikirim backend saat tahap itu dimulai.
const PHASES = { mengambil: 'Mengambil data', memvalidasi: 'Memvalidasi data', menganalisis: 'Menganalisis hasil', menyusun: 'Menyusun laporan' };
function showPhase({ agentId, phase }) {
  if (phase === 'gagal') tags?.say(agentId, 'Pekerjaan gagal', { ms: 5000 });
  if (PHASES[phase]) tags?.say(agentId, PHASES[phase], { ms: 0 });
}

const desk = createDesk({
  canLoad,
  // Yang dibuka di tempat tercatat di alamat tanpa menambah riwayat Back.
  onAddress: (...address) => { setHash('replaceState', pageHash(...address)); selectedId = agentOf(address[0], address[1]); mark(); },
  onNeedCode: needCode,
  onSeen: (id) => notifications.known(id),
  onAsk: (entry, from) => ask.about(entry, from),
  onNews: (entries) => tell(...entries.map((entry) => ({ agent: entry.agent, text: `${functionOfKind(entry.kind)?.name || entry.title.split(' · ')[0]} diperbarui ${clock(entry.created_at)} WITA`, hash: pageHash(REPORT_VIEW, entry.id) }))),
});
const board = createBoard({
  hold: desk.hold,
  reader: desk.reader,
  welcome: desk.welcome,
  onNeedCode: needCode,
  onUpdate: (refresh) => briefing.load(refresh),
  // Rincian temuan dari briefing memakai versi briefing yang sama.
  onLink: ({ topic }, { id }) => go({
    penjualan: pageHash(FUNCTION_VIEW, 'sales-pick-up', `versi=${id}`),
    langsung: pageHash(FUNCTION_VIEW, 'sales-pick-up'),
    b2b: pageHash(FUNCTION_VIEW, 'b2b-mail'),
    yielding: pageHash(FUNCTION_VIEW, 'pricing-yielding'),
    sosial: pageHash(FUNCTION_VIEW, 'social-media'),
    tamu: pageHash(FUNCTION_VIEW, 'operations'),
  }[topic] || pageHash()),
});
const ask = createAsk({
  archive: createArchive(),
  version: () => briefing.latest?.id,
  onOpenReport: (id) => { if (narrow.matches) ask.close(); go(pageHash(REPORT_VIEW, id)); },
  onOpenBoard: (id) => { if (narrow.matches) ask.close(); go(pageHash(REPORT_VIEW, id)); },
  onReport: (report) => { notifications.known(`laporan:${report.id}`); desk.load(); },
  onActivity: showActivity,
  onPhase: showPhase,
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
  onBoard: (b) => {
    board.show(b);
    desk.load();
    notifications.load();
  },
  // Di Koordinator papannya sudah tampil; di Kantor versi barunya cukup dikabarkan sebentar.
  onIssue: (b) => { if (open !== 'page') tell({ agent: BRIEFING_AGENT, text: `Morning Board ${b.synthetic ? 'contoh ' : ''}${dateLabel(b.date)} terbit`, hash: pageHash() }); },
  // Koordinator terlihat bekerja selama sumber dibaca.
  onPreparing: (busy) => {
    if (ask.busy) return;
    setStatus(BRIEFING_AGENT, busy ? 'working' : 'idle');
    if (busy) tags?.say(BRIEFING_AGENT, 'Mengambil data', { ms: 0 }); else tags?.quiet(BRIEFING_AGENT);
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
      visitAgent(agent.id, $('chips-more'));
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
    button.setAttribute('aria-pressed', String(button.dataset.key === selectedId));
  }
}
$('home').onclick = () => go('', $('home'));
$('room').onclick = () => { approach = BRIEFING_AGENT; go(pageHash(), $('room')); };
let returnFocus = null; // tombol yang membawa manajer ke Koordinator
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

// ---------- Kantor dan Koordinator ----------
function setOpen(kind) {
  if (kind !== 'page') { selectedId = ''; ask.close(true); desk.reader.close({ silent: true, instant: true }); }
  const [from, to] = [open, kind];
  open = kind;
  cross(from, to);
  document.body.dataset.panel = kind;
  if (!kind) stage?.setRing(null);
  mark();
}
// Dari kantor ke Koordinator kamera masuk ke meja agen yang dipilih; kembali dari titik yang sama. Kantor tetap
// digambar selama perpindahan, dan berhenti digambar setelah tertutup halaman.
let started = false;
function cross(from, to) {
  const page = $('workspace');
  const settle = () => { page.hidden = open !== 'page'; page.inert = false; document.body.classList.remove('crossing'); stage?.setDrawn(open !== 'page'); };
  if (from === to || !stage || !started) { settle(); return; }
  const near = document.querySelector(`.tag[data-agent="${approach}"]`);
  const frame = $('stage').getBoundingClientRect();
  const known = !$('stage').style.transform && near?.dataset.bodyX;
  page.hidden = false;
  page.inert = to !== 'page';
  document.body.classList.add('crossing');
  stage.setDrawn(true);
  travel($('stage'), page, { to: to === 'page' ? 'page' : 'office', at: known && { x: near.dataset.bodyX - frame.left, y: near.dataset.bodyY - frame.top }, done: settle });
}

// ---------- alamat: refresh, Back, dan masuk dengan PIN kembali ke konteks yang sama ----------
// '' Kantor; '#ruang-koordinator' Koordinator, lalu '/fungsi/<fungsi>?<filter>', '/agen/<agen>', '/laporan/<id>', atau
// '/arsip'. Alamat lama diterjemahkan readHash.
const setHash = (method, hash) => history[method](null, '', hash || location.pathname + location.search);
const agentOf = (view, id) => (view === AGENT_VIEW && id ? id : view === FUNCTION_VIEW && functionById(id)?.agents[0] || BRIEFING_AGENT);
function go(hash, from) {
  if (from) returnFocus = from;
  if (hash !== location.hash) setHash('pushState', hash);
  applyHash();
}
function applyHash() {
  const found = readHash(location.hash);
  if (found) showPage(found.view, found.id, found.query); else showHome();
  const hash = found ? pageHash(found.view, found.id, found.query) : '';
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
function showPage(view, id, query) {
  if (open !== 'page') { setOpen('page'); notifications.clear(); } // temuannya tampil di halaman dan tetap ada di lonceng
  selectedId = agentOf(view, id);
  // Tombol halaman yang baru dipakai tetap memegang fokus.
  if ($('gate').hidden && !ask.shown && !$('workspace').contains(document.activeElement)) $('workspace').focus({ preventScroll: true });
  desk.show(view, id, query);
  mark();
}

// Karakter, tombol namanya, dan menu Tim: agennya melambai, lalu hasil kerjanya terbuka di Koordinator.
function visitAgent(id, from) {
  const c = open ? null : stage?.office.byId.get(id);
  if (c) { c.wave(); stage.setRing(c, RING); }
  approach = id;
  go(agentHash(id), from);
}
stage?.onClick((id) => { if (id) visitAgent(id, $('home')); });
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

addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (menu.shown) { setMenu(false); $('chips-more').focus(); return; }
  if (notifications.open) { notifications.close(); $('notice-button').focus(); return; }
  if (ask.shown) { ask.close(); return; }
  if (desk.reader.shown) desk.reader.back(); // halaman Koordinator ditutup lewat navigasi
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
  showGate(message);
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
    desk.load();
    notifications.load();
    (open ? $('workspace') : $('home')).focus({ preventScroll: true });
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
  if (cfg.needsCode) {
    let valid = false;
    if (getCode()) { try { valid = (await fetch('/api/verify', { headers: { 'x-access-code': getCode() } })).ok; } catch {} }
    if (!valid) lockOffice();
  }
  setOpen('');
  applyHash();
  started = true;
  $('loading').classList.add('gone');
  setTimeout(() => $('loading').remove(), 900);
  desk.load();
  notifications.load();
  setTimeout(briefing.start, 700); // sesudah layar pemuatan memudar
})();
