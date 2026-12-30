import { AGENTS, agentById } from '../shared/roster.js';
import { body, downloads, el, office, report, statusLabel } from './reports.js';
import { icon } from './icons.js';

// Halaman Koordinator: Ringkasan laporan terbaru, Hasil Agen, dan Arsip semua versi. Analisis lengkap,
// tabel, dan grafik ada di detail laporan. Semua berasal dari versi tersimpan; hasil baru dari jadwal atau
// tugas agen muncul sendiri.
export const PAGE = 'ruang-koordinator';
export const REPORT_VIEW = 'laporan';
export const AGENT_VIEW = 'agen';
export const ARCHIVE_VIEW = 'arsip';
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const ROWS = 5; // laporan per halaman arsip
const KEY_SEEN = 'grun-ai-office.results.v1';
export const TOPIC_AGENT = { penjualan: 'revenue-yield', inap: 'revenue-yield', b2b: 'revenue-yield', yielding: 'rate-parity', sosial: 'social-media', tamu: 'reporting-desk' };
const TASKS = { TASK_STATE_COMPLETED: 'selesai', TASK_STATE_FAILED: 'belum berhasil', TASK_STATE_CANCELED: 'dibatalkan', TASK_STATE_INPUT_REQUIRED: 'menunggu keterangan', TASK_STATE_WORKING: 'sedang dikerjakan', TASK_STATE_SUBMITTED: 'masuk antrean' };
const $ = (id) => document.getElementById(id);

const WITA = { timeZone: 'Asia/Makassar' };
export const clock = (iso) => new Date(iso).toLocaleTimeString('id-ID', { ...WITA, hour: '2-digit', minute: '2-digit' });
const dayOf = (iso) => new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'long', year: 'numeric' });
const sameDay = (a, b) => dayOf(a) === dayOf(b);
export const moment = (iso, now = new Date()) => `${sameDay(iso, now) ? 'hari ini' : new Date(iso).toLocaleDateString('id-ID', { ...WITA, day: 'numeric', month: 'short' })} ${clock(iso)} WITA`;
const nameOf = (id) => agentById(id)?.name || id;

// Laporan terbaru untuk Ringkasan, hasil terakhir setiap agen, dan agen yang belum punya hasil.
export function arrange({ reports, agents }) {
  const byId = new Map(reports.map((entry) => [entry.id, entry]));
  return {
    latest: reports.find((entry) => entry.agent !== COORDINATOR) || null, // Morning Board punya tempat sendiri
    working: agents.map((agent) => ({ ...agent, entry: byId.get(agent.report) })).filter((agent) => agent.entry)
      .sort((a, b) => b.entry.created_at.localeCompare(a.entry.created_at)),
    waiting: agents.filter((agent) => !agent.report),
  };
}

// Satu halaman arsip. Nomor halaman di luar jangkauan memakai halaman terdekat.
export function pageOf(entries, page, size = ROWS) {
  const pages = Math.max(Math.ceil(entries.length / size), 1);
  const at = Math.min(Math.max(Number(page) || 1, 1), pages);
  const from = (at - 1) * size;
  return { rows: entries.slice(from, from + size), page: at, pages, from: entries.length ? from + 1 : 0, to: Math.min(from + size, entries.length), total: entries.length };
}

// Hasil agen yang terbit setelah kunjungan terakhir, satu yang terbaru per agen.
export function news(reports, seen) {
  const found = new Map();
  for (const entry of reports) if (entry.agent !== COORDINATOR && entry.created_at > seen && !found.has(entry.agent)) found.set(entry.agent, entry);
  return [...found.values()];
}

