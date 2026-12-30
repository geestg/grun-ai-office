import { agentById } from '../shared/roster.js';
import { body, briefs, downloads, el, meaningful, office, report, statusLabel } from './reports.js';
import { icon } from './icons.js';
import { appear, collapse, createScroller, expand, fade, measure, shut, swap, tick } from './motion.js';

// Halaman Koordinator, satu halaman: Morning Board, laporan terbaru, lalu "Hasil agen" dan "Arsip laporan" yang
// dibuka di tempat. Semua berasal dari versi tersimpan; hasil baru dari jadwal atau tugas agen muncul sendiri
// tanpa memindahkan posisi baca, fokus, atau rincian yang sedang terbuka.
export const PAGE = 'ruang-koordinator';
export const REPORT_VIEW = 'laporan';
export const AGENT_VIEW = 'agen';
export const ARCHIVE_VIEW = 'arsip';
export const COORDINATOR = 'coordinator';
const POLL_MS = 60_000;
const LIMIT_MS = 20_000; // satu pemeriksaan yang macet tidak menahan pemeriksaan berikutnya
const SLOW_MS = 200; // di bawah ini isi laporan langsung tampil tanpa keterangan memuat
const ROWS = 5; // entri per kelompok sebelum sisanya diminta
const KEY_SEEN = 'grun-ai-office.results.v1';
export const TOPIC_AGENT = { penjualan: 'revenue-yield', inap: 'revenue-yield', b2b: 'revenue-yield', yielding: 'rate-parity', sosial: 'social-media', tamu: 'reporting-desk' };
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

