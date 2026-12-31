// Teks bersama untuk percakapan dan tanggal.
const text = (value) => (typeof value === 'string' || typeof value === 'number' ? String(value).trim() : '');

// Jawaban backend disimpan apa adanya; hanya judul kolom tabelnya yang disederhanakan saat ditampilkan.
export const displayReply = (reply) => reply.replace(/^\|.*\|\s*$/gm, (row) => row.replace('| Grup v3 |', '| Grup |'));

export function dateLabel(value) {
  const date = new Date(`${text(value)}T00:00:00Z`);
  if (Number.isNaN(date.getTime())) return text(value);
  return new Intl.DateTimeFormat('id-ID', { dateStyle: 'full', timeZone: 'UTC' }).format(date);
}