export function createDesk({ go, onAsk, onNeedCode, onNews, onSeen, canLoad, viewsOf }) {
  const root = $('workspace');
  const reading = $('desk-reading');
  const status = $('desk-status');
  const fresh = $('desk-fresh');
  const lists = { '': $('desk-home'), [AGENT_VIEW]: $('desk-agents'), [ARCHIVE_VIEW]: $('desk-past') };
  const latestHolder = $('desk-latest').lastElementChild;
  const agentHolder = $('desk-agents').lastElementChild;
  let feed = null;
  let shown = ''; // isi yang sedang tampil, supaya halaman tidak digambar ulang tanpa perubahan
  let waiting = false;
  let trouble = '';
  let turn = 0;
  let route = ['', ''];
  let list = ['', '']; // daftar terakhir yang dibuka, tujuan tombol kembali
  let agentPage = 1;

  const isDetail = ([view, id]) => view === REPORT_VIEW || (view === AGENT_VIEW && Boolean(id));
  const hashOf = (...parts) => `#${[PAGE, ...parts].filter(Boolean).join('/')}`;
  const link = (textContent, hash) => {
    const button = el('button', { type: 'button', className: 'link', textContent });
    button.addEventListener('click', () => go(hash));
    return button;
  };
  let before = ['', '']; // halaman sebelum laporan dibuka: daftar, atau halaman satu agen
  const back = () => {
    const to = route[0] === REPORT_VIEW ? before : list;
    const name = to[0] === ARCHIVE_VIEW ? 'Arsip' : to[0] === AGENT_VIEW ? (to[1] ? nameOf(to[1]) : 'Hasil Agen') : 'Ringkasan';
    return link(`Kembali ke ${name}`, hashOf(...to));
  };

  const when = (entry) => `Terbit ${moment(entry.created_at)}${entry.scheduled && clock(entry.checked_at) !== clock(entry.created_at) ? `, diperiksa ${clock(entry.checked_at)}` : ''}`;
  const facts = (entry) => el('dl', { className: 'facts' }, ...[
    ['Periode', entry.period], ['Diperbarui', when(entry)], ['Sumber', entry.source || 'belum tersedia'],
  ].map(([term, detail]) => el('div', {}, el('dt', { textContent: term }), el('dd', { textContent: detail }))));
  const head = (entry, heading) => el('header', {}, el(heading, { textContent: entry.title }), statusLabel(entry));
  function actions(entry, read) {
    const open = read && el('button', { type: 'button', className: 'retry primary', textContent: 'Baca laporan' });
    if (open) open.addEventListener('click', () => go(hashOf(REPORT_VIEW, entry.id)));
    const ask = el('button', { type: 'button', className: 'retry', textContent: 'Tanya atau revisi' });
    ask.addEventListener('click', () => onAsk(entry));
    return el('div', { className: 'report-actions' }, open, ...downloads(entry, onNeedCode), ask);
  }
  const tagged = (node, entry) => { node.dataset.report = entry.id; return node; };

  // Ringkasan: periode, status data, angka utama, dan temuan penting. Analisisnya dibaca di detail.
  const summary = (entry) => tagged(el('article', { className: 'report' }, head(entry, 'h3'),
    el('p', { className: 'by', textContent: nameOf(entry.agent) }), facts(entry),
    entry.kpis.length > 0 && el('dl', { className: 'kpis' }, ...entry.kpis.slice(0, 4).map(({ label, value }) => el('div', {}, el('dt', { textContent: label }), el('dd', { textContent: value ?? 'belum tersedia' })))),
    entry.findings?.length > 0 && el('section', { className: 'key-findings' }, el('h4', { textContent: 'Temuan penting' }), el('ul', {}, ...entry.findings.map((textContent) => el('li', { textContent })))),
    actions(entry, true)), entry);

  async function fill(holder, id) {
    holder.replaceChildren(el('p', { className: 'note', textContent: 'Memuat isi laporan…' }));
    try {
      holder.replaceChildren(...body(await report(id)));
    } catch (error) {
      if (error.code === 401) { onNeedCode(); return; }
      const again = el('button', { type: 'button', className: 'retry', textContent: 'Coba lagi' });
      again.addEventListener('click', () => fill(holder, id));
      holder.replaceChildren(el('p', { className: 'note', textContent: error.message }), again);
    }
  }
  // Detail satu laporan: seluruh analisis, tabel, dan grafiknya.
  function article(entry, by = true) {
    const holder = el('div', { className: 'report-body' });
    fill(holder, entry.id);
    return tagged(el('article', { className: 'report' }, head(entry, 'h2'), by && el('p', { className: 'by', textContent: nameOf(entry.agent) }),
      facts(entry), actions(entry), holder), entry);
  }

  function row(entry, { title, hash, time, figures = '' }) {
    const node = el('a', { className: 'row', href: hash }, el('time', { dateTime: entry.created_at, textContent: time }),
      el('div', {}, el('h4', { textContent: title }), entry.finding && el('p', { className: 'finding', textContent: entry.finding }), figures && el('p', { textContent: figures })),
      statusLabel(entry));
    node.insertAdjacentHTML('beforeend', icon('chevron-down'));
    return tagged(node, entry);
  }
  // Daftar ringkas per tanggal, lima baris per halaman.
  function archive(title, entries, page, onPage) {
    const now = new Date();
    const { rows, page: at, pages, from, to, total } = pageOf(entries, page);
    const groups = [];
    for (const entry of rows) {
      const day = sameDay(entry.created_at, now) ? 'Hari ini' : dayOf(entry.created_at);
      if (groups.at(-1)?.day !== day) groups.push({ day, rows: [] });
      groups.at(-1).rows.push(row(entry, { title: entry.title, hash: hashOf(REPORT_VIEW, entry.id), time: clock(entry.created_at) }));
    }
    const step = (way, label, next) => {
      const button = el('button', { type: 'button', className: 'retry', ariaLabel: label, title: label, innerHTML: icon('chevron-down'), disabled: next < 1 || next > pages });
      button.dataset.go = way;
      button.addEventListener('click', () => {
        onPage(next);
        // Tombolnya digambar ulang; fokus tetap di arah yang sama, atau di arah sebaliknya pada ujung daftar.
        const buttons = [...root.querySelectorAll('.pager button:enabled')].filter((item) => item.offsetWidth);
        (buttons.find((item) => item.dataset.go === way) || buttons[0])?.focus({ preventScroll: true });
      });
      return button;
    };
    const pager = el('nav', { className: 'pager', ariaLabel: `Halaman ${title}` }, el('span', { textContent: `${from}–${to} dari ${total}` }),
      step('prev', 'Laporan lebih baru', at - 1), step('next', 'Laporan lebih lama', at + 1));
    return [el('div', { className: 'list-head' }, el('h2', { textContent: title }), pages > 1 && pager),
      ...groups.map(({ day, rows: own }) => el('div', { className: 'day' }, el('h3', { textContent: day }), ...own))];
  }

  const idle = (agents) => el('dl', { className: 'gaps idle' }, ...agents.flatMap((agent) => [
    el('dt', { textContent: nameOf(agent.agent) }),
    el('dd', { textContent: [agent.reason, agent.task && `Tugas terakhir ${TASKS[agent.task.state] || 'tercatat'}, ${moment(agent.task.at)}.`].filter(Boolean).join(' ') })]));
  function drawAgents() {
    const { working, waiting: quiet } = arrange(feed);
    const figures = (entry) => entry.kpis.filter(({ value }) => value).slice(0, 4).map(({ label, value }) => `${label} ${value}`).join(' · ');
    agentHolder.replaceChildren(
      ...working.map(({ agent, entry }) => row(entry, { title: nameOf(agent), hash: hashOf(AGENT_VIEW, agent), figures: [entry.title, figures(entry)].filter(Boolean).join(' · '),
        time: sameDay(entry.created_at, new Date()) ? clock(entry.created_at) : moment(entry.created_at).replace(/ [\d.:]+ WITA$/, '') })),
      ...(quiet.length ? [el('h3', { className: 'quiet', textContent: 'Belum ada hasil' }), idle(quiet)] : []));
  }

  async function drawReport(id) {
    const mine = (turn += 1);
    onSeen(`laporan:${id}`);
    const known = feed.reports.find((entry) => entry.id === id);
    if (known) { reading.replaceChildren(back(), article(known)); return; }
    // Versi yang sudah keluar dari daftar masih dapat dibuka dari tautannya.
    reading.replaceChildren(back(), el('p', { textContent: 'Memuat laporan…' }));
    try {
      const card = await report(id);
      const agent = card.kind === 'morning-board' ? COORDINATOR : 'reporting-desk';
      if (mine === turn) reading.replaceChildren(back(), article({ ...card, agent, scheduled: false, source: [...new Set(card.origins.map((origin) => origin.name))].join(', ') }));
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else if (mine === turn) reading.replaceChildren(back(), el('p', { textContent: error.message }));
    }
  }
  function drawAgent(id) {
    turn += 1;
    const agent = agentById(id);
    const state = feed.agents.find((item) => item.agent === id);
    const [newest, ...older] = feed.reports.filter((entry) => (id === 'reporting-desk' ? !entry.scheduled : entry.agent === id));
    const past = el('section', { className: 'agent-past' });
    const turnTo = (page) => { agentPage = page; past.replaceChildren(...archive('Hasil sebelumnya', older, agentPage, turnTo)); };
    if (older.length) turnTo(agentPage);
    reading.replaceChildren(back(),
      el('header', { className: 'agent-head' }, el('h2', { textContent: agent.name }), el('p', { textContent: `${agent.role}${state?.task ? `. Tugas terakhir ${TASKS[state.task.state] || 'tercatat'}, ${moment(state.task.at)}` : ''}.` }),
        ...viewsOf(id).map(({ label, hash }) => link(label, hash))),
      newest ? article(newest, false) : el('p', { textContent: state?.reason || 'Belum ada hasil.' }),
      ...(older.length ? [past] : []));
  }

  function headline() {
    const checked = feed?.checked_at;
    status.textContent = [new Date().toLocaleDateString('id-ID', { ...WITA, weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }),
      checked && `data diperiksa ${moment(checked)}`, trouble].filter(Boolean).join(' · ');
  }
  // Laporan yang sedang dibaca tidak berubah, jadi hasil baru tidak menggambarnya ulang.
  const contents = () => JSON.stringify(route[0] === REPORT_VIEW ? route : [route, feed.reports, feed.agents]);
  function draw() {
    const [view, id] = route;
    const detail = isDetail(route);
    for (const [name, section] of Object.entries(lists)) section.hidden = detail || name !== view;
    reading.hidden = !detail;
    const current = detail ? (view === REPORT_VIEW ? before : list)[0] : view;
    for (const tab of $('desk-views').children) {
      if (tab.getAttribute('href') === hashOf(current)) tab.setAttribute('aria-current', detail ? 'true' : 'page'); else tab.removeAttribute('aria-current');
    }
    if (!feed) {
      const message = el('p', { textContent: trouble ? `${trouble[0].toUpperCase()}${trouble.slice(1)}.` : 'Memuat hasil agen…' });
      if (detail) reading.replaceChildren(back(), message);
      else (view === ARCHIVE_VIEW ? lists[view] : view ? agentHolder : latestHolder).replaceChildren(message);
      return;
    }
    waiting = false;
    fresh.hidden = true;
    shown = contents();
    if (view === REPORT_VIEW) { drawReport(id); return; }
    if (detail) { drawAgent(id); return; }
    turn += 1;
    if (view === AGENT_VIEW) drawAgents();
    else if (view === ARCHIVE_VIEW) lists[view].replaceChildren(...archive('Arsip', feed.reports, id, (page) => go(hashOf(ARCHIVE_VIEW, page > 1 && String(page)))), feed.reports.length ? '' : el('p', { textContent: 'Belum ada laporan tersimpan.' }));
    else {
      const { latest } = arrange(feed);
      latestHolder.replaceChildren(latest ? summary(latest) : el('p', { textContent: 'Belum ada laporan tersimpan. Laporan pertama terbit pada jadwal pemeriksaan berikutnya.' }));
    }
  }

  function tell(reports) {
    let seen = '';
    try { seen = localStorage.getItem(KEY_SEEN) || ''; } catch { /* tanpa catatan, bubble muncul lagi pada kunjungan berikutnya */ }
    const found = news(reports, seen);
    if (reports[0]) try { localStorage.setItem(KEY_SEEN, reports[0].created_at); } catch { /* abaikan */ }
    if (found.length) onNews(found);
  }
  let running = null;
  function load() {
    if (!canLoad()) return Promise.resolve();
    running ??= office('feed').then((found) => {
      feed = found;
      trouble = '';
      tell(found.reports);
      headline();
      if (shown === contents()) return;
      // Manajer yang sedang membaca tidak dipindahkan: hasil baru menunggu tombolnya atau kembali ke atas.
      if (shown && !root.hidden && root.scrollTop > 200) { waiting = true; fresh.hidden = false; } else draw();
    }).catch((error) => {
      if (error.code === 401) { onNeedCode(); return; }
      trouble = [404, 503].includes(error.code) ? 'hasil agen belum tersedia di server ini' : 'hasil terbaru belum dapat dimuat';
      headline();
      if (!feed) draw();
    }).finally(() => { running = null; });
    return running;
  }
  fresh.addEventListener('click', () => { draw(); root.scrollTo({ top: 0 }); });
  root.addEventListener('scroll', () => { if (waiting && root.scrollTop < 40) draw(); }, { passive: true });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  setInterval(() => { if (!document.hidden) load(); }, POLL_MS);

  return {
    load,
    show(view = '', id = '') {
      const next = [view, id];
      const moved = String(route) !== String(next);
      if (moved && view === REPORT_VIEW && route[0] !== REPORT_VIEW) before = route;
      if (moved && view === AGENT_VIEW && route[0] !== REPORT_VIEW) agentPage = 1;
      route = next;
      if (!isDetail(route)) list = route;
      headline();
      if (moved || !shown) draw();
      if (moved) root.scrollTo({ top: 0 });
      load();
    },
    latestOf: (id) => {
      const state = feed?.agents.find((agent) => agent.agent === id);
      return { entry: feed?.reports.find((entry) => entry.id === state?.report), reason: state?.reason || '' };
    },
    reset() {
      feed = null; shown = '';
      for (const holder of [reading, latestHolder, agentHolder, lists[ARCHIVE_VIEW]]) holder.replaceChildren();
    },
  };
}
