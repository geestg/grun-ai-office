import { getCode } from './chat.js';
import { versionNote } from './linkedin.js';

// Laporan Sales Production di panel Reporting Desk. Backend menghitung semua angka; di sini hanya ditampilkan.
export const SALES_AGENT = 'reporting-desk';
export const SALES_VIEW = 'sales-production';

const $ = (id) => document.getElementById(id);
const EMPTY = 'data belum tersedia';
const UNVERIFIED = 'target belum terverifikasi';
const number = (value) => value.toLocaleString('id-ID');
const rupiah = (value) => (value === null ? '—' : `Rp${number(Math.round(Number(value)))}`);
const day = (iso, options = { day: 'numeric', month: 'long', year: 'numeric' }) => new Date(`${iso}T00:00:00Z`).toLocaleDateString('id-ID', { timeZone: 'UTC', ...options });

// Urutan grup blok Channels di acuan.
const MIX_ORDER = ['Direct', 'Event', 'OTA', 'Agen & wholesale', 'Belum terpetakan'];
const million = (value) => (value === null ? '—' : `${(Number(value) / 1e6).toLocaleString('id-ID', { minimumFractionDigits: 2, maximumFractionDigits: 2 })} jt`);
const change = (value) => {
  if (value === null) return '—';
  // Setengah dibulatkan menjauhi nol, sama dengan Rust di chat dan Morning Board.
  const whole = Math.sign(value) * Math.round(Math.abs(value));
  return `${whole > 0 ? '+' : whole < 0 ? '−' : ''}${number(Math.abs(whole))}%`;
};

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  const { data, style, ...rest } = props;
  Object.assign(node, rest);
  Object.assign(node.dataset, data);
  Object.assign(node.style, style);
  node.append(...children);
  return node;
}
const note = (text) => el('p', { className: 'note', textContent: text });
const cell = (main, ...subs) => el('td', {}, main, ...subs.filter(Boolean).map((textContent) => el('small', { textContent })));
const name = (text) => el('th', { scope: 'row', textContent: text });
const table = (heads, rows) => el('table', {},
  el('thead', {}, el('tr', {}, ...heads.map((textContent) => el('th', { scope: 'col', textContent })))),
  el('tbody', {}, ...rows.map((cells) => el('tr', {}, ...cells))));

function summary(r) {
  const period = r.period_start === r.period_end ? day(r.period_end) : `${day(r.period_start)} sampai ${day(r.period_end)}`;
  const rows = r.totals && [
    ['Booking', number(r.totals.bookings)], ['Room nights', number(r.totals.room_nights)],
    ['Revenue booked', rupiah(r.totals.revenue_idr)], ['ADR', rupiah(r.totals.adr_idr)],
  ];
  return [
    el('h3', { textContent: 'Pick Up' }),
    el('p', { textContent: `${r.property} · tanggal booking ${period} (WITA)` }),
    note(`${r.source} · pemuatan ${r.loaded_at || EMPTY} · status ${r.status}${r.snapshot_version ? ` · snapshot v${r.snapshot_version}` : ''}`),
    rows
      ? el('dl', { className: 'totals' }, ...rows.flatMap(([label, value]) => [el('dt', { textContent: label }), el('dd', { textContent: value })]))
      : el('p', { textContent: r.status === 'gagal dibaca' ? 'Supabase gagal dibaca. Coba muat ulang.' : `Produksi: ${EMPTY}.` }),
    ...(r.coverage ? [note(r.coverage)] : []),
    ...(r.direct ? [note('Dibaca langsung dari VHP untuk tanggal di luar cakupan Supabase. Sumber resmi tetap Supabase sampai rekonsiliasinya diterima.')] : []),
    ...(r.groups ? [table(['Grup', 'Room nights', 'Revenue booked'], r.groups.map((row) => [
      name(row.label),
      cell(number(row.room_nights), row.nights_share === null ? '—' : `${number(row.nights_share)}%`),
      cell(rupiah(row.revenue_idr), `ADR ${rupiah(row.adr_idr)} · ${number(row.bookings)} booking`),
    ]))] : []),
    ...(r.comparisons.length ? [table(['Dibanding', 'Room nights', 'Revenue booked'], r.comparisons.map((row) => [
      el('th', { scope: 'row' }, row.label, el('small', { textContent: span(row.start, row.end) })),
      cell(change(row.room_nights), number(row.totals.room_nights)),
      cell(change(row.revenue), rupiah(row.totals.revenue_idr)),
    ]))] : []),
    note('Booking batal dan complimentary tidak dihitung. Direct memuat WhatsApp, website, walk-in, dan event. Persentase kamar menunggu kapasitas resmi.'),
  ];
}

