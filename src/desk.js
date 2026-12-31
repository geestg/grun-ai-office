import { agentById } from '../shared/roster.js';
import { chart } from './chart.js';
import { body, briefLabel, briefs, coverageLabel, downloads, el, meaningful, office, report } from './reports.js';
import { archiveView, kindName, kindsOf, versionsView } from './archive.js';
import { createReader } from './reader.js';
import { icon } from './icons.js';
import { appear, createScroller, fade, glow, growCharts, measure, stagger, tick } from './motion.js';

// Halaman Koordinator, satu layar: Morning Board, laporan terbaru, hasil agen, dan arsip. Rinciannya dibuka di panel
// baca yang tumbuh dari kartunya, jadi halaman ini tidak memanjang. Semua berasal dari versi tersimpan; hasil baru
// dari jadwal atau tugas agen muncul sendiri tanpa memindahkan posisi, fokus, atau rincian yang sedang terbuka.
export const PAGE = 'ruang-koordinator';
export const REPORT_VIEW = 'laporan';
export const AGENT_VIEW = 'agen';
export const ARCHIVE_VIEW = 'arsip';
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const LIMIT_MS = 20_000; // satu pemeriksaan yang macet tidak menahan pemeriksaan berikutnya
const KINDS_SHOWN = 5;
const FINDINGS = 3;
const CHARTS = 4; // pilihan grafik di kartu; sisanya di panel
const WARM_MS = 900; // sesudah kedatangannya selesai
const KEY_SEEN = 'grun-ai-office.results.v1';
export const TOPIC_AGENT = { penjualan: 'revenue-yield', inap: 'revenue-yield', b2b: 'revenue-yield', yielding: 'rate-parity', sosial: 'social-media', tamu: 'reporting-desk', langsung: 'revenue-yield' };
const TICKING = ['Booking', 'Room nights', 'Revenue booked', 'ADR'];
const TASKS = { TASK_STATE_COMPLETED: 'selesai', TASK_STATE_FAILED: 'belum berhasil', TASK_STATE_CANCELED: 'dibatalkan', TASK_STATE_INPUT_REQUIRED: 'menunggu keterangan', TASK_STATE_WORKING: 'sedang dikerjakan', TASK_STATE_SUBMITTED: 'masuk antrean' };
const $ = (id) => document.getElementById(id);

const WITA = { timeZone: 'Asia/Makassar' };
export const clock = (iso) => new Date(iso).toLocaleTimeString('id-ID', { ...WITA, hour: '2-digit', minute: '2-digit' });
const dayOf = (iso) => new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'long', year: 'numeric' });
const sameDay = (a, b) => dayOf(a) === dayOf(b);
export const moment = (iso, now = new Date()) => `${sameDay(iso, now) ? 'hari ini' : new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'short' })} ${clock(iso)} WITA`;
const nameOf = (id) => agentById(id)?.name || id;

