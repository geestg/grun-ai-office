import { agentById } from '../shared/roster.js';
import { chart } from './chart.js';
import { briefLabel, clock, coverageLabel, downloads, el, facts, moment, office, report, shared, statusLabel } from './reports.js';
import { editionOf, moduleSubject, points, reportBody, reportKpis, reportSubject, summaryOf } from './report-layout.js';
import { archiveView, versionsView } from './archive.js';
import { AGENT_VIEW, ARCHIVE_VIEW, CARD_VIEW, FUNCTION_VIEW, FUNCTIONS, functionById, functionOfAgent, functionOfKind, pageHash, presetOf, REPORT_VIEW } from './functions.js';
import { functionView } from './modules.js';
import { createReader } from './reader.js';
import { createShelf } from './shelf.js';
import { icon } from './icons.js';
import { appear, createScroller, fade, glide, glow, growCharts, keep, measure, slide, stagger, swap, tick } from './motion.js';

export { clock };

// Halaman Koordinator, satu layar: Morning Board, area laporan utama, hasil setiap fungsi bisnis, dan arsip. Memilih
// fungsi atau versi arsip mengganti isi area laporan utama di tempat; laporan lengkapnya dibuka di panel baca yang tumbuh
// dari kartu itu, jadi halaman ini tidak memanjang dan tidak ada halaman per agen.
// Semua berasal dari versi tersimpan; hasil baru dari jadwal atau tugas agen muncul sendiri tanpa memindahkan posisi,
// fokus, atau rincian yang sedang terbuka.
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const LIMIT_MS = 20_000; // satu pemeriksaan yang macet tidak menahan pemeriksaan berikutnya
const WARM_MS = 900; // sesudah kedatangannya selesai
const READY_MS = 250; // isi yang sudah tersimpan di browser tampil bersama gerakannya
const MINI_ROWS = 3;
const TICKING = ['Booking', 'Room nights', 'Revenue booked', 'ADR'];
const $ = (id) => document.getElementById(id);
// Bagian yang menyusul saat isi kartunya berganti atau panelnya kembali.
const rest = (node) => { node.dataset.rest = ''; return node; };

const WITA = { timeZone: 'Asia/Makassar' };
const dayOf = (iso) => new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'long', year: 'numeric' });

// Laporan terbaru, hasil terakhir setiap fungsi bisnis menurut urutan tetapnya, dan fungsi yang belum punya hasil.
export function arrange({ reports, agents, functions = [] }) {
  // Laporan, angka, dan grafik ringkasannya dipilih backend. Hasil tanpa berkas laporan membawa kepalanya sendiri.
  const all = FUNCTIONS.map((fn) => {
    const brief = functions.find(({ id }) => id === fn.id)?.brief;
    const own = brief?.entry && { ...brief.entry, module: fn.id };
    return { fn, brief, entry: own || (brief && reports.find(({ id }) => id === brief.report)) || reports.find(({ kind }) => fn.kinds.includes(kind)) };
  });
  const reasonOf = ({ id, agents: names }) => functions.find((item) => item.id === id)?.reason
    || agents.filter(({ agent, reason }) => reason && names.includes(agent)).map(({ agent, reason }) => `${agentById(agent)?.name || agent}: ${reason}`).join(' ') || 'Belum ada hasil tersimpan.';
  return {
    latest: reports.find((entry) => entry.agent !== COORDINATOR) || null, // Morning Board punya tempat sendiri
    results: all.filter(({ entry }) => entry),
    waiting: all.filter(({ entry }) => !entry).map(({ fn }) => ({ fn, reason: reasonOf(fn) })),
  };
}

// Nilai lama setiap KPI yang boleh bergerak ke nilai barunya: metrik, properti, periode, dan satuannya sama.
export function moves(before, after) {
  const same = before && ['property', 'period', 'synthetic'].every((key) => before[key] === after[key]);
  if (!same) return new Map();
  return new Map(after.kpis.flatMap(({ label, value }) => {
    const old = before.kpis.find((kpi) => kpi.label === label)?.value;
    const [from, to] = [measure(old), measure(value)];
    return TICKING.includes(label) && from && to && from.unit === to.unit && from.value !== to.value ? [[label, old]] : [];
  }));
}

