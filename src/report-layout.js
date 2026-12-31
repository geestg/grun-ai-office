import { chart } from './chart.js';
import { icon } from './icons.js';
import { growCharts } from './motion.js';
import { dataDate, el, figures, meaningful, table } from './reports.js';

// Satu susunan untuk setiap laporan, analisis fungsi bisnis, dan temuan Morning Board: angka utama, grafik utama, temuan,
// rekomendasi, grafik pembanding, lalu rincian yang tertutup sampai dibuka. Kepalanya digambar reader.js dari headOf.
export const KPIS = 5;
export const TOP = 3;
const PICK_MS = 520; // sesudah panelnya selesai tumbuh
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

// Setiap grafik satu pandangan. Grafik dengan skala bersama dibaca berdampingan, jadi dihitung satu.
export function viewsOf(sections) {
  const out = [];
  for (const section of sections.filter((item) => item.chart)) {
    const last = out.at(-1);
    if (section.chart.shared && last?.shared) last.sections.push(section);
    else out.push({ title: section.title, shared: Boolean(section.chart.shared), sections: [section] });
  }
  for (const view of out) if (view.sections.length > 1) view.title = view.sections[0].chart.title;
  return out;
}
// Paling banyak tiga temuan yang tidak mengulang angka utama, dan tiga rekomendasi. `more` bila masih ada yang lain.
export function summaryOf({ findings, recommendations, kpis }) {
  const told = meaningful(findings, kpis.slice(0, KPIS));
  return { insights: told.slice(0, TOP), actions: recommendations.slice(0, TOP), more: told.length > TOP || recommendations.length > TOP };
}
export function points({ insights, actions }) {
  const list = (title, tag, items) => items.length > 0 && el('section', {}, el('h4', { textContent: title }), el(tag, { className: 'points' }, ...items.map((textContent) => el('li', { textContent }))));
  return el('div', { className: 'summary' }, list('Temuan', 'ul', insights), list('Rekomendasi', 'ol', actions));
}

// ---------- rincian ----------
const pairs = (items) => el('dl', { className: 'gaps' }, ...items.flatMap(([title, text]) => [el('dt', { textContent: title }), el('dd', { textContent: text })]));
// Tabel semua bagian, satu per satu. Tabel yang dipilih dari grafik menandai barisnya.
function tables(sections) {
  const host = el('div', { className: 'table-host' });
  const show = (at, row) => {
    const section = sections[at];
    host.replaceChildren(table(section), ...(section.note ? [el('p', { className: 'note', textContent: section.note })] : []));
    if (picker) picker.value = at;
    if (row === undefined) return;
    const found = host.querySelectorAll('tbody tr')[row];
    found?.classList.add('picked');
    found?.scrollIntoView({ block: 'nearest', behavior: still() ? 'auto' : 'smooth' });
  };
  const picker = sections.length > 1 && el('select', { name: 'tabel' }, ...sections.map(({ title }, at) => el('option', { value: at, textContent: title })));
  if (picker) picker.addEventListener('change', () => show(Number(picker.value)));
  show(0);
  return { nodes: [picker && el('label', { className: 'field' }, el('span', { textContent: 'Tabel' }), picker), host].filter(Boolean), show };
}

// `versions` = { count, draw() }. `opened` adalah nama rincian yang terbuka sebelum isinya diganti, misalnya oleh filter.
export function detailBar({ document = null, versions, opened = '', onOpen = () => {} }) {
  const all = document?.sections || [];
  const extra = document && document.kpis.length > KPIS ? [{ title: 'Semua angka utama', head: ['Ukuran', 'Nilai'], numeric: [false, true], rows: document.kpis.map(({ label, value }) => [label, value]) }] : [];
  const grids = [...all.filter(({ rows }) => rows?.length), ...extra];
  const notes = all.filter(({ note }) => note).map(({ title, note }) => [title, note]);
  let grid = null;
  const parts = [
    grids.length && ['tabel', 'Tabel', 0, () => (grid = tables(grids)).nodes],
    document && ['metode', 'Metodologi', 0, () => [pairs([['Periode data', document.period], ...notes])]],
    document?.gaps.length && ['kosong', 'Data belum tersedia', document.gaps.length, () => [pairs(document.gaps.map(({ title, reason }) => [title, reason]))]],
    document?.origins.length && ['sumber', 'Sumber', 0, () => [
      el('ul', { className: 'points' }, ...document.origins.map((origin) => el('li', { textContent: `${origin.name}: ${origin.scope}. ${origin.time ? `Waktu sumber ${origin.time}` : 'Waktu sumber belum tersedia'}, ${origin.status}.` }))),
      document.steps?.length > 0 && el('ol', { className: 'points' }, ...document.steps.map((step) => el('li', { textContent: `${step.agent}: ${step.done}.` })))]],
    document && summaryOf(document).more && ['semua', 'Semua temuan', document.findings.length + document.recommendations.length, () => [points({ insights: document.findings, actions: document.recommendations })]],
    versions?.count && ['versi', 'Riwayat versi', versions.count, versions.draw],
  ].filter(Boolean);
  if (!parts.length) return null;
  const pane = el('div', { className: 'detail-pane', id: 'detail-pane', hidden: true });
  const buttons = new Map();
  function open(name) {
    const part = parts.find(([id]) => id === name);
    for (const [id, button] of buttons) button.ariaExpanded = String(id === part?.[0]);
    grid = null;
    pane.hidden = !part;
    pane.dataset.detail = part?.[0] || '';
    pane.replaceChildren(...(part ? part[3]().filter(Boolean) : []));
    onOpen(part?.[0] || '');
  }
  const bar = el('div', { className: 'detail-bar', role: 'group', ariaLabel: 'Rincian' }, ...parts.map(([id, label, count]) => {
    const button = el('button', { type: 'button', ariaExpanded: 'false' }, label, count > 0 && el('span', { className: 'count', textContent: count }));
    button.insertAdjacentHTML('beforeend', icon('chevron-down'));
    button.setAttribute('aria-controls', 'detail-pane');
    button.dataset.focus = `rincian-${id}`;
    button.addEventListener('click', () => {
      open(button.ariaExpanded === 'true' ? '' : id);
      if (!pane.hidden) pane.scrollIntoView({ block: 'nearest', behavior: still() ? 'auto' : 'smooth' });
    });
    buttons.set(id, button);
    return button;
  }));
  const node = el('section', { className: 'detail', ariaLabel: 'Rincian laporan' }, bar, pane);
  // Elemen grafik yang dipilih membuka tabelnya dan menandai barisnya: angka di grafik selalu dapat diperiksa.
  node.pick = (title, row) => {
    const at = grids.findIndex((section) => section.title === title);
    if (at < 0) return;
    if (!grid) open('tabel');
    grid.show(at, row);
  };
  if (opened) open(opened);
  return node;
}

