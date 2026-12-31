import { rowOf } from './archive.js';
import { briefLabel, coverageLabel, downloads, el, facts, office } from './reports.js';
import { FUNCTION_VIEW } from './functions.js';
import { detailBar, moduleSubject, reportBody, reportKpis } from './report-layout.js';
import { growCharts, measure, stagger } from './motion.js';

// Analisis satu fungsi bisnis di panel baca. Backend memutuskan filter yang tersedia dan menyusun dokumennya; dokumen yang
// sama menjadi PDF dan HTML. Mengganti filter tidak membuka halaman lain.
export const SAVED = 5;
const SLOW_MS = 200;
const LIMIT_MS = 90_000; // membaca sumber langsung bisa lama, tetapi tidak menunggu selamanya

// Versi tersimpan sebagai rincian: lima yang terbaru, selebihnya di arsip.
export function versionsOf(all, { onReport, onArchive }) {
  return { count: all.length, draw() {
    const more = el('button', { type: 'button', className: 'link', textContent: 'Cari di arsip' });
    more.dataset.focus = 'semua-versi';
    more.addEventListener('click', onArchive);
    return [el('ul', { className: 'rows' }, ...all.slice(0, SAVED).map((entry) => rowOf({ focus: entry.id, title: entry.title, detail: entry.finding || '', side: briefLabel(entry), onClick: () => onReport(entry) }))), more];
  } };
}

export function functionView({ fn, query: first = '', reader, entries, onNeedCode, onAddress, onReport, onArchive }) {
  const key = `fungsi:${fn.id}`;
  const form = el('form', { className: 'filters scope', hidden: true, ariaLabel: `Filter ${fn.name}` });
  const host = el('div', { className: 'analysis' });
  const about = el('p', { className: 'note', textContent: fn.about });
  let query = first;
  let request = null;
  let shown = null; // { meta, actions, filters } terakhir, dipakai lagi saat kembali dari rincian
  let found = null; // jawaban backend terakhir
  let opened = ''; // rincian yang terbuka tetap terbuka saat filternya diganti

  function drawFilters(filters) {
    form.hidden = !filters.length;
    const wanted = filters.map(({ name, label, value, options }) => {
      const field = form.elements[name]?.closest('label') || el('label', { className: 'field' }, el('span', { textContent: label }), el('select', { name }));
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
    return el('p', { className: 'edition' }, `Versi briefing ${version}`, latest);
  };
  const versions = () => versionsOf(entries().filter(({ kind }) => fn.kinds.includes(kind)), { onReport, onArchive });
  // Angka dengan nama dan satuan yang sama bergulir ke nilai barunya saat filter diganti.
  const known = () => new Map([...host.querySelectorAll('.kpis > div')].map((node) => [node.firstChild.textContent, node.lastChild.textContent]));
  function put(nodes, fresh) {
    host.replaceChildren(...nodes.filter(Boolean));
    host.classList.remove('waiting');
    growCharts(host, host.closest('.reader-scroll'));
    if (fresh) stagger([...host.children].flatMap((node) => (node.matches('.report-body') ? [...node.children] : [node])), { delay: 0.08, y: 18 });
  }
  const absent = (title, text, ...more) => [el('div', { className: 'absent' }, el('h4', { textContent: title }), el('p', { textContent: text }), ...more), detailBar({ versions: versions() })];
  function fill() {
    const { filters = [], document = null, reason = '', version = '' } = found;
    drawFilters(filters);
    const row = [form, version && versionBar(version)];
    if (!document) {
      shown = { meta: [about], actions: [], filters: row };
      put(absent('Data belum tersedia', reason), true);
      return;
    }
    const card = { ...document, files: `modules/${fn.id}`, query };
    const before = known();
    const fresh = !host.querySelector('.report-body');
    const from = new Map(document.kpis.filter(({ label, value }) => { const [a, b] = [measure(before.get(label)), measure(value)]; return a && b && a.unit === b.unit && a.value !== b.value; }).map(({ label }) => [label, before.get(label)]));
    const kept = new Map([...host.querySelectorAll('.chart[data-section]')].map((node) => [node.dataset.section, node]));
    shown = { meta: [facts(card), coverageLabel(document)], actions: downloads(card, onNeedCode), filters: row };
    put([reportKpis(document, from), reportBody(document, { kept, versions: versions(), opened, onOpen: (name) => { opened = name; } })], fresh);
  }
  async function load() {
    request?.abort();
    const own = request = new AbortController();
    const slow = setTimeout(() => { if (own === request && !host.childElementCount) host.replaceChildren(el('div', { className: 'skeleton' }, el('p', { className: 'sr', textContent: 'Memuat analisis…' }), el('i'), el('i'), el('i'))); }, SLOW_MS);
    if (host.childElementCount) host.classList.add('waiting'); // angka filter lama tidak terbaca di bawah filter baru
    host.ariaBusy = 'true';
    try {
      const answer = await office(`modules/${fn.id}${query && `?${query}`}`, 'json', AbortSignal.any([own.signal, AbortSignal.timeout(LIMIT_MS)]));
      if (own !== request) return;
      found = answer;
      fill();
    } catch (error) {
      if (own !== request) return;
      if (error.code === 401) { onNeedCode(); return; }
      const again = el('button', { type: 'button', className: 'retry', textContent: 'Coba lagi' });
      again.addEventListener('click', load);
      const missing = error.code === 503 || error.code === 404;
      found = null;
      shown = { meta: [about], actions: [], filters: [form] };
      put(absent(missing ? 'Data belum tersedia' : 'Analisis belum dapat dimuat', error.code ? error.message : 'Server tidak menjawab. Coba lagi sebentar.', !missing && again), true);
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
    key, name: fn.name, select,
    get address() { return [FUNCTION_VIEW, fn.id, query]; },
    // Pertanyaan manajer membawa filter yang sedang tampil, juga selama isinya masih dimuat.
    get subject() { return moduleSubject(fn, query, request ? {} : found || {}); },
    draw() {
      // Kembali dari satu versi tersimpan memakai hasil yang sudah dibaca.
      if (!shown && !request) load();
      return { title: fn.name, meta: shown?.meta || [about], actions: shown?.actions, filters: shown?.filters || [form], content: [host] };
    },
  };
}
