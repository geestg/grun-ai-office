import { agentById } from '../shared/roster.js';
import { chart } from './chart.js';
import { body, briefLabel, briefs, clock, coverageLabel, downloads, el, facts, figures, meaningful, moment, office, report, shared } from './reports.js';
import { archiveView, functionsOf, versionsView } from './archive.js';
import { AGENT_VIEW, ARCHIVE_VIEW, FUNCTION_VIEW, FUNCTIONS, functionById, functionOfAgent, functionOfKind, pageHash, presetOf, REPORT_VIEW } from './functions.js';
import { functionView } from './modules.js';
import { createReader } from './reader.js';
import { icon } from './icons.js';
import { appear, createScroller, fade, glow, growCharts, measure, stagger, tick } from './motion.js';

export { clock };

// Halaman Koordinator, satu layar: Morning Board, laporan terbaru, hasil setiap fungsi bisnis, dan arsip. Rinciannya
// dibuka di panel baca yang tumbuh dari kartunya, jadi halaman ini tidak memanjang dan tidak ada halaman per agen.
// Semua berasal dari versi tersimpan; hasil baru dari jadwal atau tugas agen muncul sendiri tanpa memindahkan posisi,
// fokus, atau rincian yang sedang terbuka.
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const LIMIT_MS = 20_000; // satu pemeriksaan yang macet tidak menahan pemeriksaan berikutnya
const KINDS_SHOWN = 5;
const FINDINGS = 3;
const CHARTS = 4; // pilihan grafik di kartu; sisanya di panel
const WARM_MS = 900; // sesudah kedatangannya selesai
const KEY_SEEN = 'grun-ai-office.results.v1';
const TICKING = ['Booking', 'Room nights', 'Revenue booked', 'ADR'];
const $ = (id) => document.getElementById(id);

const WITA = { timeZone: 'Asia/Makassar' };
const dayOf = (iso) => new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'long', year: 'numeric' });

// Laporan terbaru, hasil terakhir setiap fungsi bisnis menurut urutan tetapnya, dan fungsi yang belum punya hasil.
export function arrange({ reports, agents, functions = [] }) {
  const all = FUNCTIONS.map((fn) => ({ fn, entry: reports.find(({ kind }) => fn.kinds.includes(kind)) }));
  const reasonOf = ({ id, agents: names }) => functions.find((item) => item.id === id)?.reason
    || agents.filter(({ agent, reason }) => reason && names.includes(agent)).map(({ agent, reason }) => `${agentById(agent)?.name || agent}: ${reason}`).join(' ') || 'Belum ada hasil tersimpan.';
  return {
    latest: reports.find((entry) => entry.agent !== COORDINATOR) || null, // Morning Board punya tempat sendiri
    results: all.filter(({ entry }) => entry),
    waiting: all.filter(({ entry }) => !entry).map(({ fn }) => ({ fn, reason: reasonOf(fn) })),
  };
}

