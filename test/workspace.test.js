import assert from 'node:assert/strict';
import test from 'node:test';
import { createArchive } from '../src/conversations.js';
import { createSeen, toPop } from '../src/notifications.js';
import { adopt, requestText } from '../src/ask.js';
import { arrange, news, pageOf } from '../src/desk.js';
import { startOffice } from './support/office.js';

function storage(limit = Infinity) {
  const data = new Map();
  return { getItem: (key) => data.get(key) ?? null, setItem(key, value) { if (value.length > limit) throw new Error('QuotaExceededError'); data.set(key, value); } };
}
const talk = (content) => [{ role: 'user', content }, { role: 'assistant', content: 'Jawaban.' }];

test('Percakapan baru menyimpan yang lama, dan membukanya kembali memindahkannya dari arsip', () => {
  const archive = createArchive(storage());
  assert.equal(archive.save([]), null);
  assert.equal(archive.save([{ role: 'assistant', content: 'Briefing.', briefing: '2026-12-30.1' }]), null, 'briefing saja bukan percakapan');
  const first = archive.save(talk('Pick Up Uluwatu'), 'tugas-1');
  const second = archive.save(talk('Harga tampil '.repeat(20)));
  assert.deepEqual(archive.list().map((item) => item.id), [second, first]);
  assert.ok(archive.list()[0].title.length <= 64);
  const opened = archive.take(first);
  assert.deepEqual([opened.messages, opened.taskId], [talk('Pick Up Uluwatu'), 'tugas-1']);
  assert.deepEqual(archive.list().map((item) => item.id), [second]);
  assert.equal(archive.take(first), null);
  archive.remove(second);
  assert.deepEqual(archive.list(), []);
});

test('Ruang simpan penuh melepas percakapan terlama, bukan yang baru disimpan', () => {
  const archive = createArchive(storage(700));
  for (const name of ['satu', 'dua', 'tiga', 'empat', 'lima']) archive.save(talk(name));
  const kept = archive.list().map((item) => item.title);
  assert.equal(kept[0], 'lima');
  assert.ok(kept.length >= 2 && kept.length < 5, kept.join());
  const many = createArchive(storage());
  for (let at = 0; at < 35; at += 1) many.save(talk(`percakapan ${at}`));
  assert.deepEqual([many.list().length, many.list()[0].title], [30, 'percakapan 34']);
});

test('Halaman Koordinator: laporan terbaru, hasil terakhir setiap agen, dan agen tanpa hasil', () => {
  const entry = (id, agent, created_at, scheduled = true) => ({ id, agent, created_at, scheduled });
  const reports = [
    entry('7', 'coordinator', '2026-12-30T05:13:00Z'), entry('7.rate-parity', 'rate-parity', '2026-12-30T05:13:00Z'),
    entry('khusus', 'reporting-desk', '2026-12-30T04:00:00Z', false), entry('6', 'coordinator', '2026-12-30T03:00:00Z'),
    entry('6.rate-parity', 'rate-parity', '2026-12-30T03:00:00Z'), entry('6.revenue-yield', 'revenue-yield', '2026-12-30T03:00:00Z'),
  ];
  const agents = [{ agent: 'revenue-yield', report: '6.revenue-yield' }, { agent: 'rate-parity', report: '7.rate-parity' }, { agent: 'reporting-desk', report: 'khusus' }, { agent: 'meta-ads', report: null, reason: 'Belum dihubungkan.' }];
  const found = arrange({ reports, agents });
  assert.equal(found.latest.id, '7.rate-parity', 'Morning Board punya tempat sendiri');
  assert.deepEqual(found.working.map(({ agent }) => agent), ['rate-parity', 'reporting-desk', 'revenue-yield']);
  assert.deepEqual(found.waiting.map(({ agent }) => agent), ['meta-ads']);
  assert.deepEqual(arrange({ reports: [], agents: [] }), { latest: null, working: [], waiting: [] });
  // Bubble kantor hanya untuk hasil sesudah kunjungan terakhir, satu per agen.
  assert.deepEqual(news(reports, '').map(({ id }) => id), ['7.rate-parity', 'khusus', '6.revenue-yield']);
  assert.deepEqual(news(reports, '2026-12-30T04:00:00Z').map(({ id }) => id), ['7.rate-parity']);
  assert.deepEqual(news(reports, reports[0].created_at), []);
});

