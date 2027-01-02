// Pertanyaan lintas agen lewat Koordinator: setiap jawaban disusun dari laporan agennya, tanpa Luna dan tanpa dugaan.
import assert from 'node:assert/strict';
import test from 'node:test';
import { startOffice } from './support/office.js';

const office = async (t, options) => { const app = await startOffice(options); t.after(app.stop); return app; };
const done = (answer) => [...new Set(answer.tasks.filter((task) => task.parentTaskId && task.state === 'TASK_STATE_COMPLETED').map((task) => task.agentId))].sort();

test('Enam pertanyaan lintas agen dijawab dari laporan para agennya dan menyebut dasarnya', async (t) => {
  const app = await office(t);
  for (const [question, agents, parts] of [
    ['Kenapa booking turun pekan ini?', ['google-ads', 'meta-ads', 'rate-parity', 'revenue-yield', 'social-media'], [/Yang berubah[^]*GRÜN Uluwatu\. Periode sebelumnya: revenue/, /hubungan antarfungsi belum terbukti/]],
    ['Bagaimana pengaruh pemasaran terhadap penjualan?', ['google-ads', 'meta-ads', 'revenue-yield', 'social-media'], [/ROAS menurut Google Ads/, /Sales Production/]],
    ['Analisis harga terhadap pickup Canggu', ['rate-parity', 'revenue-yield'], [/Harga terhadap pickup, GRÜN Canggu/, /Pick Up · GRÜN Canggu/]],
    ['Identifikasi peluang B2B', ['grun-mail', 'revenue-yield'], [/Prioritas B2B/]],
    ['Analisis Guest Happiness', ['reporting-desk'], [/Guest Happiness · GRÜN Uluwatu/]],
  ]) {
    const answer = await app.ask(question);
    assert.deepEqual([answer.last, done(answer)], [{ done: true }, agents], question);
    for (const part of [...parts, /- Dasar: .+ status data (lengkap|parsial)/, /data contoh, bukan hasil live/]) assert.match(answer.text, part, question);
  }
  assert.equal(app.state.luna, 0, 'tidak ada kalimat dari model');
});

test('Properti dari laporan yang terbuka membatasi kajiannya', async (t) => {
  const app = await office(t);
  const { text } = await app.ask('Kenapa booking turun?', { context: { module: 'sales-pick-up', query: 'properti=ubud' } });
  assert.ok(text.includes('## Penurunan booking, GRÜN Ubud') && !text.includes('GRÜN Canggu'), text);
});

test('Rekomendasi pekanan mendapat kode, disetujui dengan prediksi, dan tidak dicatat dua kali', async (t) => {
  const app = await office(t);
  const weekly = await app.ask('Susun rekomendasi mingguan');
  const codes = [...weekly.text.matchAll(/^\d\. \*\*(R-\d{4}-\d{2}-\d{2})\*\* (.+)$/gm)];
  assert.ok(codes.length >= 3 && codes.length <= 5, weekly.text);
  assert.match(weekly.text, /Diusulkan Reporting Desk[^]*Diusulkan GRÜN Mail/, 'tamu dan klien yang menunggu lebih dulu');
  assert.doesNotMatch(weekly.text, /\*\* (Pertahankan|Tunggu)/, 'menunggu bukan tindakan');
  const [, code, action] = codes[0];
  assert.match((await app.ask('Keputusan rekomendasi')).text, new RegExp(`${codes.length} usulan belum diputuskan`));
  assert.match((await app.ask(`${code} berhasil`)).text, /belum disetujui/, 'usulan tidak dapat langsung diberi hasil');
  const approved = await app.ask(`Setujui ${code} target 3 kasus selesai sampai 31 Desember 2030`);
  assert.ok(approved.text.includes(action) && approved.text.includes('Prediksi: 3 kasus selesai sampai 31 Desember 2030'), approved.text);
  const again = await app.ask('Susun rekomendasi mingguan');
  assert.match(again.text, new RegExp(`\\*\\*${code} \\(Disetujui .+\\)\\*\\*`));
  assert.equal([...again.text.matchAll(/^\d\. \*\*(R-[\d-]+)/gm)].map(([, known]) => known).join(), codes.map(([, known]) => known).join());
});

test('Sumber yang gagal disebut, dan agen lain tetap menjawab', async (t) => {
  const app = await office(t);
  app.state.down = true;
  const { text, last, tasks } = await app.ask('Kenapa booking turun?');
  assert.deepEqual(last, { done: true });
  assert.match(text, /Revenue & Yield: VHP di Supabase gagal dibaca/);
  assert.ok(text.includes('Social Media') && !/GRÜN Uluwatu\. Periode sebelumnya/.test(text), text);
  assert.ok(tasks.some((task) => task.agentId === 'revenue-yield' && task.partial));
  assert.equal(app.state.luna, 0);
});

test('Kajian memerlukan PIN kantor', async (t) => {
  const app = await office(t);
  const response = await fetch(`${app.base}/api/chat`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ agentId: 'coordinator', messages: [{ role: 'user', content: 'Kenapa booking turun?' }] }) });
  assert.equal(response.status, 401);
});
