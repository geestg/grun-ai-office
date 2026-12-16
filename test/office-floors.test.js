import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { readFile, mkdtemp, rm } from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { setTimeout } from 'node:timers/promises';
import { FLOORS } from '../shared/roster.js';
import { summarize, boardLines } from '../src/report.js';

const ACCESS_CODE = 'kode-uji-kantor';
const SALES_TOKEN = 'sales-fixture-' + 's'.repeat(32);
const OPS_TOKEN = 'operations-fixture-' + 'o'.repeat(32);
const OPS_FIXTURE = path.resolve('rooms/operations-performance/fixtures/derived/lengkap.json');

async function startRust(t, extraEnv) {
  const reserve = http.createServer();
  await new Promise((resolve) => reserve.listen(0, '127.0.0.1', resolve));
  const { port } = reserve.address();
  await new Promise((resolve) => reserve.close(resolve));
  const tasks = await mkdtemp(path.join(os.tmpdir(), 'grun-floors-test-'));
  const target = process.env.CARGO_TARGET_DIR ?? 'backend/target';
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const env = { ...process.env, PORT: String(port), TASK_DATA_DIR: tasks, ACCESS_CODE,
    GRUN_HERMES_SALES_TOKEN: SALES_TOKEN, GRUN_HERMES_OPERATIONS_TOKEN: OPS_TOKEN, ...extraEnv };
  for (const [key, value] of Object.entries(env)) if (value === undefined) delete env[key];
  const server = spawn(path.resolve(target, 'debug', `grun-ai-office${suffix}`), { env, stdio: 'ignore' });
  t.after(async () => {
    if (server.exitCode === null && server.signalCode === null) {
      const closed = new Promise((resolve) => server.once('close', resolve));
      server.kill();
      await closed;
    }
    await rm(tasks, { recursive: true, force: true });
  });
  const base = `http://127.0.0.1:${port}`;
  let started = false;
  for (let i = 0; i < 80 && !started; i++) {
    started = await fetch(`${base}/api/config`).then((r) => r.ok, () => false);
    if (!started) await setTimeout(50);
  }
  assert.ok(started, 'Rust started');
  return base;
}

const office = (base, room, headers = { 'x-access-code': ACCESS_CODE }) =>
  fetch(`${base}/api/office/rooms/${room}/report`, { headers });
const hermes = (base, room, token) =>
  fetch(`${base}/api/hermes/rooms/${room}/report`, { headers: { Authorization: `Bearer ${token}` } });

test('Dua lantai memetakan Sales ke lantai 1 dan Operations ke lantai 2', () => {
  assert.deepEqual(FLOORS.map((floor) => [floor.level, floor.room]), [
    [1, 'sales-marketing'],
    [2, 'operations-performance'],
  ]);
});

test('Lantai kantor membaca laporan fixture yang sama dengan Hermes, di balik kode akses', async (t) => {
  const base = await startRust(t, { GRUN_HERMES_FIXTURE: '1', GRUN_HERMES_OPERATIONS_FIXTURE_FILE: OPS_FIXTURE });
  for (const [room, token] of [['sales-marketing', SALES_TOKEN], ['operations-performance', OPS_TOKEN]]) {
    assert.equal((await office(base, room, {})).status, 401);
    // A Hermes room token is not the office access code.
    assert.equal((await office(base, room, { Authorization: `Bearer ${token}` })).status, 401);
    const shown = await office(base, room);
    assert.equal(shown.status, 200);
    const fromHermes = await hermes(base, room, token);
    assert.equal(fromHermes.status, 200);
    assert.deepEqual(await shown.json(), await fromHermes.json());
  }
  const ops = await (await office(base, 'operations-performance')).json();
  assert.deepEqual(ops, JSON.parse(await readFile(OPS_FIXTURE, 'utf8')));
  assert.equal(ops.fixture_id, 'OPS-UL-FX-LENGKAP');
  assert.equal(ops.synthetic, true);
  assert.equal((await office(base, 'finance')).status, 404);
  const write = await fetch(`${base}/api/office/rooms/sales-marketing/report`,
    { method: 'POST', headers: { 'x-access-code': ACCESS_CODE } });
  assert.equal(write.status, 405);
});

test('Di luar mode fixture, lantai kantor tidak membaca laporan apa pun', async (t) => {
  const base = await startRust(t, { GRUN_HERMES_FIXTURE: undefined, GRUN_HERMES_SALES_REPORT_ID: 'id-uji-yang-tidak-dibaca' });
  for (const room of ['sales-marketing', 'operations-performance']) {
    const response = await office(base, room);
    assert.equal(response.status, 503);
    assert.deepEqual(await response.json(), { error: 'Laporan fixture sintetis belum tersedia.' });
  }
});

test('Kartu lantai hanya menampilkan field laporan yang ada, tanpa menafsirkan angka', async () => {
  const sales = summarize(JSON.parse(await readFile('backend/fixtures/hermes-sales-report.json', 'utf8')));
  assert.equal(sales.title, 'Laporan demo Sales & Marketing');
  assert.deepEqual(sales.badges, ['Sintetis']);
  assert.match(sales.text, /Merek A 12, Merek B 8/);
  assert.deepEqual(boardLines(sales), [sales.title, sales.text]);

  const ops = summarize(JSON.parse(await readFile(OPS_FIXTURE, 'utf8')));
  assert.deepEqual(ops.badges, ['Sintetis', 'OPS-UL-FX-LENGKAP', 'USULAN: belum dikonfirmasi pemilik proses']);
  assert.ok(ops.meta.some(([label, value]) => label === 'Tanggal bisnis' && value === '2026-12-21'));
  assert.ok(ops.sources.length > 0 && ops.sources.every((source) => source.status));
  assert.equal(boardLines(ops)[0], 'Briefing Operations demo — data lengkap');

  const failed = summarize(JSON.parse(await readFile('rooms/operations-performance/fixtures/derived/gagal-dibaca.json', 'utf8')));
  assert.ok(failed.sources.some((source) => source.status !== 'ok'));
  assert.equal(summarize(null), null);
  assert.deepEqual(boardLines(null), ['Laporan belum tersedia']);
});