// Hasil agen yang terbit setelah kunjungan terakhir, satu yang terbaru per agen.
export function news(reports, seen) {
  const found = new Map();
  for (const entry of reports) if (entry.agent !== COORDINATOR && entry.created_at > seen && !found.has(entry.agent)) found.set(entry.agent, entry);
  return [...found.values()];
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

export function createDesk({ onAsk, onNeedCode, onNews, onSeen, onAddress, onFeed, canLoad }) {
  const root = $('workspace');
  const main = $('desk-main');
  const board = $('board');
  const fresh = $('desk-fresh');
  const latestCard = $('desk-latest');
  const latestHolder = latestCard.lastElementChild;
  const functionList = $('desk-agents').querySelector('.rows');
  const kindList = $('desk-past').querySelector('.rows');
  const scroller = createScroller(root, root.firstElementChild);
  const tall = matchMedia('(min-width: 1200px) and (min-height: 880px)'); // cukup tempat untuk lebih banyak baris grafik
  const narrow = matchMedia('(max-width: 900px)');
  let feed = null;
  let latest = null; // laporan yang sedang tampil sebagai laporan terbaru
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
      if (!silent) onAddress(...(view?.address || []));
    },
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

  // ---------- isi laporan ----------
  function askAbout(entry) {
    const ask = el('button', { type: 'button', className: 'retry', textContent: 'Tanya atau revisi' });
    ask.dataset.focus = 'tanya';
    ask.addEventListener('click', () => onAsk(entry, ask));
    return ask;
  }

  // ---------- tampilan di panel baca ----------
  function reportView(entry, pick) {
    const fn = functionOfKind(entry.kind);
    return { key: `laporan:${entry.id}`, name: 'Laporan', address: [REPORT_VIEW, entry.id], draw() {
      onSeen(`laporan:${entry.id}`);
      return { title: entry.title, meta: [shared(coverageLabel(entry), 'status'), facts(entry, fn?.name)],
        actions: [...downloads(entry, onNeedCode), askAbout(entry), fn && el('a', { className: 'link', href: pageHash(FUNCTION_VIEW, fn.id), textContent: `Buka ${fn.name}` })], content: [figures(entry)], later: contentOf(entry.id, pick) };
    } };
  }
  async function contentOf(id, pick) {
    try {
      return [body(await report(id), pick)];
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
    analysis = functionView({ fn, query, reader, onNeedCode, onAddress, ask: askAbout, entries, onReport: pushReport,
      onArchive: () => reader.push(archive(`fungsi:${fn.id}`)) });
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

  const openLatest = (silent = false, pick) => { if (latest) reader.open(reportView(latest, pick), { from: () => latestCard, silent }); };
  // ---------- laporan terbaru ----------
  function drawLatest(entry) {
    const from = moves(latest, entry);
    const settled = latest && entry && latest.kind === entry.kind && latest.property === entry.property && latest.period === entry.period && latest.status !== entry.status;
    // Versi baru untuk cakupan yang sama meneruskan grafiknya, jadi batangnya bergerak dari nilai lama.
    const held = latest && entry && latest.kind === entry.kind && latest.property === entry.property && latestHolder.querySelector('.visual');
    latest = entry;
    latestCard.classList.toggle('pick', Boolean(entry));
    if (!entry) {
      latestHolder.replaceChildren(el('p', { textContent: 'Belum ada laporan tersimpan. Laporan pertama terbit pada jadwal pemeriksaan berikutnya.' }));
      return;
    }
    const read = el('button', { type: 'button', className: 'retry primary', innerHTML: icon('arrow-right') });
    read.prepend('Baca laporan');
    read.dataset.focus = 'baca';
    read.setAttribute('aria-haspopup', 'dialog');
    read.addEventListener('click', () => openLatest());
    const points = meaningful(entry.findings || [], entry.kpis).slice(0, FINDINGS);
    const glance = el('div', { className: 'glance' }, points.length > 0 && el('ul', {}, ...points.map((textContent) => el('li', { textContent, title: textContent }))));
    const rest = (node) => { if (node) node.dataset.rest = ''; return node; };
    const visual = held || rest(el('div', { className: 'visual' }));
    const article = el('article', { className: 'report' }, el('header', {}, shared(el('h3', { textContent: entry.title }), 'judul'), shared(coverageLabel(entry), 'status')), rest(facts(entry)),
      el('div', { className: 'stage' }, visual, el('div', { className: 'aside' }, figures(entry, from), rest(glance), rest(el('div', { className: 'report-actions' }, read, ...downloads(entry, onNeedCode), askAbout(entry))))));
    article.dataset.report = entry.id;
    latestHolder.replaceChildren(article);
    preview();
    if (settled) fade(article.querySelector('.data-status')); // Parsial menjadi Lengkap, atau sebaliknya
  }
  // Grafik laporan adalah isi utama kartunya. Laporan dengan beberapa grafik punya pilihan di atasnya.
  async function preview() {
    const visual = latestHolder.querySelector('.visual');
    if (!visual) return;
    const { id } = latest;
    const found = await report(id).catch(() => null);
    if (latest?.id !== id || !visual.isConnected) return;
    const charted = (found?.sections || []).filter((section) => section.chart).slice(0, CHARTS);
    visual.closest('.stage').classList.toggle('plain', !charted.length);
    const [advice] = found?.recommendations || [];
    if (advice && !latestHolder.querySelector('.advice')) latestHolder.querySelector('.aside .report-actions').before(el('div', { className: 'advice' }, el('strong', { textContent: 'Rekomendasi' }), el('p', { textContent: advice })));
    if (!charted.length) { visual.replaceChildren(); return; }
    const tabs = el('div', { className: 'measures', role: 'group', ariaLabel: 'Grafik laporan' });
    let shown = Math.max(charted.findIndex(({ title }) => title === visual.dataset.section), 0);
    const draw = () => {
      const { title, chart: spec } = charted[shown];
      const figure = visual.querySelector('.chart');
      if (figure && visual.dataset.section === title && visual.dataset.tall === String(tall.matches) && figure.renew(spec)) {
        visual.querySelector('.measures[aria-label="Grafik laporan"]')?.remove();
        if (charted.length > 1) visual.prepend(tabs);
        return false;
      }
      visual.dataset.section = title;
      visual.dataset.tall = tall.matches;
      visual.replaceChildren(...(charted.length > 1 ? [tabs] : []), chart(spec, { limit: tall.matches ? 10 : 5, onPick: (row) => openLatest(false, [title, row]) }));
      return true;
    };
    tabs.append(...(charted.length > 1 ? charted.map(({ title }, at) => {
      const button = el('button', { type: 'button', textContent: title, ariaPressed: String(at === shown) });
      button.addEventListener('click', () => {
        shown = at;
        [...tabs.children].forEach((other, index) => { other.ariaPressed = String(index === at); });
        draw();
        growCharts(visual, null);
      });
      return button;
    }) : []));
    if (draw() && root.clientHeight && greeted.has('laporan')) growCharts(visual, null);
  }
  tall.addEventListener('change', preview);
  // Kartunya sendiri adalah tombol yang besar; tombol di dalamnya tetap bekerja sendiri.
  latestCard.addEventListener('click', (e) => { if (!e.target.closest('button, a') && !getSelection().toString()) openLatest(); });

  // ---------- hasil per fungsi ----------
  const rows = new Map();
  let drawn = false;
  function createRow(fn) {
    const button = el('button', { type: 'button', className: 'row' }, el('span', { className: 'row-text' }, shared(el('span', { className: 'row-title', textContent: fn.name }), 'judul'), el('span', { className: 'finding' })), el('span', { className: 'row-side' }));
    button.insertAdjacentHTML('beforeend', icon('arrow-right'));
    button.dataset.focus = 'baris';
    button.setAttribute('aria-haspopup', 'dialog');
    button.addEventListener('click', () => openFunction(fn));
    const item = el('li', { className: 'item' }, button);
    item.dataset.function = fn.id;
    item.dataset.scope = `fungsi:${fn.id}`;
    return { item, button };
  }
  const idleRow = el('li', { className: 'item' }, el('button', { type: 'button', className: 'row quiet', innerHTML: icon('arrow-right') }));
  idleRow.firstChild.prepend(shared(el('span', { className: 'row-text' }), 'judul'));
  idleRow.firstChild.addEventListener('click', () => reader.open(idleView(), { from: () => idleRow.firstChild }));
  function drawFunctions() {
    const { results, waiting } = arrange(feed);
    const visible = drawn && root.clientHeight > 0;
    $('desk-agents').querySelector('.count').textContent = results.length;
    const lines = briefs(results.map(({ entry }) => entry));
    const added = [];
    const renewed = [];
    const items = results.map(({ fn, entry }) => {
      const brief = lines.get(entry.id);
      if (!rows.has(fn.id)) { rows.set(fn.id, createRow(fn)); added.push(rows.get(fn.id).item); }
      const { item, button } = rows.get(fn.id);
      if (item.dataset.report !== entry.id) {
        if (item.dataset.report) renewed.push(item);
        item.dataset.report = entry.id;
        button.querySelector('.row-side').replaceChildren(briefLabel(entry));
      }
      const line = button.querySelector('.finding');
      if (line.textContent !== brief) line.textContent = line.title = brief;
      return item;
    });
    idleRow.querySelector('.row-text').textContent = `${waiting.length} fungsi menunggu data`;
    place(functionList, waiting.length ? [...items, idleRow] : items);
    if (visible) { for (const item of added) appear(item); for (const item of [...added, ...renewed]) glow(item); }
  }

  // ---------- arsip: satu baris per fungsi, selebihnya di panel ----------
  const kindRows = new Map();
  function drawPast() {
    $('desk-past').querySelector('.count').textContent = feed.reports.length;
    place(kindList, functionsOf(feed.reports).slice(0, KINDS_SHOWN).map(({ id: kind, name, properties, total }) => {
      if (!kindRows.has(kind)) {
        const made = el('button', { type: 'button', className: 'row slim' }, el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: name }), el('span', { className: 'finding' })), el('span', { className: 'versions' }, el('b'), ' versi'));
        made.insertAdjacentHTML('beforeend', icon('arrow-right'));
        made.dataset.focus = kind;
        made.setAttribute('aria-haspopup', 'dialog');
        made.addEventListener('click', () => reader.open(archive(functionById(kind) ? `fungsi:${kind}` : kind), { from: () => kindRows.get(kind)?.firstChild }));
        const item = el('li', { className: 'item' }, made);
        item.dataset.scope = `arsip:${kind}`;
        kindRows.set(kind, item);
      }
      const item = kindRows.get(kind);
      const count = item.querySelector('b');
      const before = count.textContent;
      const where = properties.length > 1 ? `${properties.length} cakupan` : properties[0];
      item.querySelector('.finding').textContent = item.querySelector('.finding').title = where;
      if (before !== String(total)) { if (before && root.clientHeight) tick(count, before, String(total)); else count.textContent = total; }
      return item;
    }));
    $('past-open').hidden = !feed.reports.length;
  }
  $('past-open').addEventListener('click', () => reader.open(archive(), { from: fromArchive }));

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
    greet('laporan', [...latestHolder.querySelectorAll('header, .facts, .visual, .kpis > div, .glance, .report-actions')], 0.08);
    if (!greeted.has('daftar') && root.clientHeight) setTimeout(() => { if (root.clientHeight && !reader.shown) reader.warm(); }, WARM_MS);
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
    const next = arrange(feed).latest;
    if (next?.id === latest?.id && latestHolder.childElementCount) {
      // Laporannya sama; hanya waktu pemeriksaannya yang bisa berubah.
      if (!next || next.checked_at === latest.checked_at) return;
      latest = next;
      latestHolder.querySelector('.facts').replaceWith(facts(next));
      return;
    }
    const replaced = latest && next;
    const reading = replaced && reader.key === `laporan:${latest.id}`; // yang sedang dibaca tetap terbuka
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
    hold(() => { refresh(); drawFunctions(); drawPast(); });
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

  function tell(reports) {
    let seen = '';
    try { seen = localStorage.getItem(KEY_SEEN) || ''; } catch { /* tanpa catatan, bubble muncul lagi pada kunjungan berikutnya */ }
    const found = news(reports, seen);
    if (reports[0]) try { localStorage.setItem(KEY_SEEN, reports[0].created_at); } catch { /* abaikan */ }
    if (found.length) onNews(found);
  }
  let running = null;
  let stamp = '';
  function load() {
    if (!canLoad()) return Promise.resolve();
    root.dataset.checking = 'true'; // tanda pemeriksaan hanya tampil selama permintaannya berjalan
    running ??= office('feed', 'json', AbortSignal.timeout(LIMIT_MS)).then((found) => {
      feed = found;
      trouble = '';
      onFeed();
      tell(found.reports);
      headline();
      // Data yang sama tidak menggambar apa pun, jadi angkanya juga tidak bergerak lagi.
      const next = JSON.stringify([dayOf(new Date()), found.reports, found.agents, found.functions]);
      if (next === stamp && !target) return;
      stamp = next;
      draw();
    }).catch((error) => {
      if (error.code === 401) { onNeedCode(); return; }
      trouble = [404, 503].includes(error.code) ? 'hasil agen belum tersedia di server ini' : 'hasil terbaru belum dapat dimuat';
      headline();
      if (!feed) draw();
    }).finally(() => { running = null; delete root.dataset.checking; });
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
    get feed() { return feed; },
    show(view = '', id = '', query = '') {
      headline();
      target = view ? [view, id, query] : null;
      if (!view) { reader.close({ silent: true }); scroller.jump(0); }
      if (!feed || target) draw(); else welcome();
      load();
    },
    reset() {
      reader.close({ silent: true, instant: true });
      feed = latest = target = analysis = null;
      stamp = '';
      drawn = false;
      rows.clear(); kindRows.clear(); greeted.clear();
      fresh.hidden = true;
      latestCard.classList.remove('pick');
      for (const holder of [latestHolder, functionList, kindList]) holder.replaceChildren();
      for (const count of main.querySelectorAll('.count')) count.textContent = '';
    },
  };
}