// Arsip per tanggal terbit WITA. Setiap kelompok menampilkan lima versi teratas; `opened` memuat kelompok yang
// sudah diminta seluruhnya.
export function groupsOf(entries, opened = new Set(), size = ROWS) {
  const groups = new Map();
  for (const entry of entries) {
    const day = dayOf(entry.created_at);
    if (!groups.has(day)) groups.set(day, []);
    groups.get(day).push(entry);
  }
  return [...groups].map(([day, all]) => ({ day, rows: opened.has(day) ? all : all.slice(0, size), total: all.length }));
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

// Anak yang sudah berada di tempatnya tidak dilepas, jadi fokus, gulir tabel, dan rincian terbukanya bertahan.
function place(parent, nodes) {
  const wanted = new Set(nodes);
  for (const child of [...parent.children]) if (!wanted.has(child)) child.remove();
  nodes.forEach((node, at) => { if (parent.children[at] !== node) parent.insertBefore(node, parent.children[at] || null); });
}

export function createDesk({ onAsk, onNeedCode, onNews, onSeen, onAddress, canLoad, viewsOf }) {
  const root = $('workspace');
  const status = $('desk-status');
  const fresh = $('desk-fresh');
  const latestHolder = $('desk-latest').lastElementChild;
  const linked = $('desk-linked');
  const scroller = createScroller(root, root.firstElementChild);
  let feed = null;
  let latest = null; // laporan yang sedang tampil sebagai laporan terbaru
  let reader = null; // pembaca di tempat milik laporan itu
  let trouble = '';
  let target = null; // tujuan alamat yang menunggu hasil agen dimuat

  // ---------- posisi baca ----------
  // Isi yang bertambah di atas tidak menggeser baris yang sedang dilihat manajer.
  function hold(change) {
    const { top, bottom } = root.getBoundingClientRect();
    const focused = root.contains(document.activeElement) ? document.activeElement : null;
    // Yang dijaga: elemen yang memegang fokus, lalu baris yang sedang terbuka, lalu yang teratas di layar.
    const lines = root.scrollTop > 0 ? [focused, ...root.querySelectorAll(".row[aria-expanded='true']"), ...root.querySelectorAll('.row-detail .report-body > *, .item, .fold, .report-body > *, .sheet, .board-item, .board-main')]
      .filter(Boolean).map((node) => [node, node.getBoundingClientRect()]).filter(([, box]) => box.height && box.top >= top && box.top < bottom) : [];
    const scope = focused?.closest('[data-scope]')?.dataset.scope;
    change();
    const [anchor, was] = lines.find(([node]) => node.isConnected) || [];
    if (anchor) {
      const by = anchor.getBoundingClientRect().top - was.top;
      if (Math.abs(by) >= 1) scroller.jump(root.scrollTop + by);
    }
    if (focused && !focused.isConnected && scope && focused.dataset.focus) {
      root.querySelector(`[data-scope="${scope}"] [data-focus="${focused.dataset.focus}"]`)?.focus({ preventScroll: true });
    }
  }
  const reveal = (node) => scroller.glide(Math.max(root.scrollTop + node.getBoundingClientRect().top - root.getBoundingClientRect().top - 16, 0));

  // ---------- isi laporan ----------
  const facts = (entry) => {
    const scheduled = entry.scheduled && clock(entry.checked_at) !== clock(entry.created_at);
    return el('dl', { className: 'facts' }, ...[
      ['Periode', entry.period || 'belum tersedia'],
      scheduled ? ['Terakhir diperiksa', `${moment(entry.checked_at)}, terbit ${clock(entry.created_at)}`] : ['Terakhir diperiksa', moment(entry.created_at)],
      ['Sumber', entry.source || 'belum tersedia'],
      entry.missing > 0 && ['Belum tersedia', `${entry.missing} bagian data`],
    ].filter(Boolean).map(([term, detail]) => el('div', {}, el('dt', { textContent: term }), el('dd', { textContent: detail }))));
  };
  const figures = (entry, from = new Map()) => entry.kpis.length > 0 && el('dl', { className: entry.kpis.some(({ value }) => value?.length > 14) ? 'kpis long' : 'kpis' }, ...entry.kpis.map(({ label, value }) => {
    const detail = el('dd', { textContent: value ?? 'belum tersedia' });
    if (from.has(label)) queueMicrotask(() => tick(detail, from.get(label), value));
    return el('div', {}, el('dt', { textContent: label }), detail);
  }));
  function askAbout(entry) {
    const ask = el('button', { type: 'button', className: 'retry', textContent: 'Tanya atau revisi' });
    ask.dataset.focus = 'tanya';
    ask.addEventListener('click', () => onAsk(entry, ask));
    return ask;
  }
  function closing(textContent, close) {
    const button = el('button', { type: 'button', className: 'retry', textContent });
    button.addEventListener('click', close);
    return button;
  }
  // Analisis, grafik, tabel, dan rekomendasi. `open` memastikan isi yang terlambat datang tidak membuka yang sudah ditutup.
  async function fill(holder, id, open, close) {
    const slow = setTimeout(() => { if (open()) holder.replaceChildren(el('p', { className: 'note', textContent: 'Memuat isi laporan…' })); }, SLOW_MS);
    let content;
    try {
      content = [...body(await report(id)), closing('Tutup laporan', close)];
    } catch (error) {
      if (error.code === 401) { clearTimeout(slow); onNeedCode(); return; }
      const again = closing('Coba lagi', () => fill(holder, id, open, close));
      content = [el('p', { className: 'note', textContent: error.message }), again];
    }
    clearTimeout(slow);
    if (open()) swap(holder, () => holder.replaceChildren(...content));
  }
  // Membaca di tempat. Saat ditutup, fokus dan tombol asalnya kembali ke titik layar yang sama.
  function createReader(trigger, { id, show, hide, after }) {
    let open = false;
    let line = 0;
    const lineOf = () => trigger.getBoundingClientRect().top - root.getBoundingClientRect().top;
    function set(next) {
      if (open === next) return;
      open = next;
      trigger.setAttribute('aria-expanded', String(open));
      if (open) {
        line = lineOf();
        if (line > root.clientHeight - 40) line = 16; // dibuka dari tautan, sebelum halaman digulir ke tombolnya
        onSeen(`laporan:${id}`);
        show();
        return;
      }
      // Bila tombolnya sudah di luar layar, isinya dilipat langsung supaya halaman tidak bergulir sendiri.
      const away = lineOf() < 0;
      hide(away);
      if (away) scroller.jump(root.scrollTop + lineOf() - Math.max(line, 16));
      trigger.focus({ preventScroll: true });
    }
    // Dibuka atau ditutup manajer: alamatnya ikut, supaya muat ulang kembali ke laporan yang sama.
    const toggle = () => { set(!open); onAddress(...(open ? [REPORT_VIEW, id] : [])); if (!open) after?.(); };
    trigger.addEventListener('click', toggle);
    return { set, get open() { return open; }, close: () => { if (open) toggle(); } };
  }

  // ---------- laporan terbaru ----------
  // Di bawah tombolnya ada satu bidang: temuan penting, atau seluruh isi laporan saat dibaca.
  function drawLatest(entry) {
    const from = moves(latest, entry);
    const settled = latest && entry && latest.kind === entry.kind && latest.property === entry.property && latest.period === entry.period && latest.status !== entry.status;
    latest = entry;
    if (!entry) {
      reader = null;
      latestHolder.replaceChildren(el('p', { textContent: 'Belum ada laporan tersimpan. Laporan pertama terbit pada jadwal pemeriksaan berikutnya.' }));
      return;
    }
    const read = el('button', { type: 'button', className: 'retry primary', textContent: 'Baca laporan' });
    read.dataset.focus = 'baca';
    const points = meaningful(entry.findings || [], entry.kpis);
    const summary = points.length > 0 && el('section', { className: 'key-findings' }, el('h4', { textContent: 'Temuan penting' }), el('ul', {}, ...points.map((textContent) => el('li', { textContent }))));
    const holder = el('div', { className: 'report-body', id: 'latest-body' }, summary);
    read.setAttribute('aria-expanded', 'false');
    read.setAttribute('aria-controls', holder.id);
    const own = reader = createReader(read, {
      id: entry.id,
      after: () => hold(refresh), // hasil yang menunggu selama laporan ini dibaca
      show() {
        read.textContent = 'Tutup laporan';
        fill(holder, entry.id, () => own.open, own.close);
      },
      hide(away) {
        read.textContent = 'Baca laporan';
        const back = () => holder.replaceChildren(...(summary ? [summary] : []));
        if (away) back(); else swap(holder, back);
      },
    });
    const article = el('article', { className: 'report' }, el('header', {}, el('h3', { textContent: entry.title }), statusLabel(entry)),
      facts(entry), figures(entry, from), el('div', { className: 'report-actions' }, read, ...downloads(entry, onNeedCode), askAbout(entry)), holder);
    article.dataset.report = entry.id;
    article.dataset.scope = 'terbaru';
    latestHolder.replaceChildren(article);
    if (settled) fade(article.querySelector('.data-status')); // Parsial menjadi Lengkap, atau sebaliknya
  }

  // ---------- baris laporan: dibuka di tempat, sama di Hasil agen dan Arsip ----------
  function createRow(entry, scope, { time = false, agents = [entry.agent], brief = '' } = {}) {
    const region = el('div', { className: 'row-detail', hidden: true, id: `${scope}-${entry.id}` });
    const label = el('span', { className: 'row-text' }, el('span', { className: 'row-title', textContent: entry.title }), !time && el('span', { className: 'finding', textContent: brief }));
    const button = el('button', { type: 'button', className: time ? 'row timed' : 'row' }, time && el('time', { dateTime: entry.created_at, textContent: clock(entry.created_at) }), label, statusLabel(entry));
    button.insertAdjacentHTML('beforeend', icon('chevron-down'));
    button.setAttribute('aria-expanded', 'false');
    button.setAttribute('aria-controls', region.id);
    button.dataset.focus = 'baris';
    const own = createReader(button, {
      id: entry.id,
      show() {
        const holder = el('div', { className: 'report-body' });
        const links = agents.flatMap(viewsOf).map(({ label: textContent, hash }) => el('a', { className: 'link', href: hash, textContent }));
        region.replaceChildren(el('p', { className: 'by', textContent: `Dikerjakan ${agents.map(nameOf).join(' dan ')}` }), ...[facts(entry), figures(entry)].filter(Boolean),
          el('div', { className: 'report-actions' }, ...downloads(entry, onNeedCode), askAbout(entry), ...links), holder);
        const ready = fill(holder, entry.id, () => own.open, own.close);
        Promise.race([ready, new Promise((done) => setTimeout(done, SLOW_MS))]).then(() => { if (own.open) expand(region); });
      },
      hide(away) {
        if (away) { shut(region); region.replaceChildren(); } else collapse(region, () => region.replaceChildren());
      },
    });
    const item = el('li', { className: 'item' }, button, region);
    item.dataset.report = entry.id;
    item.dataset.scope = `${scope}:${entry.id}`;
    return { item, button, reader: own, agents: agents.join() };
  }
  // Baris yang sama dipakai lagi pada pemeriksaan berikutnya. Baris baru muncul dengan gerak bila daftarnya terlihat.
  function createRows(scope) {
    const rows = new Map();
    let drawn = false;
    return {
      get: (id) => rows.get(id),
      draw(list, entries, options = () => ({})) {
        const visible = drawn && list.getClientRects().length > 0;
        const added = [];
        const items = entries.map((entry) => {
          const own = options(entry);
          const known = rows.get(entry.id);
          if (known && (!own.agents || known.reader.open || known.agents === own.agents.join())) {
            const line = known.button.querySelector('.finding');
            if (line && line.textContent !== own.brief) line.textContent = own.brief;
            return known.item;
          }
          const made = createRow(entry, scope, own);
          rows.set(entry.id, made);
          added.push(made.item);
          return made.item;
        });
        place(list, items);
        if (visible) added.forEach(appear);
      },
      done(entries) {
        const kept = new Set(entries.map(({ id }) => id));
        for (const id of rows.keys()) if (!kept.has(id)) rows.delete(id);
        drawn = true;
      },
      reset() { rows.clear(); drawn = false; },
    };
  }

  // ---------- "Hasil agen" dan "Arsip laporan" ----------
  function createFold(section, view) {
    const button = section.querySelector('.fold-head');
    const content = section.querySelector('.fold-body');
    let open = false;
    const set = (next, instant = false) => {
      if (open === next) return;
      open = next;
      button.setAttribute('aria-expanded', String(open));
      if (instant) content.hidden = !open; else if (open) expand(content); else collapse(content);
    };
    button.addEventListener('click', () => { set(!open); onAddress(...(open ? [view] : [])); });
    return { section, button, content, set, get open() { return open; }, count(total) { button.querySelector('.count').textContent = total; } };
  }
  const agentFold = createFold($('desk-agents'), AGENT_VIEW);
  const pastFold = createFold($('desk-past'), ARCHIVE_VIEW);
  const agentRows = createRows('agen');
  const pastRows = createRows('arsip');
  const agentList = el('ul', { className: 'rows' });
  const idle = el('section', { className: 'idle', hidden: true });
  agentFold.content.append(agentList, idle);

  function drawAgents() {
    const { results, waiting } = arrange(feed);
    agentFold.count(results.length);
    const lines = briefs(results.map(({ entry }) => entry));
    agentRows.draw(agentList, results.map(({ entry }) => entry), (entry) => ({ agents: results.find((found) => found.entry === entry).agents, brief: lines.get(entry.id) }));
    agentRows.done(results.map(({ entry }) => entry));
    const stamp = JSON.stringify(waiting);
    if (idle.dataset.stamp === stamp) return;
    idle.dataset.stamp = stamp;
    idle.hidden = !waiting.length;
    idle.replaceChildren(el('h3', { textContent: 'Belum ada hasil' }), el('dl', {}, ...waiting.flatMap((state) => {
      const name = el('dt', { tabIndex: -1, textContent: nameOf(state.agent) });
      name.dataset.agentRow = state.agent;
      const links = viewsOf(state.agent).map(({ label, hash }) => el('a', { className: 'link', href: hash, textContent: label }));
      return [name, el('dd', {}, [state.reason, state.task && `Tugas terakhir ${TASKS[state.task.state] || 'tercatat'}, ${moment(state.task.at)}.`].filter(Boolean).join(' ') || 'Keterangan belum tersedia.', ...links)];
    })));
  }

  const days = new Map(); // satu kelompok per tanggal, dipakai lagi seperti barisnya
  const full = new Set(); // tanggal yang seluruh versinya sudah diminta
  let allDays = false;
  const older = closing('', () => { allDays = true; drawPast(); });
  function drawPast() {
    const groups = groupsOf(feed.reports, full);
    const shown = allDays ? groups : groups.slice(0, ROWS);
    pastFold.count(feed.reports.length);
    const nodes = shown.map(({ day, rows, total }) => {
      if (!days.has(day)) {
        const list = el('ul', { className: 'rows' });
        const more = closing('', () => { if (full.has(day)) full.delete(day); else full.add(day); drawPast(); });
        more.dataset.focus = 'versi';
        days.set(day, { node: el('section', { className: 'day' }, el('h3'), list, more), list, more });
      }
      const { node, list, more } = days.get(day);
      node.dataset.scope = `hari:${day}`;
      node.firstElementChild.textContent = day === dayOf(new Date()) ? 'Hari ini' : day;
      pastRows.draw(list, rows, () => ({ time: true }));
      more.hidden = total <= ROWS;
      more.textContent = rows.length < total ? `Tampilkan ${total - rows.length} versi lainnya` : 'Tampilkan lima teratas';
      return node;
    });
    older.hidden = shown.length === groups.length;
    older.textContent = `Tampilkan ${groups.length - shown.length} tanggal sebelumnya`;
    place(pastFold.content, groups.length ? [...nodes, older] : [el('p', { textContent: 'Belum ada laporan tersimpan.' })]);
    pastRows.done(feed.reports);
  }

  // ---------- alamat ----------
  // Tautan dari notifikasi, percakapan, kantor, atau alamat lama membuka laporannya di tempat.
  function visit(view, id) {
    shut(linked);
    linked.replaceChildren();
    if (view === AGENT_VIEW) {
      agentFold.set(true, true);
      const found = id && arrange(feed).results.find(({ agents }) => agents.includes(id));
      const row = found && agentRows.get(found.entry.id);
      row?.reader.set(true);
      land(row?.item || root.querySelector(`[data-agent-row="${id}"]`) || agentFold.section, row?.button || root.querySelector(`[data-agent-row="${id}"]`) || agentFold.button);
    } else if (view === ARCHIVE_VIEW) {
      pastFold.set(true, true);
      land(pastFold.section, pastFold.button);
    } else if (view === REPORT_VIEW) {
      const entry = feed.reports.find((item) => item.id === id);
      if (id === latest?.id) { reader.set(true); land($('desk-latest'), $('desk-latest').querySelector('[data-focus=baca]')); return; }
      if (!entry) { visitOld(id); return; }
      full.add(dayOf(entry.created_at));
      allDays = true;
      drawPast();
      pastFold.set(true, true);
      const row = pastRows.get(id);
      row.reader.set(true);
      land(row.item, row.button);
    }
  }
  function land(node, focus) {
    reveal(node);
    if ([document.body, root].includes(document.activeElement)) focus.focus({ preventScroll: true });
  }
  // Versi yang sudah keluar dari daftar masih dapat dibuka dari tautannya.
  async function visitOld(id) {
    const close = closing('Tutup laporan', () => { shut(linked); onAddress(); $('desk-latest').querySelector('[data-focus=baca]')?.focus({ preventScroll: true }); });
    linked.replaceChildren(el('p', { textContent: 'Memuat laporan…' }));
    linked.hidden = false;
    scroller.jump(0);
    try {
      const card = await report(id);
      const entry = { ...card, agent: COORDINATOR, scheduled: false, missing: card.gaps.length, source: [...new Set(card.origins.map((origin) => origin.name))].join(', ') };
      const article = el('article', { className: 'report' }, el('header', {}, el('h3', { textContent: card.title }), statusLabel(card)), ...[facts(entry), figures(entry)].filter(Boolean),
        el('div', { className: 'report-actions' }, ...downloads(card, onNeedCode), askAbout(entry)), el('div', { className: 'report-body' }, ...body(card), close));
      article.dataset.report = id;
      linked.replaceChildren(article);
      onSeen(`laporan:${id}`);
    } catch (error) {
      if (error.code === 401) onNeedCode();
      else linked.replaceChildren(el('p', { textContent: error.message }), close);
    }
  }

  // ---------- pembaruan ----------
  function headline() {
    status.textContent = [new Date().toLocaleDateString('id-ID', { ...WITA, weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }),
      feed?.checked_at ? `sumber terakhir diperiksa ${moment(feed.checked_at)}` : feed && 'waktu pemeriksaan sumber belum tersedia', trouble].filter(Boolean).join(' · ');
  }
  function refresh() {
    const next = arrange(feed).latest;
    if (next?.id === latest?.id && latestHolder.childElementCount) {
      // Laporannya sama; hanya waktu pemeriksaannya yang bisa berubah.
      fresh.hidden = true;
      if (!next || next.checked_at === latest.checked_at) return;
      latest = next;
      latestHolder.querySelector('.facts').replaceWith(facts(next));
    } else if (reader?.open) fresh.hidden = false; // yang sedang dibaca menunggu manajer
    else { fresh.hidden = true; drawLatest(next); }
  }
  function draw() {
    if (!feed) {
      latestHolder.replaceChildren(el('p', { textContent: trouble ? `${trouble[0].toUpperCase()}${trouble.slice(1)}.` : 'Memuat hasil agen…' }));
      return;
    }
    hold(() => { refresh(); drawAgents(); drawPast(); });
    if (target && root.clientHeight) { const [view, id] = target; target = null; visit(view, id); }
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
    }).finally(() => { running = null; });
    return running;
  }
  fresh.addEventListener('click', () => { reader?.set(false); refresh(); onAddress(); scroller.jump(0); latestHolder.querySelector('[data-focus=baca]')?.focus({ preventScroll: true }); });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  setInterval(() => { if (!document.hidden) load(); }, POLL_MS);

  return {
    load,
    hold,
    show(view = '', id = '') {
      headline();
      target = view ? [view, id] : null;
      if (!view) { shut(linked); linked.replaceChildren(); scroller.jump(0); }
      if (!feed || target) draw();
      load();
    },
    latestOf: (id) => {
      const state = feed?.agents.find((agent) => agent.agent === id);
      return { entry: feed?.reports.find((entry) => entry.id === state?.report), reason: state?.reason || '' };
    },
    reset() {
      feed = latest = reader = target = null;
      stamp = '';
      agentRows.reset(); pastRows.reset(); days.clear(); full.clear();
      allDays = false;
      delete idle.dataset.stamp;
      fresh.hidden = true;
      shut(linked);
      for (const holder of [latestHolder, linked, agentList, idle, pastFold.content]) holder.replaceChildren();
      agentFold.count(''); pastFold.count('');
    },
  };
}
