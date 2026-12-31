import { rowOf } from './archive.js';
import { body, briefLabel, coverageLabel, downloads, el, facts, figures, office, statusLabel } from './reports.js';
import { FUNCTION_VIEW } from './functions.js';
import { opsBriefing, opsDetails, summarize } from './report.js';
import { growCharts, measure, stagger } from './motion.js';

// Analisis satu fungsi bisnis di panel baca: filter, grafik, temuan, dan riwayatnya. Backend memutuskan filter yang
// tersedia dan menyusun dokumennya; dokumen yang sama menjadi PDF dan HTML. Mengganti filter tidak membuka halaman lain.
const SAVED = 3;
const SLOW_MS = 200;
const LIMIT_MS = 90_000; // membaca sumber langsung bisa lama, tetapi tidak menunggu selamanya

// Operations masih memakai laporan ruangnya sendiri, bukan dokumen laporan.
function operations(report) {
  const brief = opsBriefing(report);
  const row = ({ label, value, id, note }) => el('li', {}, el('span', { textContent: label }), value && el('b', { textContent: value }), (id || note) && el('small', { textContent: [id, note].filter(Boolean).join(' · ') }));
  const part = (title, ...children) => el('section', {}, el('h4', { textContent: title }), ...children);
  const priorities = brief.priorities.map(({ id, category, status }) => { const node = row({ label: category || id, id: category && id, note: status }); node.dataset.id = id; return node; });
  const synthetic = Boolean(summarize(report)?.badges.includes('Sintetis'));
  return {
    meta: [statusLabel({ status: 'parsial', period: brief.businessDate, synthetic }), el('p', { className: 'note', textContent: brief.source })],
    content: [el('div', { className: 'report-body ops' }, el('div', { className: 'evidence' },
      part('Prioritas', priorities.length ? el('ol', { className: 'plain' }, ...priorities) : el('p', { textContent: brief.noPriorities || 'Belum ada prioritas pada laporan ini.' }), brief.proposal && priorities.length > 0 && el('p', { className: 'note', textContent: `[USULAN] Urutan prioritas ${brief.rules.replace(/^usulan[: ]*/i, '')}.` }))),
    el('div', { className: 'reading' }, ...opsDetails(report).map(({ title, rows }) => part(title, el('ul', { className: 'plain' }, ...rows.map(row))))))],
    ask: { title: 'Operations', period: brief.businessDate, property: '', kind: 'guest-happiness' },
  };
}