function span(start, end) {
  const short = { day: 'numeric', month: 'short', year: 'numeric' };
  return start === end ? day(end, short) : `${day(start, { day: 'numeric', month: 'short' })}–${day(end, short)}`;
}

function matrix(r) {
  const known = r.matrix.filter((column) => column.cells);
  if (!known.length) return [el('p', { textContent: 'Data belum tersedia.' })];
  const short = (property) => property.replace(/^GRÜN /, '');
  const labels = [...new Set(known.flatMap((column) => column.cells.map((row) => row.label)))]
    .sort((a, b) => (a === 'Semua kanal') - (b === 'Semua kanal'));
  const missing = r.matrix.filter((column) => !column.cells).map((column) => short(column.property));
  return [
    table(['Kanal VHP', ...known.map((column) => short(column.property))], labels.map((label) => [name(label), ...known.map((column) => {
      const found = column.cells.find((row) => row.label === label);
      if (!found) return cell('—');
      const node = cell(million(found.adr_idr), `${number(found.per_day)} RN/hari`);
      node.classList.toggle('thin', found.thin);
      return node;
    })])),
    note(`Angka atas ADR dalam juta rupiah, angka bawah room nights per hari. Abu-abu: kurang dari satu room night per hari.${missing.length ? ` ${missing.join(' dan ')}: ${EMPTY}.` : ''}`),
  ];
}

function byChannel(r) {
  const [lastYear, lastMonth, month] = r.by_channel.periods;
  return [
    note(`Tanggal booking ${span(...month)}, dibanding ${span(...lastMonth)} (MoM) dan ${span(...lastYear)} (YoY).`),
    table(['Kanal', 'Room nights', 'Revenue booked'], r.by_channel.rows.map((row) => {
      const cells = [name(row.label),
        cell(number(row.room_nights[2]), `MoM ${change(row.mom_nights)}`, `YoY ${change(row.yoy_nights)}`),
        cell(rupiah(row.revenue_idr[2]), `MoM ${change(row.mom_revenue)}`, `YoY ${change(row.yoy_revenue)}`)];
      if (row.total) cells.forEach((node) => node.classList.add('sum'));
      return cells;
    })),
  ];
}

function prices(r) {
  const check = r.prices;
  if (!check) return [el('p', { textContent: 'Data belum tersedia. Belum ada harga tampil tersimpan untuk inap malam ini.' })];
  const at = Math.max(0, check.properties.findIndex((scan) => r.property.endsWith(scan.property)));
  const chosen = check.properties[at];
  const scans = [...new Set(check.properties.map((scan) => scan.checked_at).filter(Boolean))];
  const low = check.properties.filter((scan) => scan.lowest).map((scan) => `${scan.property} ${scan.lowest[0]} ${change(scan.lowest[1])}`);
  const rows = check.platforms.filter((row) => row.prices[at]);
  return [
    ...(low.length ? [el('p', { textContent: `Termurah dibanding Situs Resmi: ${low.join(', ')}.` })] : []),
    ...(rows.length ? [table(['Platform', chosen.property, 'Rata-rata'], [
      [name('Situs Resmi'), cell(chosen.official === null ? 'belum sebanding' : rupiah(chosen.official)), cell('')],
      ...rows.map((row) => [name(row.name),
        cell(rupiah(row.prices[at].amount), row.prices[at].difference_pct === null ? 'belum sebanding'
          : `${change(row.prices[at].difference_pct)} · ${row.prices[at].difference_idr < 0 ? '−' : '+'}${rupiah(Math.abs(row.prices[at].difference_idr))}`),
        cell(change(row.average_pct))]),
    ])] : [el('p', { textContent: chosen.checked_at
      ? `Google Hotels tidak menampilkan harga ${chosen.property} untuk malam ini. Dipindai ${chosen.checked_at}.`
      : `${chosen.property}: ${EMPTY}.` })]),
    note(`Inap ${span(check.check_in, check.check_out)}, 1 kamar, 2 dewasa, termasuk pajak dan biaya. Dipindai ${scans.join(' dan ')}. Rata-rata memakai properti yang punya harga.`),
  ];
}