// ---------- isi laporan ----------
// `kept` berisi grafik yang sudah tampil menurut judul bagiannya. Grafik dengan bentuk yang sama dipakai lagi, jadi batang
// dan garisnya bergerak dari nilai lama saat filternya diganti. `pick` = [judul bagian, baris] dari grafik di kartunya.
export function reportBody(document, { pick, kept, versions, opened, onOpen } = {}) {
  const [lead, ...others] = viewsOf(document.sections);
  const detail = detailBar({ document, versions, opened, onOpen });
  const drawn = (section) => {
    const old = kept?.get(section.title);
    const figure = old?.renew(section.chart) ? old : chart(section.chart, { onPick: (row) => figure.closest('.report-body').querySelector('.detail')?.pick(figure.dataset.section, row) });
    figure.dataset.section = section.title;
    return figure;
  };
  const view = ({ sections }) => (sections.length === 1 ? drawn(sections[0])
    : el('div', { className: 'multiples', role: 'group', ariaLabel: sections[0].chart.purpose }, ...sections.map((section) => el('div', {}, el('h5', { textContent: section.title }), drawn(section)))));
  const primary = lead && el('section', { className: 'primary-view' }, el('h4', { textContent: lead.sections[0].chart.purpose }), view(lead));
  let secondary = null;
  if (others.length) {
    const held = others.findIndex(({ sections }) => kept?.has(sections[0].title) && kept.get(sections[0].title).closest('.secondary-view'));
    let at = Math.max(held, 0);
    const host = el('div');
    const purpose = el('h4');
    const show = () => { purpose.textContent = others[at].sections[0].chart.purpose; host.replaceChildren(view(others[at])); };
    const tabs = others.length > 1 && el('div', { className: 'measures', role: 'group', ariaLabel: 'Grafik pembanding' }, ...others.map(({ title }, index) => {
      const button = el('button', { type: 'button', textContent: title, ariaPressed: String(index === at) });
      button.addEventListener('click', () => {
        at = index;
        [...tabs.children].forEach((other, place) => { other.ariaPressed = String(place === at); });
        show();
        growCharts(host, host.closest('.reader-scroll'));
      });
      return button;
    }));
    show();
    secondary = el('section', { className: 'secondary-view' }, tabs, purpose, host);
  }
  if (pick) setTimeout(() => detail?.pick(...pick), PICK_MS);
  const summary = points(summaryOf(document));
  return el('div', { className: `report-body${lead ? '' : ' plain'}` }, primary, summary.childElementCount > 0 && summary, secondary, detail);
}
export const reportKpis = (document, from) => figures({ kpis: document.kpis.slice(0, KPIS) }, from);

// ---------- konteks percakapan ----------
// Yang ikut bersama pertanyaan manajer: laporan tersimpan menurut ID dan versinya, atau analisis menurut filternya.
export const editionOf = (id) => /^\d{4}-\d{2}-\d{2}\.\d+/.exec(id)?.[0] || id.slice(0, 8);
export function reportSubject(entry) {
  const [name] = entry.title.replace(/^Laporan /, '').split(' · ');
  return { key: `laporan:${entry.id}`, report: entry.id, kind: entry.kind, property: entry.property,
    label: [name, entry.property, dataDate(entry.period), `versi ${editionOf(entry.id)}`].filter(Boolean).join(' · ') };
}
export function moduleSubject(fn, query, { filters = [], document = null } = {}) {
  const chosen = filters.filter(({ name }) => !['periode', 'rentang'].includes(name)).map(({ value, options }) => options.find(([id]) => id === value)?.[1]);
  const spans = filters.filter(({ name }) => name === 'rentang').map(({ value, options }) => options.find(([id]) => id === value)?.[1]);
  return { key: `fungsi:${fn.id}?${query}`, module: fn.id, query, kind: document?.kind, property: document?.property || '',
    label: [...new Set([fn.name, ...chosen, document && dataDate(document.period), ...spans])].filter(Boolean).join(' · ') };
}
