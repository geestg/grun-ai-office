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

// Baris singkat untuk papan 3D di lantai.
export function boardLines(summary) {
  if (!summary) return ['Laporan belum tersedia'];
  const lines = [summary.title];
  const date = summary.meta.find(([label]) => label === 'Tanggal bisnis');
  if (date) lines.push(`${date[0]}: ${date[1]}`);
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
    priorities: ids.slice(0, 3).map((id) => ({ id, category: text(cases.get(id)?.category) })),
    rules: rules || 'Status aturan tidak tercantum',
    proposal: /usulan/i.test(rules),
  };
}
