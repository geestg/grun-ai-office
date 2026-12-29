// Ringkasan tampilan dari JSON laporan ruang: kontrak yang sama dengan read_room_report di Hermes.
// Hanya membaca field yang ada; tidak menghitung ulang atau menafsirkan angka.

const text = (value) => (typeof value === 'string' || typeof value === 'number' ? String(value).trim() : '');

export function summarize(report) {
  if (!report || typeof report !== 'object') return null;
  const badges = [];
  if (report.synthetic === true || text(report.source).toLowerCase().includes('sintetis')) badges.push('Sintetis');
  if (text(report.fixture_id)) badges.push(text(report.fixture_id));
  const rules = text(report.derived?.rules_status);
  if (rules) badges.push(rules);
  const meta = [
    ['Properti', text(report.property)],
    ['Tanggal bisnis', text(report.business_date)],
    ['Dibaca', text(report.read_at)],
    ['Sumber', text(report.source)],
  ].filter(([, value]) => value);
  const sources = Object.entries(report.sources && typeof report.sources === 'object' ? report.sources : {})
    .map(([id, source]) => ({
      id,
      title: text(source?.title) || id,
      status: text(source?.read_status) || 'tidak diketahui',
      freshness: text(source?.derived?.freshness),
    }));
  const priority = Array.isArray(report.derived?.priority) ? report.derived.priority.map(text).filter(Boolean) : [];
  return {
    room: text(report.room),
    title: text(report.title) || 'Laporan tanpa judul',
    badges,
    meta,
    text: text(report.report),
    sources,
    priority,
  };
}

// Baris singkat untuk papan 3D di lantai. Judulnya nama ruang; judul laporan sumber tidak diubah.
export function boardLines(summary, title = summary?.title) {
  if (!summary) return ['Laporan belum tersedia'];
  const lines = [title];
  if (summary.badges.includes('Sintetis')) lines.push('Fixture sintetis');
  const date = summary.meta.find(([label]) => label === 'Tanggal bisnis');
  if (date) lines.push(dateLabel(date[1]));
  if (summary.sources.length) {
    const ok = summary.sources.filter((source) => source.status === 'ok').length;
    lines.push(`Sumber terbaca: ${ok} dari ${summary.sources.length}`);
  } else if (summary.text) {
    lines.push(summary.text);
  }
  if (summary.priority.length) lines.push(`Prioritas: ${summary.priority.join(', ')}`);
  return lines;
}

// Isi panel karakter Operations: judul, sumber, tanggal bisnis, tiga prioritas teratas
// menurut urutan derived.priority, dan status aturan (masih usulan atau tidak).
export function opsBriefing(report) {
  if (!report || typeof report !== 'object') return null;
  const cases = new Map((Array.isArray(report.cases) ? report.cases : []).map((item) => [text(item?.id), item]));
  const ids = Array.isArray(report.derived?.priority) ? report.derived.priority.map(text).filter(Boolean) : [];
  const rules = text(report.derived?.rules_status);
  return {
    title: text(report.title) || 'Laporan tanpa judul',
    source: text(report.source) || 'Sumber tidak tercantum',
    businessDate: text(report.business_date) || 'Tidak tercantum',
    priorities: ids.slice(0, 3).map((id) => ({ id, category: text(cases.get(id)?.category), status: text(cases.get(id)?.derived?.status) })),
    noPriorities: text(report.derived?.cases_confirmed_note),
    rules: rules || 'Status aturan tidak tercantum',
    proposal: /usulan/i.test(rules),
  };
}

// Jawaban backend disimpan apa adanya; hanya judul kolom tabelnya yang disederhanakan saat ditampilkan.
export const displayReply = (reply) => reply.replace(/^\|.*\|\s*$/gm, (row) => row.replace('| Grup v3 |', '| Grup |'));

