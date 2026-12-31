import { getCode } from './chat.js';
import { chart } from './chart.js';
import { dateLabel } from './report.js';
import { icon } from './icons.js';
import { meaningful, statusLabel } from './reports.js';
import { glow, tick } from './motion.js';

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
// Pick Up dari simpanan VHP langsung tampil di papan yang sama, tetapi bukan isi briefing resminya.
const entries = (briefing) => [...briefing.items, briefing.direct].filter(Boolean);
export function leads(before, after) {
  if (!before || before.synthetic !== after.synthetic) return [];
  return entries(after).flatMap((entry) => {
    const old = entries(before).find((item) => item.topic === entry.topic);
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

// Tiga prioritas teratas tampil di papan. Sisanya, data yang belum ada, dan sumbernya dibuka di panel.
const TOP = 3;
const MINI = 3; // baris grafik ringkas di papan
export function ranked(items) {
  const priorities = items.filter((entry) => entry.weight > 0);
  return priorities.length ? priorities.slice(0, TOP) : items.slice(0, TOP);
}

// Morning Board: versi terbaru. Rincian setiap temuan dibuka di panel baca, jadi papannya tidak memanjang.
export function createBoard({ onNeedCode, onLink, onUpdate, hold, reader, welcome }) {
  const root = $('board');
  const status = $('board-status');
  const board = $('board-report');
  const update = $('board-update');
  let shown = '';
  let last = null;
  // Grafik ringkas dipakai lagi selama temuannya sama, jadi data yang sama tidak menggambar ulang dan angka baru
  // menggerakkan batang dari nilai lamanya.
  const minis = new Map();
  function mini(topic) {
    const spec = last.charts?.[topic];
    if (!spec) { minis.delete(topic); return null; }
    if (!minis.get(topic)?.renew(spec)) minis.set(topic, chart(spec, { mini: true, limit: MINI }));
    return minis.get(topic);
  }

  const plain = (iso) => shortDate(iso).concat(' ', iso.slice(0, 4));
  const span = (entry) => [...new Set([entry.period_start, entry.period_end])].map(plain).join(' sampai ');
  const mark = (node, name) => { node.dataset.share = name; return node; };
  const table = ({ head, rows }) => el('div', { className: 'md-table-scroll', tabIndex: 0 }, el('table', {},
    el('thead', {}, el('tr', {}, ...head.map((textContent) => el('th', { scope: 'col', textContent })))),
    el('tbody', {}, ...rows.map(([first, ...cells]) => el('tr', {},
      el('th', { scope: 'row', textContent: first }), ...cells.map((textContent) => el('td', { textContent })))))));

  // Angka utama dan satu konteks. Versi dari build lama belum punya angka utama, jadi kalimat pendeknya dipakai.
  const figureOf = (entry) => entry.lead && mark(el('p', { className: 'figure' }, el('strong', { textContent: entry.lead.value }), ' ', el('span', { textContent: entry.lead.unit })), 'utama');
  function contextOf(entry) {
    // "14 booking · data 22 Des · parsial" memakai bentuk status yang sama dengan laporannya.
    const dated = entry.lead && /^(.*?) · data .+? · (lengkap|parsial)(?:, (.+))?$/.exec(entry.context);
    return el('p', { className: 'context' }, ...(dated
      ? [el('span', { textContent: `${dated[1]}${dated[3] ? `, ${dated[3]}` : ''}` }), statusLabel({ status: dated[2], period: span(entry), synthetic: last.synthetic })]
      : [entry.lead ? entry.context : entry.headline]));
  }

  function topicView(topic) {
    return { key: `papan:${topic}`, name: 'Temuan', draw() {
      const entry = entries(last).find((found) => found.topic === topic);
      if (!entry) return { title: 'Morning Board', content: [el('p', { textContent: 'Temuan ini tidak ada lagi di briefing terbaru.' })] };
      const time = entry.source_time ? `${entry.time_label} ${entry.source_time}` : 'waktu sumber belum tersedia';
      const range = entry.period_start === entry.period_end
        ? dateLabel(entry.period_end) : `${dateLabel(entry.period_start)} sampai ${dateLabel(entry.period_end)}`;
      const link = LINKS[entry.topic] && el('button', { type: 'button', className: 'retry primary', textContent: LINKS[entry.topic] });
      if (link) link.addEventListener('click', () => onLink(entry, last));
      const part = (title, ...children) => el('section', {}, el('h4', { textContent: title }), ...children);
      const evidence = [
        ...(entry.figures.length ? [part('Angka', el('dl', { className: 'totals' }, ...entry.figures.flatMap(({ label, value }) => [el('dt', { textContent: label }), el('dd', { textContent: value })])))] : []),
        ...(entry.table ? [part('Tabel', table(entry.table))] : [])];
      const spec = last.charts?.[entry.topic];
      if (spec) evidence.unshift(part('Grafik', chart(spec)));
      const detail = el('div', { className: evidence.length ? 'report-body' : 'report-body single' },
        el('div', { className: 'reading' },
          part('Temuan', el('p', { textContent: entry.finding })),
          ...(entry.action ? [part('Tindakan', el('p', { textContent: [entry.action, entry.owner && `Pemilik: ${entry.owner}.`].filter(Boolean).join(' ') }))] : []),
          part('Sumber', el('p', { className: 'note', textContent: [
            `${entry.property}, data ${entry.basis} ${range}.`,
            `${entry.source}, ${time}, ${entry.completeness}${entry.snapshot_version ? `, snapshot v${entry.snapshot_version}` : ''}.`,
            entry.stale_days ? `Data usang ${entry.stale_days} hari.` : '', entry.note,
          ].filter(Boolean).join(' ') }))),
        ...(evidence.length ? [el('div', { className: 'evidence' }, ...evidence)] : []));
      detail.dataset.topic = entry.topic;
      return { title: entry.title, meta: [el('p', { className: 'note', textContent: `${entry.property} · data ${entry.basis}` })], actions: [link], content: [el('div', { className: 'lead' }, ...(entry.lead ? [figureOf(entry)] : []), contextOf(entry)), detail] };
    } };
  }
  const wholeView = { key: 'papan', name: 'Morning Board', draw() {
    const rows = entries(last).map((entry) => {
      const row = el('button', { type: 'button', className: 'row' }, el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: entry.title }), el('span', { className: 'finding', textContent: entry.headline, title: entry.headline })));
      row.insertAdjacentHTML('beforeend', icon('arrow-right'));
      row.dataset.focus = entry.topic;
      row.dataset.topic = entry.topic;
      row.addEventListener('click', () => reader.push(topicView(entry.topic)));
      return el('li', { className: 'item' }, row);
    });
    const part = (title, ...children) => el('section', {}, el('h4', { textContent: title }), ...children);
    return { title: 'Morning Board', meta: [el('p', { className: 'note', textContent: `Briefing ${dateLabel(last.date)}${last.synthetic ? ' · data contoh' : ''}` })],
      content: [part('Semua temuan', el('ul', { className: 'rows' }, ...rows)), el('div', { className: 'report-body' },
        el('div', { className: 'reading' }, part('Sumber dan versi', el('p', { className: 'note', textContent: `${last.source_check} Versi ${last.id}.` }))),
        el('div', { className: 'evidence' }, ...(last.gaps.length ? [part('Data belum tersedia', el('dl', { className: 'gaps' }, ...last.gaps.flatMap((gap) => [el('dt', { textContent: gap.title }), el('dd', { textContent: gap.reason })])))] : [])))] };
  } };

  // Nama temuannya adalah tombol; bidang di sekelilingnya ikut dapat ditekan.
  function item(entry, main) {
    const open = mark(el('button', { type: 'button', textContent: entry.title }), 'judul');
    open.dataset.focus = 'temuan';
    open.setAttribute('aria-haspopup', 'dialog');
    open.addEventListener('click', () => reader.open(topicView(entry.topic), { from: () => board.querySelector(`[data-topic="${entry.topic}"]`) }));
    const told = entry.finding && meaningful([entry.finding], entry.figures).join(' '); // tanpa kalimat yang hanya mengulang angkanya
    const drawn = mini(entry.topic);
    const card = el('section', { className: main ? 'board-main' : 'board-item' }, el('h3', {}, open),
      ...(entry.lead ? [figureOf(entry)] : []), contextOf(entry), ...(drawn ? [drawn] : []), ...(told && !drawn ? [el('p', { className: 'told', textContent: told })] : []), ...(entry.action ? [el('p', { className: 'action', textContent: entry.action, title: entry.action })] : []));
    card.insertAdjacentHTML('beforeend', icon('arrow-right'));
    card.dataset.topic = entry.topic;
    card.dataset.scope = `papan:${entry.topic}`;
    return card;
  }
  function fill(briefing) {
    const alert = alertOf(briefing);
    const dated = briefing.synthetic || briefing.date !== witaToday();
    const all = el('button', { type: 'button', className: 'board-foot' }, `${entries(briefing).length} temuan${briefing.gaps.length ? `, ${briefing.gaps.length} data belum tersedia` : ''}`);
    all.insertAdjacentHTML('beforeend', icon('arrow-right'));
    all.setAttribute('aria-haspopup', 'dialog');
    all.addEventListener('click', () => reader.open(wholeView, { from: () => board.querySelector('.board-foot') }));
    board.dataset.id = briefing.id;
    const top = ranked(briefing.items);
    board.replaceChildren(
      ...(dated ? [el('p', { className: 'board-date' }, el('time', { dateTime: briefing.date, textContent: dateLabel(briefing.date) }), ...(briefing.synthetic ? [' · data contoh'] : []))] : []),
      ...(alert ? [el('p', { className: 'stale', textContent: alert })] : []),
      ...(top.length ? top.map((entry, at) => item(entry, at === 0)) : [el('p', { textContent: briefing.headline })]),
      ...(briefing.direct ? [el('p', { className: 'board-apart', textContent: 'Terkini dari VHP, di luar briefing resmi' }), item(briefing.direct, false)] : []), all);
    board.hidden = false;
    status.textContent = '';
  }

  // Tombolnya berputar selama sumber benar-benar diperiksa, lalu menandai selesai.
  update.addEventListener('click', async () => {
    const before = board.dataset.id;
    update.disabled = true;
    root.ariaBusy = update.ariaBusy = 'true';
    status.textContent = last?.official ? 'Memeriksa briefing resmi…' : 'Memeriksa sumber…';
    let done = 'refresh';
    try {
      const briefing = await onUpdate(true);
      done = 'check';
      if (briefing.official) status.textContent = briefing.id === before && !briefing.official.lost_since ? 'Belum ada briefing resmi yang lebih baru.' : '';
      else if (briefing.refresh_failed) { status.textContent = 'Sebagian sumber gagal dibaca. Coba lagi sebentar.'; done = 'refresh'; } else if (briefing.id === before) status.textContent = 'Belum ada perubahan dari sumber.';
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else status.textContent = error.message;
    } finally {
      update.disabled = false;
      root.ariaBusy = update.ariaBusy = null;
      update.querySelector('i').innerHTML = icon(done);
      setTimeout(() => { update.querySelector('i').innerHTML = icon('refresh'); }, 1800);
    }
  });
  return {
    show(briefing) {
      const stamp = JSON.stringify(briefing);
      if (stamp === shown) return;
      const newer = last && last.id !== briefing.id;
      const old = last;
      shown = stamp;
      last = briefing;
      hold(() => fill(briefing));
      if (reader.key.startsWith('papan')) reader.renew(reader.key);
      for (const [topic, value] of leads(old, briefing)) {
        const figure = board.querySelector(`[data-topic="${topic}"] .figure strong`);
        if (figure) tick(figure, value, figure.textContent);
      }
      if (newer && root.offsetWidth) glow(root);
      welcome();
    },
    trouble(message) { if (board.hidden) status.textContent = message; },
    reset() { shown = ''; last = null; minis.clear(); board.hidden = true; board.replaceChildren(); board.dataset.id = ''; status.textContent = ''; },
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