export function functionView({ fn, query: first = '', reader, entries, ask, onNeedCode, onAddress, onReport, onArchive }) {
  const key = `fungsi:${fn.id}`;
  const form = el('form', { className: 'filters scope', hidden: true, ariaLabel: `Filter ${fn.name}` });
  const host = el('div', { className: 'analysis' });
  const past = el('section', { className: 'saved' });
  const about = el('p', { className: 'note', textContent: fn.about });
  let query = first;
  let request = null;
  let shown = null; // { meta, actions } terakhir, dipakai lagi saat kembali dari rincian

  function drawFilters(filters) {
    form.hidden = !filters.length;
    const wanted = filters.map(({ name, label, value, options }) => {
      const field = form.elements[name]?.closest('label') || el('label', {}, el('span', { textContent: label }), el('select', { name }));
      const select = field.lastElementChild;
      select.dataset.focus = name;
      const stamp = JSON.stringify(options);
      if (select.dataset.stamp !== stamp) { select.dataset.stamp = stamp; select.replaceChildren(...options.map(([id, text]) => el('option', { value: id, textContent: text }))); }
      select.value = value;
      return field;
    });
    // Filter yang tetap ada tidak dilepas, jadi fokusnya bertahan.
    for (const node of [...form.children]) if (!wanted.includes(node)) node.remove();
    for (const node of wanted) if (!node.isConnected || node.parentElement !== form) form.append(node);
  }
  const versionBar = (version) => {
    const latest = el('button', { type: 'button', className: 'link', textContent: 'Tampilkan data terbaru' });
    latest.addEventListener('click', () => select(''));
    return el('p', { className: 'note', textContent: `Versi briefing ${version}. ` }, latest);
  };
  function drawPast() {
    const all = entries().filter(({ kind }) => fn.kinds.includes(kind));
    past.hidden = !all.length;
    if (!all.length) return;
    const more = el('button', { type: 'button', className: 'link', textContent: `Semua ${all.length} versi` });
    more.dataset.focus = 'semua-versi';
    more.addEventListener('click', onArchive);
    past.replaceChildren(el('header', {}, el('h4', { textContent: 'Versi tersimpan' }), more), el('ul', { className: 'rows' }, ...all.slice(0, SAVED).map((entry) => rowOf({ focus: entry.id, title: entry.title, detail: entry.finding || '', side: briefLabel(entry), onClick: () => onReport(entry) }))));
  }
  // Angka dengan nama dan satuan yang sama bergulir ke nilai barunya saat filter diganti.
  const known = () => new Map([...host.querySelectorAll('.kpis > div')].map((node) => [node.firstChild.textContent, node.lastChild.textContent]));
  function put(nodes, fresh) {
    host.replaceChildren(...nodes.filter(Boolean));
    host.classList.remove('waiting');
    growCharts(host, host.closest('.reader-scroll'));
    if (fresh) stagger([...host.children].flatMap((node) => (node.matches('.report-body') ? [...node.children] : [node])), { delay: 0.08, y: 18 });
  }
  function fill({ filters = [], document = null, reason = '', version = '' }) {
    drawFilters(filters);
    if (!document) {
      shown = { meta: [about, version && versionBar(version)], actions: [] };
      put([el('div', { className: 'absent' }, el('h4', { textContent: 'Data belum tersedia' }), el('p', { textContent: reason }))], true);
      return;
    }
    const card = { ...document, files: `modules/${fn.id}`, query };
    const before = known();
    const fresh = !host.querySelector('.report-body');
    const from = new Map(document.kpis.filter(({ label, value }) => { const [a, b] = [measure(before.get(label)), measure(value)]; return a && b && a.unit === b.unit && a.value !== b.value; }).map(({ label }) => [label, before.get(label)]));
    const kept = new Map([...host.querySelectorAll('.chart[data-section]')].map((node) => [node.dataset.section, node]));
    shown = { meta: [coverageLabel(document), facts(card), version && versionBar(version)], actions: [...downloads(card, onNeedCode), ask({ ...document, id: undefined })] };
    put([figures(document, from), body(document, null, kept)], fresh);
  }
  async function load() {
    request?.abort();
    const own = request = new AbortController();
    const slow = setTimeout(() => { if (own === request && !host.childElementCount) host.replaceChildren(el('div', { className: 'skeleton' }, el('p', { className: 'sr', textContent: 'Memuat analisis…' }), el('i'), el('i'), el('i'))); }, SLOW_MS);
    if (host.childElementCount) host.classList.add('waiting'); // angka filter lama tidak terbaca di bawah filter baru
    host.ariaBusy = 'true';
    try {
      const signal = AbortSignal.any([own.signal, AbortSignal.timeout(LIMIT_MS)]);
      if (fn.id === 'operations') {
        const found = operations(await office('rooms/operations-performance/report', 'json', signal));
        if (own !== request) return;
        shown = { meta: found.meta, actions: [ask(found.ask)] };
        put(found.content, true);
      } else {
        const found = await office(`modules/${fn.id}${query && `?${query}`}`, 'json', signal);
        if (own !== request) return;
        fill(found);
      }
    } catch (error) {
      if (own !== request) return;
      if (error.code === 401) { onNeedCode(); return; }
      const again = el('button', { type: 'button', className: 'retry', textContent: 'Coba lagi' });
      again.addEventListener('click', load);
      const missing = error.code === 503 || error.code === 404;
      shown = { meta: [about], actions: [] };
      put([el('div', { className: 'absent' }, el('h4', { textContent: missing ? 'Data belum tersedia' : 'Analisis belum dapat dimuat' }), el('p', { textContent: error.code ? error.message : 'Server tidak menjawab. Coba lagi sebentar.' }), !missing && again)], true);
    } finally {
      clearTimeout(slow);
      if (own === request) { request = null; host.ariaBusy = null; }
    }
    reader.head(key, shown);
  }
  function select(next) {
    if (next === query) return;
    query = next;
    onAddress(FUNCTION_VIEW, fn.id, query);
    load();
  }
  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('change', () => select(new URLSearchParams([...new FormData(form)]).toString()));

  return {
    key, name: fn.name, select, refresh: drawPast,
    get address() { return [FUNCTION_VIEW, fn.id, query]; },
    draw() {
      drawPast();
      // Kembali dari satu versi tersimpan memakai hasil yang sudah dibaca.
      if (!shown && !request) load();
      return { title: fn.name, meta: shown?.meta || [about], actions: shown?.actions, content: [form, host, past] };
    },
  };
}
