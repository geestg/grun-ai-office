import { getCode } from './chat.js';
import { chart } from './chart.js';
import { dateLabel } from './report.js';
import { FUNCTIONS, placeOf } from './functions.js';
import { icon } from './icons.js';
import { detailBar, reportBody, reportKpis } from './report-layout.js';
import { meaningful, statusLabel } from './reports.js';
import { glow, tick } from './motion.js';

// Briefing harian Koordinator. Backend menyimpan satu versi per tanggal WITA; bubble di Kantor
// dan Morning Board hanya menampilkan versi itu.
export const BRIEFING_AGENT = 'coordinator';

const KEY_SEEN = 'grun-ai-office.briefing.v1';
const POLL_MS = 5 * 60_000; // versi baru dari pemuatan VHP berikutnya, tanpa membaca ulang sumber
// Hasil terjadwal yang terbit bersama briefing ini, dengan ID dan versinya sendiri. Dipakai sebagai konteks pertanyaan.
const RESULTS = { penjualan: 'revenue-yield', yielding: 'rate-parity', sosial: 'social-media' };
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

// Papan adalah ringkasan per fungsi bisnis. Setiap fungsi punya satu temuan utama dari briefing resmi; temuan resmi lain dan
// angka terkini dari VHP menyusul di bawahnya dengan namanya sendiri. Isi briefing resminya tidak diubah.
export const TOP = 4;
const MINI = 3; // baris grafik ringkas di papan
export function categories({ items, direct }) {
  const found = new Map();
  for (const entry of [...items, direct].filter(Boolean)) {
    const { fn } = placeOf(entry);
    if (!fn) continue;
    if (!found.has(fn.id)) found.set(fn.id, { fn, official: [], live: null });
    if (entry.topic === 'langsung') found.get(fn.id).live = entry; else found.get(fn.id).official.push(entry);
  }
  return [...found.values()].map(({ fn, official, live }) => {
    const [lead = live, ...others] = [...official].sort((a, b) => b.weight - a.weight);
    return { fn, lead, others, live: lead === live ? null : live };
  }).sort((a, b) => b.lead.weight - a.lead.weight || FUNCTIONS.indexOf(a.fn) - FUNCTIONS.indexOf(b.fn));
}
// Yang tampil di papan: fungsi dengan temuan yang perlu perhatian atau angka terkini, paling banyak empat.
export function ranked(briefing) {
  const all = categories(briefing);
  const priorities = all.filter(({ lead, live }) => lead.weight > 0 || live);
  return (priorities.length ? priorities : all).slice(0, TOP);
}