function fillUp(r) {
  return [
    ...r.fill.map((row) => {
      const sold = row.sold === null ? EMPTY : `${number(row.sold)} terjual per hari${row.last_year === null ? '' : ` · tahun lalu ${number(row.last_year)}`}`;
      // Tanpa kapasitas resmi tidak ada persentase atau batang, hanya room nights aktual.
      if (row.need === null) return el('div', { className: 'fill-row' }, el('span', { textContent: row.property }), note(`${sold} · ${UNVERIFIED}`));
      const scale = Math.max(row.need, row.sold || 0) * 1.1;
      return el('div', { className: 'fill-row' },
        el('span', { textContent: row.property }),
        el('strong', { textContent: row.percent === null ? '—' : `${row.percent}%` }),
        el('div', { className: 'track', title: row.sold === null ? EMPTY : `${number(row.sold)} dari ${number(row.need)} room nights per hari` },
          ...(row.sold === null ? [] : [el('i', { style: { width: `${(row.sold / scale) * 100}%` } })]),
          el('s', { style: { left: `${(row.need / scale) * 100}%` } })),
        note(`${sold} · target ${number(row.need)} (80% dari ${row.rooms} kamar)`));
    }),
    note(r.capacity_note),
  ];
}

function channels(r) {
  if (r.channels_failed) return [el('p', { textContent: 'Rincian kanal gagal dibaca dari Supabase. Coba muat ulang.' })];
  if (!r.channels) return [el('p', { textContent: `Data belum tersedia. Kanal tampil bila totalnya cocok dengan view harian pada pemuatan yang sama.` })];
  const mix = new Map();
  for (const group of MIX_ORDER) {
    const rows = r.channels.filter((row) => row.group === group);
    if (rows.length) mix.set(group, rows.reduce((sum, row) => sum + (row.share || 0), 0));
  }
  return [
    el('div', { className: 'mix', role: 'img', ariaLabel: `Porsi revenue: ${[...mix].map(([group, share]) => `${group} ${number(Math.round(share * 10) / 10)}%`).join(', ')}` },
      ...[...mix].map(([group, share]) => el('i', { data: { group }, title: `${group}: ${number(Math.round(share * 10) / 10)}% revenue`, style: { flexGrow: share } }))),
    el('table', {},
      el('thead', {}, el('tr', {}, ...['Kanal VHP', 'Room nights', 'Revenue booked'].map((textContent) => el('th', { scope: 'col', textContent })))),
      el('tbody', {}, ...r.channels.map((row) => el('tr', {},
        el('th', { scope: 'row' }, el('span', { className: 'group', data: { group: row.group } }), row.label, el('small', { textContent: `${row.group} · ${number(row.bookings)} booking` })),
        cell(number(row.room_nights), `ADR ${rupiah(row.adr_idr)}`),
        cell(rupiah(row.revenue_idr), row.share === null ? '—' : `${number(row.share)}%`, row.last_year_idr !== null && `Tahun lalu ${rupiah(row.last_year_idr)}`)))),
      el('tfoot', {}, el('tr', {}, el('th', { scope: 'row', textContent: 'Total' }), el('td', { textContent: number(r.totals.room_nights) }), el('td', { textContent: rupiah(r.totals.revenue_idr) })))),
    note(r.direct ? 'Total kanal dihitung dari bacaan VHP yang sama.' : 'Total kanal cocok dengan view harian pada pemuatan yang sama.'),
  ];
}

function dayByDay(r) {
  const target = r.fill.find((row) => row.property === r.property).need;
  const top = Math.max(target || 1, ...r.days.map((item) => item.room_nights || 0)) * 1.25;
  const known = r.days.filter((item) => item.room_nights !== null);
  const every = Math.ceil(r.days.length / 14);
  return [
    el('div', { className: 'days', role: 'img', ariaLabel: `Room nights per tanggal booking. ${known.map((item) => `${day(item.date)}: ${item.room_nights}`).join('; ') || EMPTY}.` },
      ...r.days.map(({ date, room_nights: nights }) => (nights === null
        ? el('div', { className: 'empty', title: `${day(date)}: ${EMPTY}` }, el('i'))
        : el('div', { title: `${day(date)}: ${number(nights)} room nights` }, ...(r.days.length <= 14 ? [number(nights)] : []), el('i', { style: { height: `${(nights / top) * 100}%` } })))),
      ...(target === null ? [] : [el('s', { style: { bottom: `${(target / top) * 100}%` } })])),
    el('div', { className: 'day-labels', ariaHidden: 'true' }, ...r.days.map(({ date }, i) => el('span', { textContent: (r.days.length - 1 - i) % every ? '' : Number(date.slice(8)) }))),
    ...(target === null ? [] : [note(`Garis putus-putus: target ${number(target)} per hari.`)]),
    ...(r.day_average === null ? [] : [note(`Rata-rata ${number(r.day_average)} room nights per hari.`)]),
    ...(known.length < r.days.length ? [note(`Arsir: ${r.days.length - known.length} dari ${r.days.length} tanggal, ${EMPTY}.`)] : []),
  ];
}

