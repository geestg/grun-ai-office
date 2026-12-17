import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { AGENTS } from '../shared/roster.js';

// Uji kontrak terhadap backend Rust yang sedang berjalan (repo geestg/grun-ai-office, milik Asus, hanya dibaca).
// Aktif hanya bila GRUN_BACKEND_URL diisi; backend harus berjalan dengan GRUN_HERMES_FIXTURE=1.
// GRUN_OFFICE_ACCESS_CODE diisi bila backend memakai ACCESS_CODE.
// GRUN_OPS_FIXTURE memilih fixture Operations yang diharapkan (default: bawaan backend).
// GRUN_CORE_DIR, bila diisi, memeriksa bahwa roster.json sama persis dengan checkout backend.
const base = process.env.GRUN_BACKEND_URL;
const code = process.env.GRUN_OFFICE_ACCESS_CODE || '';
const skip = base ? false : 'GRUN_BACKEND_URL belum diisi';
const fixture = async (name) => JSON.parse(await readFile(new URL(`./fixtures/${name}.json`, import.meta.url), 'utf8'));
const report = (room, headers = { 'x-access-code': code }) => fetch(`${base}/api/office/rooms/${room}/report`, { headers });

test('Backend melayani laporan kedua lantai dari fixture sintetis', { skip }, async () => {
  const sales = await report('sales-marketing');
  assert.equal(sales.status, 200, 'endpoint laporan kantor tersedia (lihat README: dependensi PR backend)');
  assert.deepEqual(await sales.json(), await fixture('sales-marketing'));
  const ops = await (await report('operations-performance')).json();
  assert.equal(ops.room, 'operations-performance');
  assert.deepEqual(ops, await fixture(process.env.GRUN_OPS_FIXTURE || 'operations-performance'));
  assert.equal((await report('finance')).status, 404);
});

test('Laporan kantor ditolak tanpa kode akses', { skip: skip || (!code && 'backend tanpa ACCESS_CODE') }, async () => {
  assert.equal((await report('sales-marketing', {})).status, 401);
  assert.equal((await report('operations-performance', { 'x-access-code': 'salah' })).status, 401);
});

test('Agen yang dilayani backend sama dengan roster lantai 1', { skip }, async () => {
  const response = await fetch(`${base}/api/agents`);
  assert.equal(response.status, 200);
  const served = (await response.json()).agents.map((agent) => agent.id).sort();
  assert.deepEqual(served, AGENTS.filter((agent) => agent.active).map((agent) => agent.id).sort());
});

test('roster.json sama persis dengan checkout backend', { skip: process.env.GRUN_CORE_DIR ? false : 'GRUN_CORE_DIR belum diisi' }, async () => {
  const core = await readFile(path.join(process.env.GRUN_CORE_DIR, 'shared/roster.json'), 'utf8');
  assert.equal(await readFile(new URL('../shared/roster.json', import.meta.url), 'utf8'), core);
});
