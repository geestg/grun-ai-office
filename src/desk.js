import { AGENTS, agentById } from '../shared/roster.js';
import { body, chevron, downloads, el, office, report, statusLabel } from './reports.js';

// Dashboard Koordinator: laporan terbaru, hasil setiap agen, dan laporan sebelumnya menurut waktu.
// Semua berasal dari versi tersimpan. Hasil baru dari jadwal atau tugas agen muncul sendiri.
export const PAGE = 'ruang-koordinator';
export const REPORT_VIEW = 'laporan';
export const AGENT_VIEW = 'agen';
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const EARLIER = 12;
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

// Terbaru di atas, lalu hasil terakhir setiap agen; sisanya menjadi laporan sebelumnya, tetap menurut waktu.
export function arrange({ reports, agents }) {
  const latest = reports.find((entry) => entry.agent !== COORDINATOR) || null;
  const board = reports.find((entry) => entry.agent === COORDINATOR && entry.scheduled);
  const current = new Set([latest?.id, board?.id, ...agents.map((agent) => agent.report)]);
  const byId = new Map(reports.map((entry) => [entry.id, entry]));
  return {
    latest,
    working: agents.filter((agent) => agent.report).map((agent) => ({ ...agent, entry: byId.get(agent.report) })).filter((agent) => agent.entry)
      .sort((a, b) => b.entry.created_at.localeCompare(a.entry.created_at)),
    waiting: agents.filter((agent) => !agent.report),
    earlier: reports.filter((entry) => !current.has(entry.id)),
  };
}

// Hasil agen yang terbit setelah kunjungan terakhir, satu yang terbaru per agen.
export function news(reports, seen) {
  const found = new Map();
  for (const entry of reports) if (entry.agent !== COORDINATOR && entry.created_at > seen && !found.has(entry.agent)) found.set(entry.agent, entry);
  return [...found.values()];
}

