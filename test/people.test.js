// Kode masuk per orang: siapa yang boleh memutuskan, dan apa yang dicatat tentang pembukaan laporan.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, readdir, readFile, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { startOffice } from './support/office.js';

const run = promisify(execFile);
const script = fileURLToPath(new URL('../scripts/orang.py', import.meta.url));

test('Kode per orang: manager memutuskan dengan namanya, pembaca dan PIN bersama hanya membaca, pembukaan laporan tercatat', { skip: process.platform === 'win32' }, async (t) => {
  const folder = await mkdtemp(join(tmpdir(), 'grun-orang-'));
  t.after(() => rm(folder, { recursive: true, force: true }));
  const file = join(folder, 'orang.json');
  const people = (...args) => run('python3', [script, ...args], { env: { PATH: process.env.PATH, HOME: folder, GRUN_PEOPLE: file } });
  const added = async (name, role) => /: (\d{8})$/m.exec((await people('--tambah', name, role)).stdout)[1];

  assert.match((await people()).stdout, /Kantor memakai PIN bersama/);
  const manager = await added('Contoh Manager', 'manager');
  const reader = await added('Contoh Pembaca', 'pembaca');
  const chief = await added('Contoh Admin', 'administrator');
  assert.notEqual(manager, reader);
  assert.equal((await stat(file)).mode & 0o777, 0o600);
  const listed = (await people()).stdout;
  assert.equal(listed, 'Contoh Manager · manager\nContoh Pembaca · pembaca\nContoh Admin · administrator\n');
  await assert.rejects(people('--tambah', 'contoh manager', 'pembaca'), /sudah terdaftar/);
  await assert.rejects(people('--tambah', 'Contoh Lain', 'admin'), /Peran harus/);

  const app = await startOffice({ env: { GRUN_PEOPLE: file } });
  t.after(app.stop);
  const as = (code) => ({ headers: { 'Content-Type': 'application/json', 'X-Access-Code': code } });
  assert.equal((await (await app.get('/api/config')).json()).personalCodes, true);
  for (const [code, status] of [[app.pin, 200], [manager, 200], [reader, 200], ['00000000', 401], [manager.slice(0, 4), 401]]) {
    assert.equal((await app.get('/api/verify', as(code))).status, status);
  }

  const context = { module: 'b2b-mail', query: '' };
  const say = async (code, content) => {
    const response = await app.get('/api/chat', { method: 'POST', ...as(code), body: JSON.stringify({ agentId: 'coordinator', context, messages: [{ role: 'user', content }] }) });
    return (await response.text()).split('\n').filter((line) => line.startsWith('data: ')).map((line) => JSON.parse(line.slice(6)).t ?? '').join('');
  };
  const decisions = async () => (await (await app.get('/api/office/modules/b2b-mail', as(reader))).json()).document.decisions;
  for (const code of [app.pin, reader]) assert.match(await say(code, 'Setujui rekomendasi 1'), /atas nama manager/);
  assert.ok((await decisions()).every((decision) => decision === null), 'tidak ada yang tersimpan tanpa kode manager');
  assert.ok(!existsSync(join(app.directory, 'keputusan')));
  assert.match(await say(manager, 'Setujui rekomendasi 1, catatan rahasia rapat'), /Disetujui .+ WITA, Contoh Manager/);
  assert.match((await decisions())[0], /^Disetujui .+ oleh Contoh Manager · R-/);
  assert.match(await say(reader, 'Keputusan rekomendasi'), /oleh Contoh Manager/, 'daftarnya tetap boleh dibaca');

  const id = (await app.ask('Buat laporan Pick Up Uluwatu kemarin')).report.id;
  assert.equal((await app.get(`/api/office/reports/${id}/laporan.pdf?x=rahasia`, as(reader))).status, 200);
  await app.get('/api/office/notifications', as(reader));
  await app.get('/api/office/feed');

  const logs = await readdir(join(app.directory, 'akses'));
  assert.equal(logs.length, 1);
  assert.match(logs[0], /^\d{4}-\d{2}\.jsonl$/);
  const path = join(app.directory, 'akses', logs[0]);
  assert.equal((await stat(path)).mode & 0o777, 0o600);
  const text = await readFile(path, 'utf8');
  const rows = text.trim().split('\n').map((line) => JSON.parse(line));
  const has = (who, action, target, status = 200) => rows.some((row) => row.siapa === who && row.aksi === action && row.sasaran === target && row.status === status);
  assert.ok(has('Contoh Pembaca', 'mengunduh laporan', `${id}/laporan.pdf`), text);
  assert.ok(has('Contoh Pembaca', 'membuka analisis', 'b2b-mail') && has('Contoh Manager', 'bertanya', '') && has('PIN kantor', 'bertanya', ''), text);
  assert.ok(has(null, 'masuk', '', 401), 'kode yang salah ikut tercatat');
  for (const secret of [app.pin, manager, reader, '00000000', 'rahasia', 'notifications', 'feed']) assert.ok(!rows.some((row) => JSON.stringify({ ...row, waktu: '', sasaran: row.sasaran.replace(id, '') }).includes(secret)), secret);

  for (const code of [app.pin, manager, reader]) assert.match(await say(code, 'Jejak akses'), /hanya dapat dibaca administrator/);
  const trail = await say(chief, 'Siapa yang membuka laporan?');
  assert.ok(trail.includes(`| Contoh Pembaca | mengunduh laporan | ${id}/laporan.pdf |`) && trail.includes('| kode ditolak | masuk | — |'), trail);
  for (const secret of [app.pin, manager, reader, chief, 'rahasia']) assert.ok(!trail.includes(secret));
  assert.match(await say(chief, 'Tolak rekomendasi 1 karena stok habis'), /Ditolak .+ WITA, Contoh Admin/);

  await people('--hapus', 'Contoh Admin');
  await people('--hapus', 'Contoh Manager');
  assert.match((await people('--hapus', 'Contoh Pembaca')).stdout, /kembali memakai PIN bersama/);
  assert.ok(!existsSync(file));
});

test('Tanpa daftar orang: PIN bersama tetap dapat memutuskan, dan pembukaan laporan tidak dicatat', async (t) => {
  const app = await startOffice();
  t.after(app.stop);
  assert.equal((await (await app.get('/api/config')).json()).personalCodes, false);
  const { document } = await (await app.get('/api/office/modules/b2b-mail')).json();
  assert.ok(document.recommendations.length);
  const answer = await app.ask('Setujui rekomendasi 1', { context: { module: 'b2b-mail', query: '' } });
  assert.match(answer.text, /Disetujui .+ WITA\n/);
  assert.ok(!existsSync(join(app.directory, 'akses')));
});