function roomNights(r) {
  return [
    table(['Tanggal inap', 'Kamar in-house', 'Complimentary'], r.nights.map((night) => [name(day(night.date)), cell(number(night.rooms)), cell(number(night.complimentary))])),
    note('Dari daftar tamu in-house VHP, termasuk complimentary. Revenue per malam menunggu keputusan definisi V11.'),
  ];
}

export function createSales({ onNeedCode, onAsk, onLatest }) {
  const form = $('sales-form');
  const status = $('sales-status');
  const report = $('sales-report');
  const retry = $('sales-retry');
  let request = null;
  let version = '';
  let shown = null;
  const versionBar = versionNote($('sales-version'), onLatest);
  const selection = () => Object.fromEntries(new FormData(form));

  function fill(r) {
    shown = { property: r.property.replace(/^GRÜN /, ''), period: day(r.period_end) };
    const block = (title, ...content) => [el('h3', { textContent: title }), ...content];
    report.replaceChildren(
      ...(r.synthetic ? [el('span', { className: 'fixture', textContent: 'Fixture sintetis' })] : []),
      ...summary(r),
      ...block('Fill-up target', ...fillUp(r)),
      ...block('Channels', ...channels(r)),
      ...block('Property × Channel', ...matrix(r)),
      ...block('Price check Google Hotels', ...prices(r)),
      ...(r.by_channel ? block('Sales by Channels', ...byChannel(r)) : []),
      ...block('Day by day', ...dayByDay(r)),
      ...(r.nights?.length ? block('Room Production', ...roomNights(r)) : []),
      ...r.gaps.flatMap((gap) => block(gap.block, el('p', { textContent: `Data belum tersedia. ${gap.needs}` }))),
    );
  }

  // Dari briefing: 'sales-production/versi' membaca laporan yang tersimpan bersama briefing itu.
  async function load(view = SALES_VIEW) {
    version = view.split('/')[1] || '';
    versionBar(version);
    form.hidden = Boolean(version);
    request?.abort();
    const current = request = new AbortController();
    const key = version || JSON.stringify(selection());
    const query = version ? { briefing: version } : selection();
    // Angka pilihan lama tidak boleh terbaca di bawah pilihan baru.
    if (report.dataset.key !== key) report.classList.add('waiting');
    retry.hidden = true;
    status.textContent = report.hidden ? 'Memuat laporan…' : '';
    try {
      const response = await fetch(`/api/office/sales-production?${new URLSearchParams(query)}`, { headers: { 'x-access-code': getCode() }, signal: current.signal });
      if (response.status === 401) { onNeedCode(); return; }
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const data = await response.json();
      if (request !== current) return;
      fill(data);
      report.dataset.key = key;
      report.hidden = false;
      report.classList.remove('waiting');
      status.textContent = '';
      retry.hidden = data.status !== 'gagal dibaca' && !data.channels_failed;
    } catch {
      if (request !== current) return;
      report.hidden = true;
      report.dataset.key = '';
      status.textContent = 'Laporan Sales Production tidak dapat dimuat.';
      retry.hidden = false;
    }
  }

  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('change', () => load());
  retry.addEventListener('click', () => load(version ? `${SALES_VIEW}/${version}` : SALES_VIEW));
  $('sales-ask').addEventListener('click', () => {
    // Tanyakan laporan yang sedang tampil, juga saat itu versi dari briefing.
    const { property, period } = version && shown ? shown : selection();
    onAsk(`Tampilkan Sales Production lengkap ${property} ${period}.`, version || undefined);
  });
  return {
    load,
    stop() {
      request?.abort();
      request = null;
    },
    setBusy(busy) { $('sales-ask').disabled = busy; },
  };
}