// Anak yang sudah berada di tempatnya tidak dilepas, jadi fokus dan posisinya bertahan.
function place(parent, nodes) {
  const wanted = new Set(nodes);
  for (const child of [...parent.children]) if (!wanted.has(child)) child.remove();
  nodes.forEach((node, at) => { if (parent.children[at] !== node) parent.insertBefore(node, parent.children[at] || null); });
}

export function createDesk({ onSubject, onNeedCode, onSeen, onAddress, onFeed, canLoad }) {
  const root = $('workspace');
  const main = $('desk-main');
  const board = $('board');
  const fresh = $('desk-fresh');
  const latestCard = $('desk-latest');
  const latestHolder = latestCard.lastElementChild;
  const latestTitle = $('latest-title');
  const latestBack = $('latest-back');
  const lists = [$('desk-agents'), $('desk-past')];
  const functionList = lists[0].querySelector('.rows');
  const scroller = createScroller(root, root.firstElementChild);
  const tall = matchMedia('(min-width: 1200px) and (min-height: 880px)'); // cukup tempat untuk lebih banyak baris grafik
  const narrow = matchMedia('(max-width: 900px)');
  let feed = null;
  let latest = null; // laporan yang sedang tampil di area laporan utama
  let chosen = null; // { fn } hasil satu fungsi, { id } satu versi arsip, atau null untuk laporan terbaru
  let newest = null; // ID laporan terbaru pada pemeriksaan sebelumnya
  let picking = 0;
  let trouble = '';
  let target = null; // tujuan alamat yang menunggu hasil agen dimuat

  // Yang tertutup panel baca tidak dapat difokus atau diklik.
  function cover() {
    main.inert = reader.shown;
    board.inert = reader.shown && (narrow.matches || document.body.classList.contains('asking'));
    document.body.classList.toggle('reading', reader.shown);
  }
  const reader = createReader({
    onChange({ view, silent }) {
      cover();
      fresh.hidden = true;
      if (!silent) onAddress(...(view?.address || cardAddress()));
    },
    onSubject: (subject) => onSubject(subject || cardSubject()),
  });

  // ---------- posisi baca (ponsel, tempat halaman ini menggulir) ----------
  // Isi yang bertambah di atas tidak menggeser baris yang sedang dilihat manajer.
  function hold(change) {
    const focused = root.contains(document.activeElement) ? document.activeElement : null;
    const lines = root.scrollTop > 0 ? [focused, ...root.querySelectorAll('.item, .board-item, .board-main, .sheet')]
      .filter(Boolean).map((node) => [node, node.getBoundingClientRect()]).filter(([, box]) => box.height && box.top >= 0 && box.top < innerHeight) : [];
    const scope = focused?.closest('[data-scope]')?.dataset.scope;
    change();
    const [anchor, was] = lines.find(([node]) => node.isConnected) || [];
    if (anchor) {
      const by = anchor.getBoundingClientRect().top - was.top;
      if (Math.abs(by) >= 1) scroller.jump(root.scrollTop + by);
    }
    if (focused && !focused.isConnected && scope && focused.dataset.focus) {
      root.querySelector(`[data-scope="${scope}"] [data-focus="${CSS.escape(focused.dataset.focus)}"]`)?.focus({ preventScroll: true });
    }
  }
  const reveal = (node) => scroller.glide(Math.max(root.scrollTop + node.getBoundingClientRect().top - 88, 0));

  // ---------- tampilan di panel baca ----------
  // Laporan tersimpan: versinya disebut di kepala, dan data terbaru fungsinya satu langkah dari sana.
  function reportView(entry) {
    const fn = functionOfKind(entry.kind);
    const latest = fn && el('a', { className: 'link', href: pageHash(FUNCTION_VIEW, fn.id), textContent: `Data terbaru ${fn.name}` });
    return { key: `laporan:${entry.id}`, name: 'Laporan', address: [REPORT_VIEW, entry.id], subject: reportSubject(entry), draw() {
      onSeen(`laporan:${entry.id}`);
      return { title: entry.title.split(' · ')[0], meta: [facts(entry), shared(coverageLabel(entry), 'status')],
        filters: [el('p', { className: 'edition' }, `Versi tersimpan ${editionOf(entry.id)}, terbit ${moment(entry.created_at)}`, latest)],
        actions: downloads(entry, onNeedCode), content: [reportKpis(entry)], later: contentOf(entry) };
    } };
  }
  async function contentOf({ id }) {
    try {
      return [reportBody(await report(id))];
    } catch (error) {
      if (error.code === 401) { onNeedCode(); return []; }
      const again = el('button', { type: 'button', className: 'retry', textContent: 'Coba lagi' });
      again.addEventListener('click', () => reader.renew(`laporan:${id}`));
      return [el('p', { className: 'note', textContent: error.message }), again];
    }
  }
  // Analisis satu fungsi bisnis dengan filternya sendiri, di panel yang sama untuk semua fungsi.
  let analysis = null;
  const createFunction = (fn, query) => {
    analysis = functionView({ fn, query, reader, onNeedCode, onAddress });
    return analysis;
  };
  function openFunction(fn, query = '', silent = false) {
    if (reader.shown && reader.key === `fungsi:${fn.id}`) { analysis.select(query); return; }
    reader.open(createFunction(fn, query), { from: () => rows.get(fn.id)?.button || idleRow.firstChild, silent });
  }
  function idleView() {
    return { key: 'agen', name: 'Fungsi', address: [AGENT_VIEW], draw: () => ({ title: 'Fungsi yang menunggu data', meta: [el('p', { className: 'note', textContent: 'Alasannya berasal dari status sumber dan izin yang tercatat di backend.' })],
      content: [el('dl', { className: 'idle' }, ...arrange(feed).waiting.map(({ fn, reason }) => {
        const open = el('button', { type: 'button', className: 'link', textContent: `Buka ${fn.name}` });
        open.dataset.focus = fn.id;
        open.addEventListener('click', () => reader.push(createFunction(fn, '')));
        return el('div', {}, el('dt', { textContent: fn.name }), el('dd', {}, el('p', { textContent: reason }), open));
      }))] }) };
  }
  const entries = () => feed?.reports || [];
  const fromArchive = () => $('desk-past');
  const pushReport = (entry) => reader.push(reportView(entry));
  const archive = (kind = '') => ({ ...archiveView({ entries, kind, onReport: pushReport,
    onGroup: (group) => reader.push({ ...versionsView({ entries, group, onReport: pushReport }), address: [ARCHIVE_VIEW] }) }), address: [ARCHIVE_VIEW] });

  const openLatest = (silent = false) => {
    if (!latest) return;
    reader.open(latest.module ? createFunction(functionById(latest.module), '') : reportView(latest), { from: () => latestCard, silent });
  };
  // ---------- area laporan utama ----------
  // Dokumen di balik satu hasil: laporan tersimpan, atau analisis fungsi yang tidak menerbitkan berkas laporan.
  const analyses = new Map();
  function documentOf(entry) {
    if (!entry.module) return report(entry.id);
    const key = `${entry.module} ${entry.created_at}`;
    if (!analyses.has(key)) analyses.set(key, office(`modules/${entry.module}`).then(({ document }) => document).catch((error) => { analyses.delete(key); throw error; }));
    return analyses.get(key);
  }
  const targetOf = (choice) => {
    const { latest: first, results } = arrange(feed);
    if (!choice) return first;
    return (choice.fn ? results.find(({ fn }) => fn.id === choice.fn)?.entry : feed.reports.find(({ id }) => id === choice.id)) || null;
  };
  const same = (a, b) => a?.id === b?.id && (!b?.module || a.created_at === b.created_at);
  const cardAddress = () => (chosen ? [CARD_VIEW, chosen.fn || chosen.id] : []);
  const cardSubject = () => {
    if (!chosen || !latest) return null;
    return latest.module ? moduleSubject(functionById(latest.module), '', { document: latest }) : reportSubject(latest);
  };
  function drawTitle() {
    const text = !chosen ? 'Laporan terbaru' : chosen.fn ? `Hasil ${functionById(chosen.fn).name}` : `Arsip, versi ${editionOf(chosen.id)}`;
    if (latestTitle.textContent !== text) latestTitle.textContent = text;
    latestBack.hidden = !chosen;
    if (!chosen) latestBack.lastElementChild.textContent = 'Laporan terbaru';
  }
  // Baris yang isinya sedang tampil di atas ditandai, apa pun cara membukanya.
  function drawMarks() {
    let found = null;
    for (const { item, button } of rows.values()) {
      const on = item.isConnected && item.dataset.report === latest?.id;
      if (on) { found = item; button.setAttribute('aria-current', 'true'); } else button.removeAttribute('aria-current');
    }
    slide(marker, found);
    shelf.show(latest?.id || '');
  }
  // Fungsi atau versi yang dipilih menggantikan isi kartu ini. Fokus tetap di barisnya, jadi baris berikutnya dapat
  // langsung dipilih.
  async function pick(choice, from = null) {
    const own = picking += 1;
    const entry = targetOf(choice);
    if (!entry) return;
    chosen = choice;
    onAddress(...cardAddress());
    if (!entry.module) onSeen(`laporan:${entry.id}`);
    const known = await Promise.race([documentOf(entry).catch(() => null), new Promise((go) => { setTimeout(go, READY_MS); })]);
    if (own !== picking || !feed) return;
    const held = latestCard.contains(document.activeElement);
    if (same(latest, entry)) { drawTitle(); glow(latestCard); }
    else glide(narrow.matches ? [] : lists, () => swap(latestCard, () => { drawTitle(); drawLatest(entry, { known, from }); }, from));
    drawMarks();
    onSubject(cardSubject());
    if (held) latestHolder.querySelector('[data-focus=baca]')?.focus({ preventScroll: true });
    if (!from) return;
    if (narrow.matches) reveal(latestCard); else keep(from.closest('.rows'), from.closest('.item'));
  }
  latestBack.addEventListener('click', () => pick(null));

  // `known` isi yang sudah terbaca; tanpa itu grafiknya menyusul. `from` baris asalnya.
  function drawLatest(entry, { known = null, from = null } = {}) {
    const moved = moves(latest, entry);
    const settled = latest && entry && latest.kind === entry.kind && latest.property === entry.property && latest.period === entry.period && latest.status !== entry.status;
    // Versi lain untuk cakupan yang sama meneruskan grafiknya, jadi batangnya bergerak dari nilai lama.
    const held = latest && entry && latest.kind === entry.kind && latest.property === entry.property && latestHolder.querySelector('.visual');
    latest = entry;
    latestCard.classList.toggle('pick', Boolean(entry));
    if (!entry) {
      latestHolder.replaceChildren(el('p', { textContent: 'Belum ada laporan tersimpan. Laporan pertama terbit pada jadwal pemeriksaan berikutnya.' }));
      return;
    }
    const read = el('button', { type: 'button', className: 'retry', innerHTML: icon('arrow-right') });
    read.prepend('Baca laporan');
    read.dataset.focus = 'baca';
    read.setAttribute('aria-haspopup', 'dialog');
    read.addEventListener('click', () => openLatest());
    if (held) { delete held.dataset.share; delete held.dataset.rest; } // tetap di tempatnya
    const visual = held || rest(shared(el('div', { className: 'visual' }), 'grafik'));
    const card = entry.module ? { ...entry, files: `modules/${entry.module}` } : entry;
    const kpis = reportKpis(entry, moved);
    for (const figure of kpis?.children || []) {
      rest(figure);
      if (from?.dataset.kpi === figure.firstChild.textContent) shared(figure.lastChild, 'utama'); // angka di barisnya berpindah ke sini
    }
    const article = el('article', { className: 'report' },
      el('header', {}, el('div', {}, shared(el('h3', { textContent: entry.title.split(' · ')[0] }), 'judul'), el('div', { className: 'reader-meta' }, rest(facts(entry)), rest(shared(coverageLabel(entry), 'status')))), rest(el('div', { className: 'report-actions' }, ...downloads(card, onNeedCode), read))),
      kpis, el('div', { className: 'stage' }, visual, rest(points(summaryOf({ findings: entry.findings || [], recommendations: [], kpis: entry.kpis })))));
    article.dataset.report = entry.id;
    latestHolder.replaceChildren(article);
    if (known) { if (held) visual.getBoundingClientRect(); lay(known); } else preview();
    if (settled && !from) fade(article.querySelector('.data-status')); // Parsial menjadi Lengkap, atau sebaliknya
  }
  // Kartunya memuat susunan yang sama dengan panelnya: grafik utama, temuan, dan rekomendasi. Grafik lain ada di panel.
  async function preview() {
    const entry = latest;
    if (!entry) return;
    const found = await documentOf(entry).catch(() => null);
    if (latest === entry) lay(found);
  }
  function lay(found) {
    const visual = latestHolder.querySelector('.visual');
    if (!visual) return;
    const lead = found?.sections.find((section) => section.chart);
    visual.closest('.stage').classList.toggle('plain', !lead);
    if (found) latestHolder.querySelector('.summary').replaceChildren(...points(summaryOf(found)).childNodes);
    if (!lead) { visual.replaceChildren(); return; }
    const figure = visual.querySelector('.chart');
    if (figure && visual.dataset.section === lead.title && visual.dataset.tall === String(tall.matches) && figure.renew(lead.chart)) return;
    visual.dataset.section = lead.title;
    visual.dataset.tall = tall.matches;
    visual.replaceChildren(chart(lead.chart, { limit: tall.matches ? 10 : 5, onPick: () => openLatest() }));
    if (root.clientHeight && greeted.has('laporan')) growCharts(visual, null);
  }
  tall.addEventListener('change', preview);
  // Kartunya sendiri adalah tombol yang besar; tombol di dalamnya tetap bekerja sendiri.
  latestCard.addEventListener('click', (e) => { if (!e.target.closest('button, a') && !getSelection().toString()) openLatest(); });

  // ---------- hasil per fungsi ----------
  // Satu baris per fungsi: nama dan kelengkapannya, satu angka utama, dan satu grafik kecil dari ChartSpec yang sama.
  const rows = new Map();
  const marker = el('li', { className: 'marker', ariaHidden: 'true', hidden: true });
  let drawn = false;
  function createRow(fn) {
    const button = el('button', { type: 'button', className: 'row glance' },
      el('span', { className: 'row-text' }, shared(el('span', { className: 'row-title', textContent: fn.name }), 'judul'), shared(el('span', { className: 'row-status' }), 'status')),
      el('span', { className: 'row-kpi' }, shared(el('b'), 'utama'), el('small')), shared(el('span', { className: 'row-chart' }), 'grafik'));
    button.dataset.focus = 'baris';
    button.setAttribute('aria-controls', 'desk-latest');
    button.addEventListener('click', () => pick({ fn: fn.id }, button));
    // Isinya disiapkan saat barisnya didekati, jadi grafiknya ikut berpindah bersama namanya.
    const prepare = () => { const entry = feed && targetOf({ fn: fn.id }); if (entry) documentOf(entry).catch(() => {}); };
    for (const type of ['pointerenter', 'focus']) button.addEventListener(type, prepare);
    const item = el('li', { className: 'item' }, button);
    item.dataset.function = fn.id;
    item.dataset.scope = `fungsi:${fn.id}`;
    return { item, button };
  }
  const idleRow = el('li', { className: 'item' }, el('button', { type: 'button', className: 'row quiet', innerHTML: icon('arrow-right') }));
  idleRow.firstChild.prepend(shared(el('span', { className: 'row-text' }), 'judul'));
  idleRow.firstChild.addEventListener('click', () => reader.open(idleView(), { from: () => idleRow.firstChild }));
  function drawBrief(row, fn, entry, brief) {
    const [side, value, label, figure] = ['.row-status', '.row-kpi b', '.row-kpi small', '.row-chart'].map((name) => row.button.querySelector(name));
    const { kpi, chart: spec } = brief || {};
    const scope = [entry.property, entry.period, kpi?.label].join('|');
    side.replaceChildren(briefLabel(entry));
    // Angka hanya bergulir bila yang diukur sama dan nilainya memang berubah.
    if (kpi && row.scope === scope && row.value !== kpi.value && root.clientHeight) tick(value, row.value, kpi.value); else if (row.value !== kpi?.value || row.scope !== scope) value.textContent = kpi?.value ?? '';
    label.textContent = label.title = kpi?.label ?? '';
    if (kpi?.of) row.button.dataset.kpi = kpi.of; else delete row.button.dataset.kpi;
    if (!spec) figure.replaceChildren(); else if (!figure.firstChild?.renew(spec)) figure.replaceChildren(chart(spec, { mini: true, limit: MINI_ROWS }));
    row.button.ariaLabel = [fn.name, kpi && `${kpi.label} ${kpi.value}`, statusLabel(entry).textContent].filter(Boolean).join('. ');
    row.item.dataset.report = entry.id;
    Object.assign(row, { scope, value: kpi?.value });
  }
  function drawFunctions() {
    const { results, waiting } = arrange(feed);
    const visible = drawn && root.clientHeight > 0;
    $('desk-agents').querySelector('.count').textContent = results.length;
    const added = [];
    const renewed = [];
    const items = results.map(({ fn, entry, brief }) => {
      if (!rows.has(fn.id)) { rows.set(fn.id, createRow(fn)); added.push(rows.get(fn.id).item); }
      const row = rows.get(fn.id);
      const stamp = JSON.stringify([entry.id, entry.status, entry.period, brief]);
      if (row.stamp === stamp) return row.item;
      if (row.stamp && row.item.dataset.report !== entry.id) renewed.push(row.item);
      drawBrief(row, fn, entry, brief);
      row.stamp = stamp;
      return row.item;
    });
    idleRow.querySelector('.row-text').textContent = `${waiting.length} fungsi menunggu data`;
    place(functionList, [marker, ...items, ...(waiting.length ? [idleRow] : [])]);
    if (visible) { for (const item of added) appear(item); for (const item of [...added, ...renewed]) glow(item); }
  }

  // ---------- arsip ----------
  const shelf = createShelf({
    onPick: (entry, from) => pick({ id: entry.id }, from),
    onSearch: (kind) => reader.open(archive(kind), { from: fromArchive }),
  });

  // ---------- kedatangan ----------
  // Sekali per pemuatan halaman: papan, laporan, angkanya, lalu daftar. Bagian yang datanya datang belakangan menyusul sendiri.
  const greeted = new Set();
  function greet(name, nodes, delay = 0) {
    if (greeted.has(name) || !root.clientHeight || !nodes.length) return;
    greeted.add(name);
    stagger(nodes, { delay });
  }
  function welcome() {
    greet('papan', [...board.querySelectorAll('#board-title, .board-date, .board-main, .board-item, .board-foot')]);
    if (!feed) return;
    greet('laporan', [...latestHolder.querySelectorAll('header, .visual, .kpis > div, .summary')], 0.08);
    if (!greeted.has('daftar') && root.clientHeight) setTimeout(() => { if (root.clientHeight && !reader.shown) reader.warm(); }, WARM_MS);
    if (!greeted.has('daftar') && root.clientHeight) shelf.greet();
    greet('daftar', [...main.querySelectorAll('.list .item')], 0.26);
    if (!greeted.has('grafik') && latestHolder.querySelector('.plot') && root.clientHeight) { greeted.add('grafik'); growCharts(latestHolder, null); }
  }

  // ---------- alamat ----------
  // Tautan dari notifikasi, percakapan, kantor, atau alamat lama membuka tampilannya di panel.
  function visit(view, id, query) {
    if (view === FUNCTION_VIEW) { openFunction(functionById(id), query, true); return; }
    if (view === AGENT_VIEW && id) {
      const fn = functionOfAgent(id);
      if (fn) { openFunction(fn, presetOf(id), true); return; }
      // Reporting Desk menerbitkan laporan yang diminta; hasilnya laporan khusus terakhir, atau arsipnya.
      const published = feed.reports.find(({ scheduled }) => scheduled === false);
      if (published) reader.open(reportView(published), { from: fromArchive, silent: true });
      else reader.open(archive(), { from: fromArchive, silent: true });
    } else if (view === AGENT_VIEW) {
      reader.close({ silent: true });
      reveal($('desk-agents'));
      glow($('desk-agents'));
    } else if (view === CARD_VIEW) { // fungsi tanpa data menjelaskan alasannya di panel
      if (functionById(id)) openFunction(functionById(id), '', true); else visitOld(id);
    } else if (view === ARCHIVE_VIEW) reader.open(archive(), { from: fromArchive, silent: true });
    else if (view === REPORT_VIEW) {
      const entry = feed.reports.find((item) => item.id === id);
      const result = arrange(feed).results.find((found) => found.entry.id === id);
      if (id === latest?.id) openLatest(true);
      else if (entry) reader.open(reportView(entry), { from: () => rows.get(result?.fn.id)?.button || fromArchive(), silent: true });
      else visitOld(id);
    }
  }
  // Versi yang sudah keluar dari daftar masih dapat dibuka dari tautannya.
  async function visitOld(id) {
    const key = `laporan:${id}`;
    const wait = { key, name: 'Laporan', draw: () => ({ title: 'Memuat laporan…' }) };
    reader.open(wait, { from: fromArchive, silent: true });
    let shown;
    try {
      const card = await report(id);
      shown = reportView({ ...card, agent: COORDINATOR, scheduled: false, missing: card.gaps.length, source: [...new Set(card.origins.map((origin) => origin.name))].join(', ') });
    } catch (error) {
      if (error.code === 401) { onNeedCode(); return; }
      shown = { draw: () => ({ title: 'Laporan tidak dapat dibuka', content: [el('p', { textContent: error.message })] }) };
    }
    wait.draw = shown.draw;
    reader.renew(key);
  }

  // ---------- pembaruan ----------
  function headline() {
    $('desk-date').textContent = new Date().toLocaleDateString('id-ID', { ...WITA, weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
    const text = [feed?.checked_at ? `Sumber terakhir diperiksa ${moment(feed.checked_at)}` : feed && 'Waktu pemeriksaan sumber belum tersedia', trouble].filter(Boolean).join(' · ');
    if ($('desk-status').textContent !== text) $('desk-status').textContent = text;
  }
  function refresh() {
    if (chosen && !targetOf(chosen)) chosen = null; // versinya sudah keluar dari daftar
    const next = targetOf(chosen);
    drawTitle();
    // Yang dipilih manajer tetap tampil; laporan yang lebih baru menunggu di tombol kembalinya.
    const first = arrange(feed).latest?.id;
    if (chosen && newest && first !== newest && first !== next.id) { latestBack.lastElementChild.textContent = 'Tampilkan laporan baru'; glow(latestBack); }
    newest = first;
    if (same(latest, next) && latestHolder.querySelector('.report, p')) {
      // Laporannya sama; hanya waktu pemeriksaannya yang bisa berubah.
      if (!next || next.checked_at === latest.checked_at) return;
      latest = next;
      latestHolder.querySelector('.facts')?.replaceWith(rest(facts(next)));
      return;
    }
    const replaced = latest && next;
    const reading = replaced && !latest.module && reader.key === `laporan:${latest.id}`; // yang sedang dibaca tetap terbuka
    drawLatest(next);
    if (reading) fresh.hidden = false;
    else if (replaced && root.clientHeight) glow(latestCard);
  }
  function draw() {
    if (!feed) {
      latestHolder.replaceChildren(el('p', { textContent: trouble ? `${trouble[0].toUpperCase()}${trouble.slice(1)}.` : 'Memuat hasil agen…' }));
      // Analisis satu fungsi membaca datanya sendiri, jadi tautannya tetap terbuka walaupun daftar laporannya gagal.
      const fn = trouble && root.clientHeight && target && (target[0] === FUNCTION_VIEW ? functionById(target[1]) : target[0] === AGENT_VIEW && functionOfAgent(target[1]));
      if (fn) { const [view, id, query] = target; target = null; visit(view, id, query); }
      return;
    }
    // Alamat kartu langsung menampilkan isinya, tanpa didahului laporan terbaru.
    if (target?.[0] === CARD_VIEW && root.clientHeight) {
      const choice = functionById(target[1]) ? { fn: target[1] } : { id: target[1] };
      if (targetOf(choice)) { reader.close({ silent: true }); chosen = choice; target = null; picking += 1; }
    }
    hold(() => { refresh(); drawFunctions(); shelf.draw(feed); drawMarks(); });
    if (chosen && !reader.shown) onSubject(cardSubject());
    drawn = true;
    reader.refresh();
    if (target && root.clientHeight) {
      const [view, id, query] = target;
      target = null;
      for (const part of ['papan', 'laporan', 'daftar']) greeted.add(part); // tujuannya langsung dibuka
      visit(view, id, query);
    }
    welcome();
  }

  let running = null;
  let again = false; // hasil baru terbit saat pemeriksaan sebelumnya masih berjalan
  let stamp = '';
  function load() {
    if (!canLoad()) return Promise.resolve();
    if (running) { again = true; return running; }
    root.dataset.checking = 'true'; // tanda pemeriksaan hanya tampil selama permintaannya berjalan
    running = office('feed', 'json', AbortSignal.timeout(LIMIT_MS)).then((found) => {
      feed = found;
      trouble = '';
      onFeed();
      headline();
      // Data yang sama tidak menggambar apa pun, jadi angkanya juga tidak bergerak lagi.
      const next = JSON.stringify([dayOf(new Date()), found.reports, found.agents, found.functions, found.archive]);
      if (next === stamp && !target) return;
      stamp = next;
      draw();
    }).catch((error) => {
      if (error.code === 401) { onNeedCode(); return; }
      trouble = [404, 503].includes(error.code) ? 'hasil agen belum tersedia di server ini' : 'hasil terbaru belum dapat dimuat';
      headline();
      if (!feed) draw();
    }).finally(() => { running = null; delete root.dataset.checking; if (again) { again = false; load(); } });
    return running;
  }
  fresh.addEventListener('click', () => { fresh.hidden = true; openLatest(); });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  setInterval(() => { if (!document.hidden) load(); }, POLL_MS);

  return {
    load,
    hold,
    reader,
    welcome,
    cover,
    // Keputusan manager tampil di bawah rekomendasinya begitu tercatat.
    renew() {
      if (reader.key.startsWith('fungsi:')) analysis?.reload();
      else if (reader.key.startsWith('laporan:')) reader.renew(reader.key);
    },
    get feed() { return feed; },
    show(view = '', id = '', query = '') {
      headline();
      target = view ? [view, id, query] : null;
      if (!view) {
        reader.close({ silent: true });
        scroller.jump(0);
        if (chosen && feed) pick(null); else chosen = null;
      }
      if (!feed || target) draw(); else welcome();
      load();
    },
    reset() {
      reader.close({ silent: true, instant: true });
      feed = latest = target = analysis = chosen = newest = null;
      picking += 1;
      stamp = '';
      drawn = false;
      rows.clear(); analyses.clear(); greeted.clear();
      shelf.reset();
      drawTitle();
      fresh.hidden = true;
      latestCard.classList.remove('pick');
      for (const holder of [latestHolder, functionList]) holder.replaceChildren();
      for (const count of main.querySelectorAll('.count')) count.textContent = '';
    },
  };
}
