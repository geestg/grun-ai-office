import assert from 'node:assert/strict';
import test from 'node:test';
import { createArchive } from '../src/conversations.js';
import { createSeen, toPop } from '../src/notifications.js';
import { requestText } from '../src/workspace.js';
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