// Morning Board: versi terbaru. Rincian setiap temuan dibuka di panel baca, jadi papannya tidak memanjang.
export function createBoard({ onNeedCode, onLink, onUpdate, hold, reader, welcome, onVersion }) {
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
  const LIVE = 'Terkini dari VHP, di luar briefing resmi';
  // Angka utama dan satu konteks. Versi dari build lama belum punya angka utama, jadi kalimat pendeknya dipakai.
  const figureOf = (entry) => entry.lead && mark(el('p', { className: 'figure' }, el('strong', { textContent: entry.lead.value }), ' ', el('span', { textContent: placeOf(entry).unit })), 'utama');
  function contextOf(entry) {
    // "14 booking · data 22 Des · parsial" memakai bentuk status yang sama dengan laporannya.
    const dated = entry.lead && /^(.*?) · data .+? · (lengkap|parsial)(?:, (.+))?$/.exec(entry.context);
    return el('p', { className: 'context' }, ...(dated
      ? [el('span', { textContent: `${dated[1]}${dated[3] ? `, ${dated[3]}` : ''}` }), statusLabel({ status: dated[2], period: span(entry), synthetic: last.synthetic })]
      : [entry.lead ? entry.context : entry.headline]));
  }

  // Satu fungsi di panel memakai susunan laporan yang sama: angka utama dari temuan resminya, lalu semua temuan, tindakan,
  // grafik, tabel, dan sumber fungsi itu.
  const chartTable = (spec) => {
    const series = spec.measures.flatMap((measure) => measure.series);
    return { head: ['', ...series.map(({ label }) => label)], numeric: [false, ...series.map(() => true)], rows: spec.labels.map((label, row) => [label, ...series.map(({ shown: text }) => text[row] ?? null)]) };
  };
  function documentOf({ lead, others, live }) {
    const all = [lead, ...others, live].filter(Boolean);
    const name = (entry) => placeOf(entry).scope;
    const sections = all.flatMap((entry) => {
      const spec = last.charts?.[entry.topic];
      return [
        spec && { title: `Grafik ${name(entry)}`, chart: spec, ...chartTable(spec) },
        entry.figures.length > 0 && { title: `Angka ${name(entry)}`, head: ['Ukuran', 'Nilai'], numeric: [false, true], rows: entry.figures.map(({ label, value }) => [label, value]), note: entry.note },
        entry.table && { title: `Rincian ${name(entry)}`, head: entry.table.head, numeric: entry.table.head.map((_, at) => at > 0), rows: entry.table.rows },
      ].filter(Boolean);
    });
    const range = (entry) => (entry.period_start === entry.period_end ? dateLabel(entry.period_end) : `${dateLabel(entry.period_start)} sampai ${dateLabel(entry.period_end)}`);
    return {
      period: `${range(lead)} · ${lead.basis}`, kpis: lead.figures, sections, steps: [],
      findings: all.map((entry) => (entry === live ? `${LIVE}: ${entry.finding}` : entry.finding)),
      recommendations: all.filter(({ action }) => action).map(({ action, owner }) => [action, owner && `Pemilik: ${owner}.`].filter(Boolean).join(' ')),
      gaps: all.filter(({ stale_days: days }) => days).map((entry) => ({ title: `Kesegaran ${name(entry)}`, reason: `Data usang ${entry.stale_days} hari untuk tanggal briefing ini.` })),
      origins: all.map((entry) => ({ name: entry.source, scope: `${name(entry)}, ${entry.basis} ${range(entry)}`, status: entry.completeness, time: entry.source_time ? `${entry.time_label} ${entry.source_time}${entry.snapshot_version ? `, snapshot v${entry.snapshot_version}` : ''}` : null })),
    };
  }
  const versionRow = () => {
    const open = el('button', { type: 'button', className: 'link', textContent: 'Buka versi ini' });
    open.addEventListener('click', () => onVersion(last.id));
    return el('p', { className: 'edition' }, `Briefing resmi versi ${last.id}${last.synthetic ? ', data contoh' : ''}`, open);
  };
  function categoryView(id) {
    const now = () => categories(last).find(({ fn }) => fn.id === id);
    return { key: `papan:${id}`, name: 'Temuan',
      get subject() {
        const entry = now()?.lead;
        if (!entry) return null;
        const { fn, scope } = placeOf(entry);
        if (entry.topic === 'langsung') return { key: `fungsi:${fn.id}?`, module: fn.id, query: '', label: `${fn.name} · ${scope}` };
        return { key: `papan:${last.id}:${id}`, report: [last.id, RESULTS[entry.topic]].filter(Boolean).join('.'), label: `${fn.name} · ${scope} · briefing ${last.id}` };
      },
      draw() {
        const found = now();
        if (!found) return { title: 'Morning Board', content: [el('p', { textContent: 'Temuan ini tidak ada lagi di briefing terbaru.' })] };
        const { fn, lead } = found;
        const link = el('button', { type: 'button', className: 'retry', textContent: `Buka ${fn.name}` });
        link.addEventListener('click', () => onLink(lead, last));
        const document = documentOf(found);
        const body = reportBody(document);
        body.dataset.topic = lead.topic;
        return { title: fn.name, meta: [el('p', { textContent: placeOf(lead).scope }), statusLabel({ status: lead.completeness, period: document.period, synthetic: last.synthetic }), lead.stale_days && el('p', { className: 'stale', textContent: `Data usang ${lead.stale_days} hari` })], filters: [versionRow()], actions: [link],
          content: [document.kpis.length ? reportKpis(document) : contextOf(lead), body] };
      } };
  }
  const wholeView = { key: 'papan', name: 'Morning Board',
    get subject() { return { key: `papan:${last.id}`, report: last.id, label: `Morning Board · ${dateLabel(last.date)} · versi ${last.id}` }; },
    draw() {
      const rows = categories(last).map(({ fn, lead, others, live }) => {
        const row = el('button', { type: 'button', className: 'row tall' }, el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: fn.name }),
          ...[lead, ...others, live].filter(Boolean).map((entry) => el('span', { className: 'finding', textContent: `${placeOf(entry).scope}: ${entry === live ? `${LIVE}. ` : ''}${entry.headline}` }))));
        row.insertAdjacentHTML('beforeend', icon('arrow-right'));
        row.dataset.focus = fn.id;
        row.dataset.function = fn.id;
        row.addEventListener('click', () => reader.push(categoryView(fn.id)));
        return el('li', { className: 'item' }, row);
      });
      const detail = detailBar({ document: { period: `${dateLabel(last.date)} · tanggal briefing WITA`, kpis: [], sections: [], findings: [], recommendations: [], steps: [], gaps: last.gaps,
        origins: [...last.items, last.direct].filter(Boolean).map((entry) => ({ name: entry.source, scope: placeOf(entry).scope, status: entry.completeness, time: entry.source_time ? `${entry.time_label} ${entry.source_time}` : null })) } });
      return { title: 'Morning Board', meta: [el('p', { textContent: `Briefing ${dateLabel(last.date)}` }), el('p', { className: 'note', textContent: last.source_check })], filters: [versionRow()], content: [el('ul', { className: 'rows' }, ...rows), detail] };
    } };

  // Nama fungsinya adalah tombol; bidang di sekelilingnya ikut dapat ditekan.
  function item({ fn, lead, others, live }, main) {
    const open = mark(el('button', { type: 'button', textContent: fn.name }), 'judul');
    open.dataset.focus = 'temuan';
    open.setAttribute('aria-haspopup', 'dialog');
    open.addEventListener('click', () => reader.open(categoryView(fn.id), { from: () => board.querySelector(`[data-function="${fn.id}"]`) }));
    const told = lead.finding && meaningful([lead.finding], lead.figures).join(' '); // tanpa kalimat yang hanya mengulang angkanya
    const drawn = mini(lead.topic);
    // Temuan lain di fungsi yang sama cukup satu baris; angka terkini selalu disebut di luar briefing resmi.
    const also = [...others.map((entry) => [entry, placeOf(entry).scope.split(' · ')[0]]), ...(live ? [[live, LIVE]] : [])].map(([entry, name]) => {
      const line = el('p', { className: 'also' }, el('span', { textContent: name }), ...(entry.lead ? [figureOf(entry)] : [el('span', { textContent: entry.headline })]), ...(entry === live ? [contextOf(entry)] : []));
      line.dataset.topic = entry.topic;
      return line;
    });
    const card = el('section', { className: main ? 'board-main' : 'board-item' }, el('h3', {}, open), el('p', { className: 'scope', textContent: lead.topic === 'langsung' ? LIVE : placeOf(lead).scope }),
      ...(lead.lead ? [figureOf(lead)] : []), contextOf(lead), ...(drawn ? [drawn] : []), ...(told && !drawn ? [el('p', { className: 'told', textContent: told })] : []), ...(lead.action ? [el('p', { className: 'action', textContent: lead.action, title: lead.action })] : []), ...also);
    card.insertAdjacentHTML('beforeend', icon('arrow-right'));
    card.dataset.topic = lead.topic;
    card.dataset.function = fn.id;
    card.dataset.scope = `papan:${fn.id}`;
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
    const top = ranked(briefing);
    board.replaceChildren(
      ...(dated ? [el('p', { className: 'board-date' }, el('time', { dateTime: briefing.date, textContent: dateLabel(briefing.date) }), ...(briefing.synthetic ? [' · data contoh'] : []))] : []),
      ...(alert ? [el('p', { className: 'stale', textContent: alert })] : []),
      ...(top.length ? top.map((entry, at) => item(entry, at === 0)) : [el('p', { textContent: briefing.headline })]),
      all);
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
        const figure = board.querySelector(`:is(section, .also)[data-topic="${topic}"] > .figure strong`);
        if (figure) tick(figure, value, figure.textContent);
      }
      if (newer && root.offsetWidth) glow(root);
      welcome();
    },
    trouble(message) { if (board.hidden) status.textContent = message; },
    reset() { shown = ''; last = null; minis.clear(); board.hidden = true; board.replaceChildren(); board.dataset.id = ''; status.textContent = ''; },
  };
}

// Mengantar briefing: ambil sekali, isi halaman Koordinator, dan kabarkan setiap versi baru sekali.
export function createBriefing({ isReady, onBoard, onIssue, onPreparing, onTrouble, onNeedCode }) {
  let latest = null;
  let loadedAt = 0;
  let pending = null;

  function deliver(briefing) {
    if (store.get() === briefing.id) return;
    store.set(briefing.id);
    onIssue(briefing);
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
  function reset() { latest = null; }
  // Server hanya membaca sumber lagi bila harinya berganti atau pembacaan sebelumnya gagal.
  const check = () => {
    if (!latest || document.hidden || !isReady()) return;
    if (latest.official) load(false, true).catch(() => { /* dicoba lagi pada pemeriksaan berikutnya */ });
    else if (outdated()) start();
    else if (Date.now() - loadedAt > POLL_MS) load(false, true).catch(() => { /* dicoba lagi pada pemeriksaan berikutnya */ });
  };
  document.addEventListener('visibilitychange', check);
  setInterval(check, 60_000);
  return { start, load, reset, get latest() { return latest; } };
}