// Laporan terbaru, hasil terakhir setiap agen, dan agen yang belum punya hasil. Dua agen yang mengerjakan
// laporan yang sama menjadi satu baris.
export function arrange({ reports, agents }) {
  const byId = new Map(reports.map((entry) => [entry.id, entry]));
  const results = new Map();
  for (const { agent, report: id } of agents) {
    if (!byId.has(id)) continue;
    if (!results.has(id)) results.set(id, { entry: byId.get(id), agents: [] });
    results.get(id).agents.push(agent);
  }
  return {
    latest: reports.find((entry) => entry.agent !== COORDINATOR) || null, // Morning Board punya tempat sendiri
    results: [...results.values()].sort((a, b) => b.entry.created_at.localeCompare(a.entry.created_at)),
    waiting: agents.filter((agent) => !agent.report),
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
const shared = (node, name) => { node.dataset.share = name; return node; };

export function createDesk({ onAsk, onNeedCode, onNews, onSeen, onAddress, canLoad, viewsOf }) {
  const root = $('workspace');
  const main = $('desk-main');
  const board = $('board');
  const fresh = $('desk-fresh');
  const latestCard = $('desk-latest');
  const latestHolder = latestCard.lastElementChild;
  const agentList = $('desk-agents').querySelector('.rows');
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
  const facts = (entry, agents) => {
    const scheduled = entry.scheduled && clock(entry.checked_at) !== clock(entry.created_at);
    return el('dl', { className: 'facts' }, ...[
      ['Periode', entry.period || 'belum tersedia'],
      scheduled ? ['Terakhir diperiksa', `${moment(entry.checked_at)}, terbit ${clock(entry.created_at)}`] : ['Terakhir diperiksa', moment(entry.created_at)],
      agents && ['Dikerjakan', agents.map(nameOf).join(' dan ')],
      ['Sumber', entry.source || 'belum tersedia'],
    ].filter(Boolean).map(([term, detail]) => el('div', {}, el('dt', { textContent: term }), el('dd', { textContent: detail, title: detail }))));
  };
  const figures = (entry, from = new Map()) => entry.kpis.length > 0 && shared(el('dl', { className: `kpis${[[14, ' long'], [11, ' mid']].find(([size]) => entry.kpis.some(({ value }) => value?.length > size))?.[1] || ''}` }, ...entry.kpis.map(({ label, value }) => {
    const detail = el('dd', { textContent: value ?? 'belum tersedia' });
    if (from.has(label)) queueMicrotask(() => tick(detail, from.get(label), value));
    return el('div', {}, el('dt', { textContent: label }), detail);
  })), 'angka');
  function askAbout(entry) {
    const ask = el('button', { type: 'button', className: 'retry', textContent: 'Tanya atau revisi' });
    ask.dataset.focus = 'tanya';
    ask.addEventListener('click', () => onAsk(entry, ask));
    return ask;
  }

  // ---------- tampilan di panel baca ----------
  function reportView(entry, agents = [entry.agent], pick) {
    return { key: `laporan:${entry.id}`, name: 'Laporan', address: [REPORT_VIEW, entry.id], draw() {
      onSeen(`laporan:${entry.id}`);
      const links = agents.flatMap(viewsOf).map(({ label: textContent, hash }) => el('a', { className: 'link', href: hash, textContent }));
      return { title: entry.title, meta: [shared(coverageLabel(entry), 'status'), facts(entry, agents)],
        actions: [...downloads(entry, onNeedCode), askAbout(entry), ...links], content: [figures(entry)], later: contentOf(entry.id, pick) };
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
  function idleView() {
    return { key: 'agen', name: 'Agen', address: [AGENT_VIEW], draw: () => ({ title: 'Agen tanpa hasil', meta: [el('p', { className: 'note', textContent: 'Alasannya berasal dari status sumber dan tugas setiap agen.' })],
      content: [el('dl', { className: 'idle' }, ...arrange(feed).waiting.map((state) => {
        const name = el('dt', { tabIndex: -1, textContent: nameOf(state.agent) });
        name.dataset.agentRow = state.agent;
        const links = viewsOf(state.agent).map(({ label, hash }) => el('a', { className: 'link', href: hash, textContent: label }));
        return el('div', {}, name, el('dd', {}, [state.reason, state.task && `Tugas terakhir ${TASKS[state.task.state] || 'tercatat'}, ${moment(state.task.at)}.`].filter(Boolean).join(' ') || 'Keterangan belum tersedia.', ...links));
      }))] }) };
  }
  const entries = () => feed?.reports || [];
  const fromArchive = () => $('desk-past');
  const agentsOf = (entry) => arrange(feed).results.find((found) => found.entry.id === entry.id)?.agents;
  const pushReport = (entry) => reader.push(reportView(entry, agentsOf(entry)));
  const archive = (kind = '') => ({ ...archiveView({ entries, kind, onReport: pushReport,
    onGroup: (group) => reader.push({ ...versionsView({ entries, group, onReport: pushReport }), address: [ARCHIVE_VIEW] }) }), address: [ARCHIVE_VIEW] });

  const openLatest = (silent = false, pick) => { if (latest) reader.open(reportView(latest, agentsOf(latest), pick), { from: () => latestCard, silent }); };
  const rowNode = (id) => agentRows.get(id)?.button;
  const openResult = (entry, agents, silent = false) => reader.open(reportView(entry, agents), { from: () => rowNode(entry.id) || latestCard, silent });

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

  // ---------- hasil agen ----------
  const agentRows = new Map();
  let drawn = false;
  function createRow(entry, agents, brief) {
    const button = el('button', { type: 'button', className: 'row' }, el('span', { className: 'row-text' }, shared(el('span', { className: 'row-title', textContent: entry.title }), 'judul'), el('span', { className: 'finding', textContent: brief, title: brief })), el('span', { className: 'row-side' }, briefLabel(entry)));
    button.insertAdjacentHTML('beforeend', icon('arrow-right'));
    button.dataset.focus = 'baris';
    button.setAttribute('aria-haspopup', 'dialog');
    button.addEventListener('click', () => openResult(entry, agents));
    const item = el('li', { className: 'item' }, button);
    item.dataset.report = entry.id;
    item.dataset.scope = `agen:${entry.id}`;
    return { item, button, agents: agents.join() };
  }
  const idleRow = el('li', { className: 'item' }, el('button', { type: 'button', className: 'row quiet', innerHTML: icon('arrow-right') }));
  idleRow.firstChild.prepend(shared(el('span', { className: 'row-text' }), 'judul'));
  idleRow.firstChild.addEventListener('click', () => reader.open(idleView(), { from: () => idleRow.firstChild }));
  function drawAgents() {
    const { results, waiting } = arrange(feed);
    const visible = drawn && root.clientHeight > 0;
    $('desk-agents').querySelector('.count').textContent = results.length;
    const lines = briefs(results.map(({ entry }) => entry));
    const added = [];
    const items = results.map(({ entry, agents }) => {
      const brief = lines.get(entry.id);
      const known = agentRows.get(entry.id);
      if (known?.agents === agents.join()) {
        const line = known.button.querySelector('.finding');
        if (line.textContent !== brief) line.textContent = line.title = brief;
        return known.item;
      }
      const made = createRow(entry, agents, brief);
      agentRows.set(entry.id, made);
      added.push(made.item);
      return made.item;
    });
    idleRow.querySelector('.row-text').textContent = `${waiting.length} agen belum punya hasil`;
    place(agentList, waiting.length ? [...items, idleRow] : items);
    const kept = new Set(results.map(({ entry }) => entry.id));
    for (const id of agentRows.keys()) if (!kept.has(id)) agentRows.delete(id);
    if (visible) for (const item of added) { appear(item); glow(item); }
  }

  // ---------- arsip: satu baris per jenis, selebihnya di panel ----------
  const kindRows = new Map();
  function drawPast() {
    $('desk-past').querySelector('.count').textContent = feed.reports.length;
    const kinds = kindsOf(feed.reports);
    place(kindList, kinds.slice(0, KINDS_SHOWN).map(({ kind, properties, total }) => {
      if (!kindRows.has(kind)) {
        const made = el('button', { type: 'button', className: 'row slim' }, el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: kindName(kind) }), el('span', { className: 'finding' })), el('span', { className: 'versions' }, el('b'), ' versi'));
        made.insertAdjacentHTML('beforeend', icon('arrow-right'));
        made.dataset.focus = kind;
        made.setAttribute('aria-haspopup', 'dialog');
        made.addEventListener('click', () => reader.open(archive(kind), { from: () => kindRows.get(kind)?.firstChild }));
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
  function visit(view, id) {
    const { results } = arrange(feed);
    if (view === AGENT_VIEW) {
      const found = id && results.find(({ agents }) => agents.includes(id));
      if (found) { openResult(found.entry, found.agents, true); return; }
      if (id) {
        reader.open(idleView(), { from: () => idleRow.firstChild, silent: true });
        reader.root.querySelector(`[data-agent-row="${id}"]`)?.focus({ preventScroll: true });
        return;
      }
      reader.close({ silent: true });
      reveal($('desk-agents'));
      glow($('desk-agents'));
    } else if (view === ARCHIVE_VIEW) reader.open(archive(), { from: fromArchive, silent: true });
    else if (view === REPORT_VIEW) {
      const entry = feed.reports.find((item) => item.id === id);
      const result = results.find((found) => found.entry.id === id);
      if (id === latest?.id) openLatest(true);
      else if (result) openResult(result.entry, result.agents, true);
      else if (entry) reader.open(reportView(entry), { from: fromArchive, silent: true });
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
      return;
    }
    hold(() => { refresh(); drawAgents(); drawPast(); });
    drawn = true;
    reader.refresh();
    if (target && root.clientHeight) {
      const [view, id] = target;
      target = null;
      for (const part of ['papan', 'laporan', 'daftar']) greeted.add(part); // tujuannya langsung dibuka
      visit(view, id);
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
      tell(found.reports);
      headline();
      // Data yang sama tidak menggambar apa pun, jadi angkanya juga tidak bergerak lagi.
      const next = JSON.stringify([dayOf(new Date()), found.reports, found.agents]);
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
    show(view = '', id = '') {
      headline();
      target = view ? [view, id] : null;
      if (!view) { reader.close({ silent: true }); scroller.jump(0); }
      if (!feed || target) draw(); else welcome();
      load();
    },
    latestOf: (id) => {
      const state = feed?.agents.find((agent) => agent.agent === id);
      return { entry: feed?.reports.find((entry) => entry.id === state?.report), reason: state?.reason || '' };
    },
    reset() {
      reader.close({ silent: true, instant: true });
      feed = latest = target = null;
      stamp = '';
      drawn = false;
      agentRows.clear(); kindRows.clear(); greeted.clear();
      fresh.hidden = true;
      latestCard.classList.remove('pick');
      for (const holder of [latestHolder, agentList, kindList]) holder.replaceChildren();
      for (const count of main.querySelectorAll('.count')) count.textContent = '';
    },
  };
}