test('Percakapan lama setiap agen pindah ke riwayat Koordinator tanpa hilang', () => {
  const archive = createArchive(storage());
  const kept = new Map([['social-media', talk('Tayangan pekan ini')], ['coordinator', talk('Pick Up')]]);
  const histories = { getHistory: (id) => kept.get(id) || [], clearHistory: (id) => kept.delete(id) };
  adopt(archive, histories);
  adopt(archive, histories);
  assert.deepEqual(archive.list().map(({ title }) => title), ['Tayangan pekan ini']);
  assert.deepEqual([...kept.keys()], ['coordinator']);
});

test('Popup hanya sekali per kejadian, yang terpenting dulu, tanpa mengulang balon briefing', () => {
  const notice = (id, priority) => ({ id, priority });
  const all = [notice('laporan:1', 'rendah'), notice('briefing:2026-12-30.1', 'tinggi'), notice('temuan:b2b:a', 'sedang'), notice('sumber-gagal:1', 'tinggi')];
  const seen = createSeen(storage());
  assert.deepEqual(toPop(all, seen.read()).map(({ id }) => id), ['sumber-gagal:1', 'temuan:b2b:a', 'laporan:1']);
  seen.add('popped', ['sumber-gagal:1', 'temuan:b2b:a']);
  seen.add('read', ['laporan:1', 'laporan:1']);
  assert.deepEqual(toPop(all, seen.read()), []);
  assert.deepEqual(seen.read(), { read: ['laporan:1'], popped: ['sumber-gagal:1', 'temuan:b2b:a'] });
  assert.deepEqual(toPop([...all, notice('sumber-gagal:2', 'tinggi')], seen.read()).map(({ id }) => id), ['sumber-gagal:2']);
});

test('Arsip: paling banyak lima baris per halaman dan setiap versi ada di tepat satu halaman', () => {
  const entries = Array.from({ length: 212 }, (_, at) => at);
  const pages = Array.from({ length: pageOf(entries, 1).pages }, (_, at) => pageOf(entries, at + 1));
  assert.ok(pages.every(({ rows }) => rows.length >= 1 && rows.length <= 5));
  assert.deepEqual(pages.flatMap(({ rows }) => rows), entries);
  const { rows, ...last } = pageOf(entries, '43');
  assert.deepEqual([rows, last], [[210, 211], { page: 43, pages: 43, from: 211, to: 212, total: 212 }]);
  assert.deepEqual([pageOf(entries, '999').page, pageOf(entries, '').page, pageOf([], 3)], [43, 1, { rows: [], page: 1, pages: 1, from: 0, to: 0, total: 0 }]);
});

test('Setiap pilihan formulir laporan dipahami backend tanpa pertanyaan tambahan', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  const base = { property: 'Canggu', period: 'kemarin', start: '', end: '', format: '' };
  const dated = { period: 'tanggal', start: '2026-12-01', end: '2026-12-07' };
  for (const [choice, kind, formats] of [
    [{ kind: 'Sales Production', period: '7 hari' }, 'sales-production', ['pdf', 'html']],
    [{ kind: 'Pick Up', ...dated, format: 'pdf' }, 'pick-up', ['pdf']],
    [{ kind: 'Channels', period: 'bulan lalu', format: 'html' }, 'channels', ['html']],
    [{ kind: 'Channels', period: 'minggu lalu' }, 'channels', ['pdf', 'html']],
    [{ kind: 'Prioritas B2B' }, 'b2b', ['pdf', 'html']],
  ]) {
    const text = requestText({ ...base, ...choice });
    const answer = await app.ask(text);
    assert.deepEqual([answer.report?.kind, answer.report?.formats], [kind, formats], text);
    if (choice.start) assert.match(answer.report.period, /^1 Desember 2026 sampai 7 Desember 2026/);
  }
  // Sumbernya kosong di fixture ini, tetapi permintaannya tetap dipahami.
  for (const choice of [{ kind: 'Harga tampil' }, { kind: 'Harga tampil', period: 'tanggal', start: '2026-12-22' }, { kind: 'LinkedIn' }, { kind: 'Morning Board' }]) {
    const text = requestText({ ...base, ...choice });
    const { report, text: reply } = await app.ask(text);
    assert.ok(report || /^Laporan .* belum dapat dibuat\./.test(reply), `${text}: ${reply}`);
  }
});
