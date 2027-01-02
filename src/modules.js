import { absentLabel, coverageLabel, downloads, el, facts, office } from './reports.js';
import { FUNCTION_VIEW } from './functions.js';
import { moduleSubject, reportBody, reportKpis } from './report-layout.js';
import { growCharts, measure, stagger } from './motion.js';

// Analisis satu fungsi bisnis di panel baca. Backend memutuskan filter yang tersedia dan menyusun dokumennya; dokumen yang
// sama menjadi PDF dan HTML. Mengganti filter tidak membuka halaman lain.
const SLOW_MS = 200;
const LIMIT_MS = 90_000; // membaca sumber langsung bisa lama, tetapi tidak menunggu selamanya

export function functionView({ fn, query: first = '', reader, onNeedCode, onAddress }) {
  const key = `fungsi:${fn.id}`;
  const form = el('form', { className: 'filters scope', hidden: true, ariaLabel: `Filter ${fn.name}` });
  const host = el('div', { className: 'analysis' });
  const about = el('p', { className: 'note', textContent: fn.about });
  let query = first;
  let request = null;
  let shown = null; // { meta, actions, filters } terakhir, dipakai lagi saat kembali dari tampilan lain
  let found = null; // jawaban backend terakhir
  let picked = null; // kotak kalender yang baru dipilih, menunggu isinya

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
  // Satu kotak kalender harga memilih properti dan malamnya lewat filter yang sama, jadi alamat, PDF, dan HTML ikut.
  function pick(row, node, { measures: [{ series }], labels }) {
    const { properti, malam } = form.elements;
    const place = [...properti?.options || []].find(({ textContent }) => textContent.endsWith(series[node.dataset.s].label));
    if (!malam || !place) return;
    properti.value = place.value;
    malam.value = labels[row];
    picked = [row, node.dataset.s];
    if (!choose()) show();
  }
  // Harga malam itu tampil di bawah kalendernya. Bila belum terlihat, kalendernya naik ke tepi atas; di layar yang tidak
  // memuat keduanya, harganya yang naik.
  function show() {
    const [row, s] = picked;
    picked = null;
    const node = host.querySelector(`.plot.calendar [data-row="${row}"][data-s="${s}"]`);
    node?.focus({ preventScroll: true });
    const prices = host.querySelector('.plot.detailed');
    const frame = host.closest('.reader-scroll');
    if (!node || !prices || !frame) return;
    const [calendar, list, room] = [node.closest('.plot'), prices, frame].map((item) => item.getBoundingClientRect());
    if (list.top > room.bottom - 240) reader.glide(list.top - calendar.top > room.height - 160 ? prices.closest('.view, .primary-view') : node.closest('.plot'));
  }
  // Kotak malam dan properti yang sedang tampil tetap ditandai.
  function current() {
    const place = form.elements.properti?.selectedOptions[0]?.textContent || '';
    for (const plot of host.querySelectorAll('.plot.calendar')) {
      const { measures: [{ series }], labels } = found.document.sections.find(({ title }) => title === plot.closest('.chart').dataset.section).chart;
      for (const node of plot.querySelectorAll('.mark')) node.ariaCurrent = String(labels[node.dataset.row] === form.elements.malam?.value && place.endsWith(series[node.dataset.s].label));
    }
  }
  // Angka dengan nama dan satuan yang sama bergulir ke nilai barunya saat filter diganti.
  const known = () => new Map([...host.querySelectorAll('.kpis > div')].map((node) => [node.firstChild.textContent, node.lastChild.textContent]));
  function put(nodes, fresh) {
    host.replaceChildren(...nodes.filter(Boolean));
    host.classList.remove('waiting');
    growCharts(host, host.closest('.reader-scroll'));
    if (fresh) stagger([...host.children].flatMap((node) => (node.matches('.report-body') ? [...node.children] : [node])), { delay: 0.08, y: 18 });
  }
  const absent = (text, ...more) => [el('div', { className: 'absent' }, el('p', { textContent: text }), ...more)];
  function fill() {
    const { filters = [], document = null, reason = '', version = '' } = found;
    drawFilters(filters);
    const row = [form, version && versionBar(version)];
    if (!document) {
      shown = { meta: [about, absentLabel()], actions: [], filters: row };
      put(absent(reason), true);
      return;
    }
    const card = { ...document, files: `modules/${fn.id}`, query };
    const before = known();
    const fresh = !host.querySelector('.report-body');
    const from = new Map(document.kpis.filter(({ label, value }) => { const [a, b] = [measure(before.get(label)), measure(value)]; return a && b && a.unit === b.unit && a.value !== b.value; }).map(({ label }) => [label, before.get(label)]));
    const kept = new Map([...host.querySelectorAll('.chart[data-section]')].map((node) => [node.dataset.section, node]));
    shown = { meta: [facts(card), coverageLabel(document)], actions: downloads(card, onNeedCode), filters: row };
    put([reportKpis(document, from), reportBody(document, { kept, onPick: form.elements.malam && pick })], fresh);
    current();
    if (picked) show();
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
      shown = { meta: [about, missing && absentLabel()], actions: [], filters: [form] };
      put(absent(error.code ? error.message : 'Server tidak menjawab. Coba lagi sebentar.', !missing && again), true);
    } finally {
      clearTimeout(slow);
      if (own === request) { request = null; host.ariaBusy = null; }
    }
    reader.head(key, shown);
  }
  function select(next) {
    if (next === query) return false;
    query = next;
    onAddress(FUNCTION_VIEW, fn.id, query);
    load();
    return true;
  }
  const choose = () => select(new URLSearchParams([...new FormData(form)]).toString());
  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('change', choose);

  return {
    key, name: fn.name, select, reload: load,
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
