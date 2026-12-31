import { getCode } from './chat.js';
import { dateLabel } from './report.js';
import { icon } from './icons.js';
import { statusLabel } from './reports.js';
import { tick } from './motion.js';

// Briefing harian Koordinator. Backend menyimpan satu versi per tanggal WITA; bubble, papan 3D, dan
// Morning Board di Ringkasan hanya menampilkan versi itu.
export const BRIEFING_AGENT = 'coordinator';

const KEY_SEEN = 'grun-ai-office.briefing.v1';
const POLL_MS = 5 * 60_000; // versi baru dari pemuatan VHP berikutnya, tanpa membaca ulang sumber
const BUBBLE_MS = 12_000; // bubble hanya sementara; isinya tetap ada di dashboard dan notifikasi
// Panel yang sudah ada untuk tiap temuan. Temuan tanpa panel cukup dengan rinciannya.
const LINKS = { penjualan: 'Buka Sales Production', yielding: 'Buka hasil Paritas Tarif', sosial: 'Buka LinkedIn', tamu: 'Buka Operations' };
const $ = (id) => document.getElementById(id);
const store = {
  get() { try { return localStorage.getItem(KEY_SEEN) || ''; } catch { return ''; } },
  set(id) { try { localStorage.setItem(KEY_SEEN, id); } catch { /* abaikan */ } },
};
const shortDate = (iso) => new Date(`${iso}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', day: 'numeric', month: 'long' });
const witaToday = () => new Date(Date.now() + 8 * 3600_000).toISOString().slice(0, 10);

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

const LIMIT_MS = 120_000; // membaca ulang semua sumber boleh lama, tetapi tidak menahan pemeriksaan selamanya
async function request(path, options = {}) {
  const response = await fetch(`/api/office/briefing${path}`, { ...options, signal: AbortSignal.timeout(LIMIT_MS), headers: { 'x-access-code': getCode() } });
  if (response.ok) return response.json();
  const body = await response.json().catch(() => ({}));
  throw Object.assign(new Error(body.error || 'Briefing tidak dapat dimuat.'), { code: response.status });
}

// Balon ucapan yang mengikuti posisi karakter Koordinator di kanvas.
function createBubble({ onOpen }) {
  const root = $('briefing-bubble');
  const text = $('briefing-text');
  let frame = 0;
  function place() {
    const tag = document.querySelector(`.tag[data-agent="${BRIEFING_AGENT}"].on`)?.getBoundingClientRect();
    const width = root.offsetWidth;
    const anchor = tag ? tag.left + tag.width / 2 : innerWidth / 2;
    const left = Math.min(Math.max(anchor - width * 0.3, 10), innerWidth - width - 10);
    const floor = $('topbar').getBoundingClientRect().bottom + 8;
    const above = tag ? tag.bottom - root.offsetHeight - 10 : 0;
    const top = Math.max(above, floor);
    root.style.transform = `translate3d(${left.toFixed(1)}px, ${top.toFixed(1)}px, 0)`;
    root.style.setProperty('--tail', `${Math.min(Math.max(anchor - left, 22), width - 22).toFixed(1)}px`);
    root.classList.toggle('floating', above < floor); // tanpa ruang di atas karakter, ekornya tidak menunjuk siapa pun
    frame = requestAnimationFrame(place);
  }
  function hide() {
    cancelAnimationFrame(frame);
    root.hidden = true;
  }
  $('briefing-open').addEventListener('click', onOpen);
  $('briefing-close').addEventListener('click', hide);
  return {
    hide,
    get shown() { return !root.hidden; },
    // Selesai saat animasi masuknya selesai; dengan gerak dikurangi, langsung.
    async show(briefing) {
      cancelAnimationFrame(frame);
      root.dataset.id = briefing.id;
      text.textContent = briefing.headline;
      $('briefing-label').textContent = `Briefing ${briefing.synthetic ? 'simulasi ' : ''}${shortDate(briefing.date)}`;
      root.hidden = false;
      place();
      await Promise.allSettled($('briefing-card').getAnimations().map((animation) => animation.finished));
    },
  };
}

// Angka utama yang boleh bergerak ke nilai barunya: temuan, properti, periode, dasar tanggal, dan satuannya sama.
const SCOPE = ['property', 'basis', 'period_start', 'period_end'];
export function leads(before, after) {
  if (!before || before.synthetic !== after.synthetic) return [];
  return after.items.flatMap((entry) => {
    const old = before.items.find((item) => item.topic === entry.topic);
    const same = old?.lead && entry.lead && old.lead.unit === entry.lead.unit && SCOPE.every((key) => old[key] === entry[key]);
    return same && old.lead.value !== entry.lead.value ? [[entry.topic, old.lead.value]] : [];
  });
}

// Peringatan di atas papan. `official` hanya ada di kantor yang mengikuti briefing resmi: versinya disalin,
// jadi sambungan yang putus dan hari yang belum punya briefing disebutkan, bukan ditutup dengan versi buatan sendiri.
export function alertOf({ date, official, refresh_failed, source_alert }) {
  if (official?.lost_since) return 'Sinkronisasi briefing resmi terputus. Salinan terakhir tetap ditampilkan.';
  if (official?.waiting_for) return `Briefing resmi ${shortDate(official.waiting_for)} belum terbit. Ini briefing ${shortDate(date)}.`;
  if (refresh_failed) return 'Sebagian sumber gagal dibaca. Angka terakhir dipertahankan.';
  return source_alert ? 'Pemuatan VHP berikutnya terlambat.' : '';
}

// Morning Board: versi terbaru, dengan rincian yang dibuka di tempat.
export function createBoard({ onNeedCode, onLink, onUpdate, hold }) {
  const status = $('board-status');
  const board = $('board-report');
  const update = $('board-update');
  let shown = '';
  let last = null;

  const plain = (iso) => shortDate(iso).concat(' ', iso.slice(0, 4));
  const span = (entry) => [...new Set([entry.period_start, entry.period_end])].map(plain).join(' sampai ');
  const table = ({ head, rows }) => el('table', {},
    el('thead', {}, el('tr', {}, ...head.map((textContent) => el('th', { scope: 'col', textContent })))),
    el('tbody', {}, ...rows.map(([first, ...cells]) => el('tr', {},
      el('th', { scope: 'row', textContent: first }), ...cells.map((textContent) => el('td', { textContent }))))));

  function details(briefing, entry) {
    const time = entry.source_time ? `${entry.time_label} ${entry.source_time}` : 'waktu sumber belum tersedia';
    const range = entry.period_start === entry.period_end
      ? dateLabel(entry.period_end) : `${dateLabel(entry.period_start)} sampai ${dateLabel(entry.period_end)}`;
    const link = LINKS[entry.topic] && el('button', { type: 'button', className: 'link', textContent: LINKS[entry.topic] });
    if (link) link.addEventListener('click', () => onLink(entry, briefing));
    return el('div', { className: 'board-detail' },
      el('p', { textContent: [entry.finding, entry.action].filter(Boolean).join(' ') }),
      ...(entry.owner ? [el('p', { textContent: `Pemilik: ${entry.owner}` })] : []),
      ...(entry.figures.length ? [el('dl', { className: 'totals' }, ...entry.figures.flatMap(({ label, value }) => [el('dt', { textContent: label }), el('dd', { textContent: value })]))] : []),
      ...(entry.table ? [table(entry.table)] : []),
      el('p', { className: 'note', textContent: [
        `${entry.property}, data ${entry.basis} ${range}.`,
        `${entry.source}, ${time}, ${entry.completeness}${entry.snapshot_version ? `, snapshot v${entry.snapshot_version}` : ''}.`,
        entry.stale_days ? `Data usang ${entry.stale_days} hari.` : '', entry.note,
      ].filter(Boolean).join(' ') }),
      ...(link ? [link] : []));
  }

  // Satu temuan: angka utama, satu konteks, dan rincian yang tertutup. Versi dari build lama belum
  // punya angka utama, jadi kalimat pendeknya dipakai.
  function item(briefing, entry, main = false) {
    const name = el('h3', { textContent: entry.title });
    const figure = entry.lead && el('p', { className: 'figure' }, el('strong', { textContent: entry.lead.value }), ' ', el('span', { textContent: entry.lead.unit }));
    // "14 booking · data 22 Des · parsial" memakai bentuk status yang sama dengan laporannya.
    const dated = entry.lead && /^(.*?) · data .+? · (lengkap|parsial)(?:, (.+))?$/.exec(entry.context);
    const context = el('p', { className: 'context' }, ...(dated
      ? [`${dated[1]}${dated[3] ? `, ${dated[3]}` : ''}`, statusLabel({ status: dated[2], period: span(entry), synthetic: briefing.synthetic })]
      : [entry.lead ? entry.context : entry.headline]));
    const more = el('i', { innerHTML: icon('chevron-down') });
    const summary = main
      ? el('summary', {}, 'Rincian', more)
      : el('summary', {}, el('div', {}, name, ...(figure ? [figure] : []), context), more);
    const card = el('section', { className: main ? 'board-main' : 'board-item' },
      ...(main ? [name, ...(figure ? [figure] : []), context] : []),
      el('details', {}, summary, details(briefing, entry)));
    card.dataset.topic = entry.topic;
    return card;
  }

  const nameOf = (details) => details.closest('[data-topic]')?.dataset.topic || details.querySelector('summary').textContent;
  const group = (title, ...children) => (children.length ? [el('h3', { className: 'group-title', textContent: title }), ...children] : []);
  const more = (title, ...children) => el('details', { className: 'board-more' },
    el('summary', {}, title, el('i', { innerHTML: icon('chevron-down') })), el('div', { className: 'board-detail' }, ...children));

  function fill(briefing) {
    const [main, ...rest] = briefing.items.filter((entry) => entry.weight > 0);
    const watched = briefing.items.filter((entry) => entry.weight <= 0);
    const alert = alertOf(briefing);
    board.dataset.id = briefing.id;
    board.replaceChildren(
      el('p', { className: 'board-date' }, el('time', { dateTime: briefing.date, textContent: dateLabel(briefing.date) }),
        ...(briefing.synthetic ? [' · data contoh'] : [])),
      ...(alert ? [el('p', { className: 'stale', textContent: alert })] : []),
      main ? item(briefing, main, true) : el('p', { textContent: briefing.headline }),
      ...group('Prioritas berikutnya', ...rest.map((entry) => item(briefing, entry))),
      ...group('Dipantau', ...watched.map((entry) => item(briefing, entry))),
      el('div', { className: 'board-foot' },
        ...(briefing.gaps.length ? [more('Data belum tersedia', el('dl', { className: 'gaps' }, ...briefing.gaps.flatMap((gap) => [el('dt', { textContent: gap.title }), el('dd', { textContent: gap.reason })])))] : []),
        more('Sumber dan versi', el('p', { className: 'note', textContent: `${briefing.source_check} Versi ${briefing.id}.` }))),
    );
    board.hidden = false;
    status.textContent = '';
  }

  update.addEventListener('click', async () => {
    const before = board.dataset.id;
    update.disabled = true;
    status.textContent = last?.official ? 'Memeriksa briefing resmi…' : 'Memeriksa sumber…';
    try {
      const briefing = await onUpdate(true);
      if (briefing.official) status.textContent = briefing.id === before && !briefing.official.lost_since ? 'Belum ada briefing resmi yang lebih baru.' : '';
      else if (briefing.refresh_failed) status.textContent = 'Sebagian sumber gagal dibaca. Coba lagi sebentar.';
      else if (briefing.id === before) status.textContent = 'Belum ada perubahan dari sumber.';
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else status.textContent = error.message;
    } finally {
      update.disabled = false;
    }
  });
  return {
    show(briefing) {
      // Rincian yang sedang dibuka manajer tidak tertutup oleh pemeriksaan yang isinya sama.
      const stamp = JSON.stringify(briefing);
      if (stamp === shown) return;
      shown = stamp;
      const openOnes = [...board.querySelectorAll('details[open]')].map(nameOf);
      const focused = board.contains(document.activeElement) && document.activeElement.closest('details');
      const at = focused && nameOf(focused);
      hold(() => {
        fill(briefing);
        for (const details of board.querySelectorAll('details')) details.open = openOnes.includes(nameOf(details));
      });
      for (const [topic, value] of leads(last, briefing)) {
        const figure = board.querySelector(`[data-topic="${topic}"] .figure strong`);
        if (figure) tick(figure, value, figure.textContent);
      }
      last = briefing;
      if (at) [...board.querySelectorAll('details')].find((details) => nameOf(details) === at)?.querySelector('summary').focus({ preventScroll: true });
    },
    trouble(message) { if (board.hidden) status.textContent = message; },
    reset() { shown = ''; last = null; board.hidden = true; board.replaceChildren(); board.dataset.id = ''; status.textContent = ''; },
  };
}

// Mengantar briefing: ambil sekali, isi dashboard, dan tampilkan bubble Koordinator sekali per versi.
export function createBriefing({ isReady, isReading, openBoard, onBoard, onPreparing, onTrouble, onNeedCode }) {
  const bubble = createBubble({ onOpen: () => { bubble.hide(); openBoard(); } });
  let latest = null;
  let loadedAt = 0;
  let pending = null;
  let timer = 0;

  async function deliver(briefing) {
    if (store.get() === briefing.id) return;
    store.set(briefing.id);
    if (isReading()) return; // dashboard yang terbuka sudah menampilkannya
    clearTimeout(timer);
    await bubble.show(briefing);
    timer = setTimeout(bubble.hide, BUBBLE_MS);
  }

  // Versi yang sudah ada dipakai terus, kecuali harinya berganti atau ada sumber yang gagal dibaca.
  const RETRY_MS = 125_000;
  let retries = 5;
  const outdated = () => {
    if (!latest) return true;
    if (latest.official) return false; // versi baru datang dari jadwal, bukan dari membuka halaman
    if (latest.date !== witaToday()) return true;
    return retries > 0 && Date.now() - loadedAt > RETRY_MS && latest.gaps.some((gap) => gap.failed);
  };

  // `quiet` hanya menanyakan versi tersimpan, jadi Koordinator tidak terlihat bekerja.
  function load(refresh = false, quiet = false) {
    if (!refresh && !quiet && !outdated()) return Promise.resolve(latest);
    if (!pending && !quiet) {
      onPreparing(true);
      if (latest?.date === witaToday()) retries -= 1;
      else retries = 5;
    }
    pending ??= request('', { method: refresh ? 'POST' : 'GET' }).then((briefing) => {
      latest = briefing;
      loadedAt = Date.now();
      onBoard(briefing);
      deliver(briefing);
      return briefing;
    }).finally(() => { pending = null; if (!quiet) onPreparing(false); });
    return pending;
  }

  let attempts = 0;
  async function start() {
    if (!isReady()) return;
    try {
      await load();
      attempts = 0;
      onTrouble('');
    } catch (error) {
      if (error.code === 401) { onNeedCode(); return; }
      if (error.code === 503) return; // kantor ini memang tidak menyediakan briefing
      attempts += 1;
      const again = attempts < 4;
      onTrouble(`Briefing belum dapat dimuat.${again ? ' Akan dicoba lagi.' : ' Muat ulang halaman untuk mencoba lagi.'}`);
      if (again) setTimeout(start, 20_000);
    }
  }
  // Setelah kantor dikunci, isi briefing tidak tertinggal di layar.
  function reset() {
    latest = null;
    bubble.hide();
  }
  // Server hanya membaca sumber lagi bila harinya berganti atau pembacaan sebelumnya gagal.
  const check = () => {
    if (!latest || document.hidden || !isReady()) return;
    if (latest.official) load(false, true).catch(() => { /* dicoba lagi pada pemeriksaan berikutnya */ });
    else if (outdated()) start();
    else if (Date.now() - loadedAt > POLL_MS) load(false, true).catch(() => { /* dicoba lagi pada pemeriksaan berikutnya */ });
  };
  document.addEventListener('visibilitychange', check);
  setInterval(check, 60_000);
  return { start, load, reset, hideBubble: bubble.hide, get latest() { return latest; } };
}