export function createDesk({ go, onAsk, onNeedCode, onNews, onSeen, canLoad, viewsOf }) {
  const root = $('workspace');
  const home = $('desk-home');
  const reading = $('desk-reading');
  const status = $('desk-status');
  const fresh = $('desk-fresh');
  let feed = null;
  let shown = ''; // isi yang sedang tampil, supaya halaman tidak digambar ulang tanpa perubahan
  let waiting = false;
  let trouble = '';
  let turn = 0;
  let route = ['', ''];
  let earlier = EARLIER;

  const link = (textContent, hash) => {
    const button = el('button', { type: 'button', className: 'link', textContent });
    button.addEventListener('click', () => go(hash));
    return button;
  };
  const when = (entry) => `Terbit ${moment(entry.created_at)}${entry.scheduled && clock(entry.checked_at) !== clock(entry.created_at) ? `, diperiksa ${clock(entry.checked_at)}` : ''}`;
  const facts = (entry) => el('dl', { className: 'facts' }, ...[
    ['Diperbarui', when(entry)], ['Periode', entry.period], ['Sumber', entry.source || 'belum tersedia'],
  ].flatMap(([term, detail]) => [el('dt', { textContent: term }), el('dd', { textContent: detail })]));
  const actions = (entry, page) => {
    const ask = el('button', { type: 'button', className: 'retry', textContent: 'Tanya atau revisi' });
    ask.addEventListener('click', () => onAsk(entry));
    return el('div', { className: 'report-actions' }, ...downloads(entry, onNeedCode), ask, !page && link('Buka halaman laporan', `#${PAGE}/${REPORT_VIEW}/${entry.id}`));
  };

  async function fill(holder, id, full) {
    if (holder.dataset.id === id) return;
    holder.dataset.id = id;
    holder.replaceChildren(el('p', { className: 'note', textContent: 'Memuat isi laporan…' }));
    try {
      const document = await report(id);
      if (holder.dataset.id === id) holder.replaceChildren(...body(document, full));
    } catch (error) {
      delete holder.dataset.id;
      if (error.code === 401) { onNeedCode(); return; }
      const again = el('button', { type: 'button', className: 'retry', textContent: 'Coba lagi' });
      again.addEventListener('click', () => fill(holder, id, full));
      holder.replaceChildren(el('p', { className: 'note', textContent: error.message }), again);
    }
  }
  // Laporan yang terbuka penuh di halaman.
  function article(entry, { page = false, heading = 'h3' } = {}) {
    const holder = el('div', { className: 'report-body' });
    fill(holder, entry.id, page);
    const node = el('article', { className: 'report' }, el('header', {}, el(heading, { textContent: entry.title }), statusLabel(entry)),
      el('p', { className: 'by', textContent: nameOf(entry.agent) }), facts(entry), holder, actions(entry, page));
    node.dataset.report = entry.id;
    return node;
  }
  // Satu baris laporan; isinya dimuat saat dibuka.
  function row(entry, { title, time }) {
    const holder = el('div', { className: 'report-body' });
    const figures = (entry.kpis || []).filter(({ value }) => value).slice(0, 4).map(({ label, value }) => `${label} ${value}`).join(' · ');
    const node = el('details', { className: 'row' },
      el('summary', {}, el('time', { dateTime: entry.created_at, textContent: time }),
        el('div', {}, el('h3', { textContent: title }), el('p', { textContent: entry.finding || '' }), figures && el('p', { className: 'figures', textContent: figures })),
        statusLabel(entry), chevron()),
      el('div', { className: 'row-body' }, facts(entry), holder, actions(entry)));
    node.dataset.report = entry.id;
    node.addEventListener('toggle', () => { if (node.open) fill(holder, entry.id); });
    return node;
  }

  // Baris dan laporan yang sudah ada dipakai lagi, jadi yang sedang dibuka manajer tetap terbuka.
  const kept = new Map();
  const reuse = (key, entry, make) => {
    const stamp = JSON.stringify(entry);
    const known = kept.get(key);
    if (known?.stamp === stamp) return known.node;
    const node = make();
    if (known?.node.open) node.open = true;
    kept.set(key, { stamp, node });
    return node;
  };
  const past = (entries) => {
    const now = new Date();
    const groups = [];
    for (const entry of entries) {
      const day = sameDay(entry.created_at, now) ? 'Hari ini' : dayOf(entry.created_at);
      if (groups.at(-1)?.day !== day) groups.push({ day, rows: [] });
      groups.at(-1).rows.push(reuse(`baris:${entry.id}`, entry, () => row(entry, { title: entry.title, time: clock(entry.created_at) })));
    }
    return groups.map(({ day, rows }) => el('div', { className: 'day' }, el('h3', { textContent: day }), ...rows));
  };
  const idle = (agents) => el('dl', { className: 'gaps idle' }, ...agents.flatMap((agent) => [
    el('dt', { textContent: nameOf(agent.agent) }),
    el('dd', { textContent: [agent.reason, agent.task && `Tugas terakhir ${TASKS[agent.task.state] || 'tercatat'}, ${moment(agent.task.at)}.`].filter(Boolean).join(' ') })]));

  function drawHome() {
    const { latest, working, waiting: quiet, earlier: older } = arrange(feed);
    $('desk-latest').lastElementChild.replaceChildren(latest ? reuse('terbaru', latest, () => article(latest)) : el('p', { textContent: 'Belum ada laporan tersimpan. Laporan pertama terbit pada jadwal pemeriksaan berikutnya.' }));
    $('desk-agents').lastElementChild.replaceChildren(
      ...working.map(({ agent, entry }) => reuse(`agen:${agent}`, entry, () => row(entry, { title: nameOf(agent), time: sameDay(entry.created_at, new Date()) ? clock(entry.created_at) : moment(entry.created_at).replace(/ [\d.:]+ WITA$/, '') }))),
      ...(quiet.length ? [el('h3', { className: 'quiet', textContent: 'Belum ada hasil' }), idle(quiet)] : []));
    const rest = older.length - earlier;
    const button = el('button', { type: 'button', className: 'retry', textContent: `Tampilkan ${Math.min(rest, 20)} laporan lagi` });
    button.addEventListener('click', () => { earlier += 20; drawHome(); });
    $('desk-past').lastElementChild.replaceChildren(...past(older.slice(0, earlier)), ...(rest > 0 ? [button] : older.length ? [] : [el('p', { textContent: 'Belum ada laporan sebelumnya.' })]));
  }

  async function drawReport(id) {
    const mine = (turn += 1);
    onSeen(`laporan:${id}`);
    const known = feed.reports.find((entry) => entry.id === id);
    const back = link('Kembali ke dashboard', `#${PAGE}`);
    if (known) { reading.replaceChildren(back, article(known, { page: true, heading: 'h2' })); return; }
    // Versi lama yang sudah keluar dari daftar masih dapat dibuka dari tautannya.
    reading.replaceChildren(back, el('p', { textContent: 'Memuat laporan…' }));
    try {
      const card = await report(id);
      const agent = card.kind === 'morning-board' ? COORDINATOR : 'reporting-desk';
      if (mine === turn) reading.replaceChildren(back, article({ ...card, agent, scheduled: false, source: [...new Set(card.origins.map((origin) => origin.name))].join(', ') }, { page: true, heading: 'h2' }));
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else if (mine === turn) reading.replaceChildren(back, el('p', { textContent: error.message }));
    }
  }
  function drawAgent(id) {
    turn += 1;
    const agent = agentById(id);
    const state = feed.agents.find((item) => item.agent === id);
    const own = feed.reports.filter((entry) => (id === 'reporting-desk' ? !entry.scheduled : entry.agent === id));
    const [newest, ...older] = own;
    reading.replaceChildren(link('Kembali ke dashboard', `#${PAGE}`),
      el('header', { className: 'agent-head' }, el('h2', { textContent: agent.name }), el('p', { textContent: `${agent.role}${state?.task ? `. Tugas terakhir ${TASKS[state.task.state] || 'tercatat'}, ${moment(state.task.at)}` : ''}.` }),
        ...viewsOf(id).map(({ label, hash }) => link(label, hash))),
      newest ? article(newest, { page: true }) : el('p', { textContent: state?.reason || 'Belum ada hasil.' }),
      ...(older.length ? [el('section', { className: 'agent-past' }, el('h2', { textContent: 'Hasil sebelumnya' }), ...past(older.slice(0, 30)))] : []));
  }

  function headline() {
    const checked = feed?.checked_at;
    status.textContent = [new Date().toLocaleDateString('id-ID', { ...WITA, weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }),
      checked && `data diperiksa ${moment(checked)}`, trouble].filter(Boolean).join(' · ');
  }
  function draw() {
    const [view, id] = route;
    home.hidden = Boolean(view);
    reading.hidden = !view;
    if (!feed) {
      const message = trouble ? `${trouble[0].toUpperCase()}${trouble.slice(1)}.` : 'Memuat hasil agen…';
      reading.replaceChildren(link('Kembali ke dashboard', `#${PAGE}`), el('p', { textContent: message }));
      for (const id of ['desk-latest', 'desk-agents', 'desk-past']) $(id).lastElementChild.replaceChildren(...(id === 'desk-latest' ? [el('p', { textContent: message })] : []));
      for (const id of ['desk-agents', 'desk-past']) $(id).hidden = true;
      return;
    }
    for (const id of ['desk-agents', 'desk-past']) $(id).hidden = false;
    waiting = false;
    fresh.hidden = true;
    shown = JSON.stringify([route, feed.reports, feed.agents]);
    if (view === REPORT_VIEW) drawReport(id);
    else if (view === AGENT_VIEW) drawAgent(id);
    else { turn += 1; drawHome(); }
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
      if (shown === JSON.stringify([route, feed.reports, feed.agents])) return;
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
      const moved = route[0] !== view || route[1] !== id;
      route = [view, id];
      headline();
      if (moved || !shown) draw();
      if (moved) root.scrollTo({ top: 0 });
      load();
    },
    // Temuan penting berasal dari Morning Board yang sama, dengan tindakan dan agennya.
    findings(briefing) {
      const main = briefing.items.filter((item) => item.weight > 0);
      $('desk-findings').hidden = !main.length;
      $('desk-findings').lastElementChild.replaceChildren(...main.map((item) => {
        const agent = TOPIC_AGENT[item.topic];
        const rank = item.weight >= 90 ? 'tinggi' : item.weight >= 60 ? 'sedang' : 'rendah';
        return el('li', {}, el('p', {}, el('b', { className: `priority ${rank}`, textContent: `Prioritas ${rank}` }), item.headline),
          item.action && el('p', { className: 'action', textContent: item.action }), link(`Hasil ${nameOf(agent)}`, `#${PAGE}/${AGENT_VIEW}/${agent}`));
      }));
    },
    latestOf: (id) => {
      const state = feed?.agents.find((agent) => agent.agent === id);
      return { entry: feed?.reports.find((entry) => entry.id === state?.report), reason: state?.reason || '' };
    },
    reset() {
      feed = null; shown = ''; kept.clear();
      reading.replaceChildren();
      $('desk-findings').hidden = true;
      for (const id of ['desk-latest', 'desk-agents', 'desk-past']) $(id).lastElementChild.replaceChildren();
    },
    agents: AGENTS.map((agent) => agent.id),
  };
}