export function dateLabel(value) {
  const date = new Date(`${text(value)}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) return text(value);
  return new Intl.DateTimeFormat('id-ID', { dateStyle: 'full', timeZone: 'UTC' }).format(date);
}

const number = (value, unit) => {
  if (typeof value !== 'number') return text(value);
  if (unit === 'IDR') return `Rp${value.toLocaleString('id-ID')}`;
  return value.toLocaleString('id-ID') + (unit === '%' ? '%' : unit ? ` ${unit}` : '');
};
// Nol hanya ditampilkan bila sumbernya mengonfirmasi, sama seperti briefing Koordinator.
const confirmed = (value, note) => (value === 0 ? (text(note) ? '0 (terkonfirmasi)' : 'belum tersedia') : number(value));
const listed = (value) => (Array.isArray(value) ? value : []);

// Rincian di balik satu kontrol pada panel Operations. Bagian tanpa isi tidak dikembalikan,
// dan kasus yang sudah tampil sebagai prioritas tidak diulang.
export function opsDetails(report) {
  const brief = opsBriefing(report);
  if (!brief) return [];
  const derived = report.derived || {};
  const sources = report.sources || {};
  const sourceTitle = (id) => (text(sources[id]?.title) || text(id)).replace(/\s*\(sintetis\)$/i, '');
  const shown = new Set(brief.priorities.map((item) => item.id));

  const readiness = derived.readiness || {};
  const indicators = derived.indicators || {};
  const indicator = (key, label, extra) => {
    const item = indicators[key];
    if (item?.value === null || item?.value === undefined) return null;
    const value = typeof item.value === 'object'
      ? `${confirmed(item.value.count, item.confirmed_note?.count)} · ${extra[1]}: ${confirmed(item.value[extra[0]], item.confirmed_note?.[extra[0]])}`
      : number(item.value, report.indicators?.[key]?.unit);
    return { label, value: item.status && item.status !== 'terkini' ? `${value} · ${item.status}` : value };
  };

  return [
    ['Kasus lain', listed(report.cases).filter((item) => !shown.has(text(item?.id)))
      .map((item) => ({ label: text(item.category) || text(item.id), value: text(item.derived?.status), id: text(item.id) }))],
    ['Status follow-up [USULAN]', listed(report.checkouts)
      .map((item) => ({ label: text(item.case_id), value: text(item.derived?.followup_status) }))],
    ['Kesiapan', [['Tamu menginap', 'in_house'], ['Kedatangan', 'arrivals'], ['Keberangkatan', 'departures']]
      .filter(([, key]) => readiness[key] !== null && readiness[key] !== undefined)
      .map(([label, key]) => ({ label, value: confirmed(readiness[key], readiness.confirmed_note?.[key]) }))],
    ['Indikator', [
      indicator('review_rate', 'Tingkat ulasan'),
      indicator('spend_per_guest_day', 'Belanja per tamu per hari'),
      indicator('meals_per_guest_night', 'Makan per malam tamu'),
      indicator('low_reviews', 'Ulasan rendah', ['unanswered', 'belum dijawab']),
      indicator('incidents_logged', 'Insiden tercatat', ['without_solved_by', 'tanpa solved-by']),
    ].filter(Boolean)],
    ['Perlu diperiksa', [
      // Celah milik sumber sudah terlihat pada daftar Sumber.
      ...listed(derived.gaps).map(text).filter((gap) => gap && !(gap.split(':')[0] in sources)).map((label) => ({ label })),
      ...listed(report.conflicts).map((item) => ({
        label: text(item?.note) || text(item?.subject),
        note: listed(item?.values).map((entry) => `${sourceTitle(entry.source)}: ${number(entry.value)}`).join(' · '),
      })),
    ]],
    ['Sumber', Object.keys(sources).map((id) => {
      const freshness = text(sources[id]?.derived?.freshness) || text(sources[id]?.read_status);
      return { label: sourceTitle(id), value: ['terkini', 'ok'].includes(freshness) ? '' : freshness };
    })],
  ].filter(([, rows]) => rows.length).map(([title, rows]) => ({ title, rows }));
}
