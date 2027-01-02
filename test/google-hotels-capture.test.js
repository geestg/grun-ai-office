// Pengambilan harga Google Hotels terhadap server SerpApi tiruan di loopback, dengan HOME sementara.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { wita } from './support/office.js';

const script = fileURLToPath(new URL('../scripts/google-hotels-capture.py', import.meta.url));
const KEY = 'kunci-rahasia-serpapi';
/** Hari yang tersisa di bulan WITA ini, termasuk hari ini. Izin yang kecil dibagi rata ke hari-hari itu. */
const daysLeft = () => { const [year, month, day] = wita().split('-').map(Number); return new Date(Date.UTC(year, month, 0)).getUTCDate() - day + 1; };

async function setup(t) {
  const home = await mkdtemp(join(tmpdir(), 'grun-harga-'));
  const state = { searches: [], accounts: 0, left: 500, code: 200 };
  const server = http.createServer((req, res) => {
    const { pathname, searchParams } = new URL(req.url, 'http://x');
    const params = Object.fromEntries(searchParams);
    assert.equal(params.api_key, KEY);
    if (pathname === '/account.json') { state.accounts += 1; res.end(JSON.stringify({ total_searches_left: state.left })); return; }
    state.searches.push(params);
    if (state.code !== 200) { res.writeHead(state.code); res.end('{}'); return; }
    const now = new Date().toISOString();
    const base = { search_metadata: { id: 'x', status: 'Success', created_at: now, processed_at: now }, search_parameters: params };
    const name = params.q.replace('Grün ', '');
    const token = `id-${name.toLowerCase()}`;
    res.end(JSON.stringify(params.property_token
      ? { ...base, name: `Grün ${name}`, prices: [{ source: 'Agoda' }], featured_prices: [], reviews: 'tidak disimpan' }
      : { ...base, properties: [{ name: 'Hotel Lain', type: 'hotel', property_token: 'lain' }, { name: `Grün ${name}`, type: 'hotel', property_token: token }] }));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(async () => { server.close(); await rm(home, { recursive: true, force: true }); });
  await mkdir(join(home, '.config/grun-ai-office'), { recursive: true, mode: 0o700 });
  await writeFile(join(home, '.config/grun-ai-office/serpapi.env'), `SERPAPI_API_KEY=${KEY}\n`, { mode: 0o600 });
  const service = join(home, '.local/state/grun-ai-office');
  const run = async (...args) => {
    const child = spawn('python3', [script, ...args], { env: { PATH: process.env.PATH, HOME: home, PYTHONDONTWRITEBYTECODE: '1', GRUN_SERPAPI_MOCK_URL: `http://127.0.0.1:${server.address().port}` } });
    let out = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (part) => { out += part; });
    const [code] = await once(child, 'close');
    assert.ok(!out.includes(KEY) && !out.includes('id-uluwatu'), 'kunci dan ID properti tidak pernah dicetak');
    return { code, out };
  };
  const json = async (name) => JSON.parse(await readFile(join(service, name), 'utf8'));
  return { state, run, json, service, snapshots: async () => (await readdir(join(service, 'google-hotels-2026-12-22'))).filter((name) => name.endsWith('.json')).sort() };
}

test('tanpa P3 putaran terjadwal hanya menyebut rencananya dan tidak menyentuh SerpApi', async (t) => {
  const { state, run, json } = await setup(t);
  const { code, out } = await run('--jadwal');
  assert.equal(code, 0, out);
  assert.match(out, /rencana saja, menunggu P3/);
  assert.match(out, /(30|90) malam x 3 properti = (90|270) pencarian/);
  assert.deepEqual([state.searches.length, state.accounts], [0, 0]);
  const plan = await json('google-hotels/rencana.json');
  assert.ok(plan.mode === 'rencana' && plan.kebutuhan_bulanan > 3200 && plan.kebutuhan_bulanan < 3800, JSON.stringify(plan));
  const refused = await run('--pasang');
  assert.equal(refused.code, 1);
  assert.match(refused.out, /Tidak ada yang dipasang/);
  for (const wrong of [['kemarin', 'rujukan', '100'], ['2027-01-02', ' ', '100'], ['2027-01-02', 'rujukan', '0']]) assert.equal((await run('--izinkan', ...wrong)).code, 1);
  assert.match((await run('--rencana')).out, /rencana saja/);
});

test('izin yang kecil dibagi rata per hari, ID dicari sekali, dan malam terdekat didahulukan', async (t) => {
  const { state, run, json, service, snapshots } = await setup(t);
  const left = daysLeft();
  assert.match((await run('--izinkan', '2027-01-02', 'Issue #18', `${8 * left}`)).out, new RegExp(`dari izin ${8 * left}[\\s\\S]*dibagi rata per hari`));
  const first = await run('--jadwal');
  assert.equal(first.code, 0, 'jatah harian yang habis bukan kegagalan');
  assert.match(first.out, /Jatah pencarian hari ini habis/);
  assert.equal(state.searches.length, 8, 'tidak melewati jatah hari ini');
  // Tiga pencarian menurut nama, lalu lima menurut ID: malam ini untuk ketiga properti, besok untuk dua.
  assert.equal(state.searches.filter(({ property_token }) => !property_token).length, 3);
  assert.deepEqual(await snapshots(), [`Canggu-${wita()}.json`, `Canggu-${wita(1)}.json`, `Ubud-${wita()}.json`, `Uluwatu-${wita()}.json`, `Uluwatu-${wita(1)}.json`]);
  assert.equal((await stat(join(service, 'google-hotels/property-token.json'))).mode & 0o777, 0o600);
  assert.deepEqual(await json('google-hotels/pencarian.json'), { [wita().slice(0, 7)]: 8, [wita()]: 8 });
  const snapshot = await readFile(join(service, `google-hotels-2026-12-22/Uluwatu-${wita()}.json`), 'utf8');
  assert.ok(!snapshot.includes(KEY) && !snapshot.includes('tidak disimpan'), 'hanya bagian harga yang disimpan');

  const again = await run('--jadwal');
  assert.equal(again.code, 0);
  assert.equal(state.searches.length, 8, 'jatah yang habis tidak dilewati pada putaran berikutnya');
  await run('--izinkan', '2027-01-02', 'Issue #18', `${12 * left}`);
  await run('--jadwal');
  const later = state.searches.slice(8);
  assert.equal(later.length, 4);
  assert.ok(later.every(({ property_token, check_in_date }) => property_token && check_in_date !== wita()), 'ID tersimpan dipakai dan harga hari ini tidak diambil ulang');
  for (const { adults, currency, gl, hl, check_in_date, check_out_date } of state.searches) {
    assert.deepEqual([adults, currency, gl, hl, Date.parse(check_out_date) - Date.parse(check_in_date)], ['2', 'IDR', 'id', 'id', 86400e3]);
  }
  assert.match((await run('--cabut')).out, /rencana saja/);
  await run('--jadwal');
  assert.equal(state.searches.length, 12, 'izin yang dicabut menghentikan pengambilan');
});

test('sumber yang menolak menghentikan putaran tanpa mengulang', async (t) => {
  const { state, run, snapshots } = await setup(t);
  await run('--izinkan', '2027-01-02', 'Issue #18', '50');
  state.code = 429;
  const { code, out } = await run('--jadwal');
  assert.equal(code, 1);
  assert.match(out, /HTTP 429/);
  assert.equal(state.searches.length, 1);
  assert.deepEqual(await snapshots(), []);
});
