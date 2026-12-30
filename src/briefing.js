import { getCode, getHistory } from './chat.js';
import { dateLabel } from './report.js';
import { icon } from './icons.js';

// Briefing harian Koordinator. Backend menyimpan satu versi per tanggal WITA; bubble, pesan percakapan,
// papan 3D, dan Morning Board di sini hanya menampilkan versi itu.
export const BRIEFING_AGENT = 'coordinator';
export const BOARD_VIEW = 'morning-board';

const KEY_SEEN = 'grun-ai-office.briefing.v1';
const POLL_MS = 5 * 60_000; // versi baru dari pemuatan VHP berikutnya, tanpa membaca ulang sumber
const READING_MS = 3200; // waktu membaca bubble sebelum percakapan terbuka sendiri
// Panel yang sudah ada untuk tiap temuan. Temuan tanpa panel cukup dengan rinciannya.
const LINKS = { penjualan: 'Buka Sales Production', yielding: 'Buka Paritas Tarif', sosial: 'Buka LinkedIn', tamu: 'Buka Operations' };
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

async function request(path, options = {}) {
  const response = await fetch(`/api/office/briefing${path}`, { ...options, headers: { 'x-access-code': getCode() } });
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
    const above = tag ? tag.top - root.offsetHeight - 12 : 0;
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

// Rincian satu versi briefing di panel Koordinator.
export function createBoard({ onNeedCode, onLink, onUpdate }) {
  const status = $('board-status');
  const board = $('board-report');
  const update = $('board-update');
  let current = 0;

  const table = ({ head, rows }) => el('table', {},
    el('thead', {}, el('tr', {}, ...head.map((textContent) => el('th', { scope: 'col', textContent })))),
    el('tbody', {}, ...rows.map(([first, ...cells]) => el('tr', {},
      el('th', { scope: 'row', textContent: first }), ...cells.map((textContent) => el('td', { textContent }))))));

  function details(briefing, entry) {
    const time = entry.source_time ? `${entry.time_label} ${entry.source_time}` : 'waktu sumber belum tersedia';
    const span = entry.period_start === entry.period_end
      ? dateLabel(entry.period_end) : `${dateLabel(entry.period_start)} sampai ${dateLabel(entry.period_end)}`;
    const link = LINKS[entry.topic] && el('button', { type: 'button', className: 'link', textContent: LINKS[entry.topic] });
    if (link) link.addEventListener('click', () => onLink(entry, briefing));
    return el('div', { className: 'board-detail' },
      el('p', { textContent: [entry.finding, entry.action].filter(Boolean).join(' ') }),
      ...(entry.owner ? [el('p', { textContent: `Pemilik: ${entry.owner}` })] : []),
      ...(entry.figures.length ? [el('dl', { className: 'totals' }, ...entry.figures.flatMap(({ label, value }) => [el('dt', { textContent: label }), el('dd', { textContent: value })]))] : []),
      ...(entry.table ? [table(entry.table)] : []),
      el('p', { className: 'note', textContent: [
        `${entry.property}, data ${entry.basis} ${span}.`,
        `${entry.source}, ${time}, ${entry.completeness}${entry.snapshot_version ? `, snapshot v${entry.snapshot_version}` : ''}.`,
        entry.stale_days ? `Data usang ${entry.stale_days} hari.` : '', entry.note,
      ].filter(Boolean).join(' ') }),
      ...(link ? [link] : []));
  }

  // Satu temuan: angka utama, satu konteks, dan rincian yang tertutup. Versi dari build lama belum
  // punya angka utama, jadi kalimat pendeknya dipakai.
  function item(briefing, entry, main = false) {
    const name = el(main ? 'h2' : 'h3', { textContent: entry.title });
    const figure = entry.lead && el('p', { className: 'figure' }, el('strong', { textContent: entry.lead.value }), ' ', el('span', { textContent: entry.lead.unit }));
    const context = el('p', { className: 'context', textContent: entry.lead ? entry.context : entry.headline });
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

  const group = (title, ...children) => (children.length ? [el('h2', { className: 'group-title', textContent: title }), ...children] : []);
  const more = (title, ...children) => el('details', { className: 'board-more' },
    el('summary', {}, title, el('i', { innerHTML: icon('chevron-down') })), el('div', { className: 'board-detail' }, ...children));

  function fill(briefing) {
    const [main, ...rest] = briefing.items.filter((entry) => entry.weight > 0);
    const watched = briefing.items.filter((entry) => entry.weight <= 0);
    const alert = briefing.refresh_failed ? 'Sebagian sumber gagal dibaca. Angka terakhir dipertahankan.'
      : briefing.source_alert ? 'Pemuatan VHP berikutnya terlambat.' : '';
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

  async function load(view) {
    const id = view.split('/')[1] || '';
    const turn = ++current;
    if (id && board.dataset.id === id) { status.textContent = ''; return; }
    status.textContent = 'Memuat Morning Board…';
    try {
      const briefing = await (id ? request(`/${encodeURIComponent(id)}`) : onUpdate(false));
      if (turn === current) fill(briefing);
    } catch (error) {
      if (turn !== current) return;
      if (error.code === 401) { onNeedCode(); return; }
      board.hidden = true;
      board.dataset.id = '';
      status.textContent = error.message;
    }
  }
  update.addEventListener('click', async () => {
    const turn = ++current;
    const before = board.dataset.id;
    update.disabled = true;
    status.textContent = 'Memeriksa sumber…';
    try {
      const briefing = await onUpdate(true);
      if (turn !== current) return;
      fill(briefing);
      if (briefing.refresh_failed) status.textContent = 'Sebagian sumber gagal dibaca. Coba lagi sebentar.';
      else if (briefing.id === before) status.textContent = 'Belum ada perubahan dari sumber.';
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else if (turn === current) status.textContent = error.message;
    } finally {
      update.disabled = false;
    }
  });
  return { load, stop() { current += 1; } };
}

// Mengantar briefing: ambil sekali, tampilkan bubble sekali, lalu masukkan pesan yang sama sekali.
export function createBriefing({ isReady, addMessage, openChat, isIdle, isReading, onBoard, onPreparing, onTrouble, onNeedCode }) {
  const bubble = createBubble({ onOpen: () => { bubble.hide(); openChat({ quiet: false }); } });
  let latest = null;
  let loadedAt = 0;
  let pending = null;
  let delivering = Promise.resolve();

  const delivered = (id) => store.get() === id || getHistory(BRIEFING_AGENT).some((message) => message.briefing === id);

  async function deliver(briefing) {
    if (delivered(briefing.id)) return;
    await bubble.show(briefing);
    // Tab lain mungkin sudah mengantarnya selama animasi.
    if (delivered(briefing.id)) { bubble.hide(); return; }
    // Ditandai setelah pesannya tersimpan, supaya refresh di tengah jawaban tidak menghilangkannya.
    addMessage(BRIEFING_AGENT, { role: 'assistant', content: briefing.text, briefing: briefing.id }, () => store.set(briefing.id));
    await new Promise((done) => setTimeout(done, READING_MS));
    if (isReading()) bubble.hide();
    else if (bubble.shown && isIdle()) {
      bubble.hide();
      openChat({ quiet: true });
    }
  }

  // Versi yang sudah ada dipakai terus, kecuali harinya berganti atau ada sumber yang gagal dibaca.
  const RETRY_MS = 125_000;
  let retries = 5;
  const outdated = () => {
    if (!latest || latest.date !== witaToday()) return true;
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
      delivering = delivering.then(() => deliver(briefing));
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
    if (outdated()) start();
    else if (Date.now() - loadedAt > POLL_MS) load(false, true).catch(() => { /* dicoba lagi pada pemeriksaan berikutnya */ });
  };
  document.addEventListener('visibilitychange', check);
  setInterval(check, 60_000);
  return { start, load, reset, hideBubble: bubble.hide, get latest() { return latest; } };
}
