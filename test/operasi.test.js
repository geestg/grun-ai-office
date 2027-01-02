// Cadangan, uji pemulihan, dan izin mulai ulang (scripts/operasi.py) dengan HOME sementara.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { wita } from './support/office.js';

const script = fileURLToPath(new URL('../scripts/operasi.py', import.meta.url));

async function setup(t) {
  const home = await mkdtemp(join(tmpdir(), 'grun-operasi-'));
  t.after(() => rm(home, { recursive: true, force: true }));
  const service = join(home, '.local/state/grun-ai-office');
  const put = async (name, value) => { const path = join(service, name); await mkdir(dirname(path), { recursive: true }); await writeFile(path, typeof value === 'string' ? value : JSON.stringify(value)); };
  const run = async (args, wrap) => {
    const child = spawn('python3', wrap ? ['-c', wrap] : [script, ...args], { env: { PATH: process.env.PATH, HOME: home, PYTHONDONTWRITEBYTECODE: '1' } });
    let out = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (part) => { out += part; });
    const [code] = await once(child, 'close');
    return { code, out };
  };
  await put('preview/tasks/briefings/2027-01-02.1.json', { id: 'contoh' });
  await put('preview/tasks/.baru-sementara', 'setengah');
  await put('vhp/uluwatu/rsvList/2027-01-01.json', { version: 3 });
  await put('fixture-runtime-4eb331b/office-codes.json', { office: 'PIN-RAHASIA' });
  await mkdir(join(home, '.config/grun-ai-office'), { recursive: true });
  await writeFile(join(home, '.config/grun-ai-office/vhp.env'), 'VHP_ULUWATU_PASSWORD="RAHASIA"');
  return { home, service, put, run, backups: () => readdir(join(service, 'cadangan')) };
}

test('umur harga dihitung dari waktu yang dicatat sumbernya, untuk malam yang belum lewat', async (t) => {
  const { put, run, service } = await setup(t);
  await rm(join(service, 'preview'), { recursive: true }); // briefing contoh di sini sengaja tidak lengkap
  const price = (hours) => ({ response: { search_metadata: { processed_at: new Date(Date.now() - hours * 3600e3).toISOString() } } });
  // Harga yang lebih baru untuk malam yang sudah lewat tidak membuat harga malam berikutnya tampak segar.
  await put(`google-hotels-2026-12-22/Ubud-${wita(-1)}.json`, price(5));
  const code = `import sys; sys.argv = ['operasi']; sys.path.insert(0, ${JSON.stringify(dirname(script))})
import operasi
from datetime import datetime
print(next((row[2], row[3]) for row in operasi.sources(datetime.now(operasi.job.WITA)) if row[1] == 'harga Google Hotels'))`;
  assert.match((await run([], code)).out, /\(False, 'tidak ada harga untuk malam ini dan seterusnya'\)/);
  await put(`google-hotels-2026-12-22/Ubud-${wita(1)}.json`, price(900));
  assert.match((await run([], code)).out, /\(False, 'diambil [\d-]+, 37 hari lalu\. Pengambilan terjadwal menunggu P3'\)/);
  await put(`google-hotels-2026-12-22/Ubud-${wita(2)}.json`, price(5));
  assert.match((await run([], code)).out, /\(True, 'diambil [\d-]+, [45] jam lalu\. Pengambilan terjadwal menunggu P3'\)/);
  await put('google-hotels/rencana.json', { menunggu: [], terpakai_bulan_ini: 90, batas_bulanan: 3600 });
  assert.match((await run([], code)).out, /Pencarian bulan ini 90\/3600/);
});

test('cadangan diuji sebelum disimpan, tanpa rahasia, dan pulih hanya ke folder baru', async (t) => {
  const { home, service, run, backups } = await setup(t);
  const made = await run(['--cadangkan']);
  assert.equal(made.code, 0, made.out);
  assert.match(made.out, /2 berkas, \d+ KB, isinya sudah dicocokkan/);
  const [name, ...rest] = await backups();
  assert.deepEqual(rest, [], 'tidak ada sisa berkas sementara');
  const archive = join(service, 'cadangan', name);
  assert.equal((await stat(archive)).mode & 0o777, 0o600);

  const target = join(home, 'pulih');
  assert.equal((await run(['--pulihkan', archive, target])).code, 0);
  assert.equal(await readFile(join(target, 'vhp/uluwatu/rsvList/2027-01-01.json'), 'utf8'), '{"version":3}');
  assert.deepEqual((await readdir(target)).sort(), ['daftar.json', 'preview', 'vhp'], 'PIN dan kredensial tidak ikut');
  const again = await run(['--pulihkan', archive, target]);
  assert.equal(again.code, 1);
  assert.match(again.out, /sudah ada/);

  // Cadangan yang rusak atau isinya berubah tidak lolos uji.
  const bytes = await readFile(archive);
  await writeFile(archive, bytes.subarray(0, bytes.length / 2));
  assert.notEqual((await run(['--uji'])).code, 0);
  const changed = await run([], `import sys,json,tarfile,pathlib; sys.path.insert(0, ${JSON.stringify(dirname(script))}); import operasi
folder = pathlib.Path(${JSON.stringify(target)}); (folder / "vhp/uluwatu/rsvList/2027-01-01.json").write_text('{"version":4}')
with tarfile.open(${JSON.stringify(archive)}, "w:gz") as packed: packed.add(folder, arcname=".")
operasi.verify(pathlib.Path(${JSON.stringify(archive)}))`);
  assert.notEqual(changed.code, 0);
  assert.match(changed.out, /berbeda dari daftarnya/);
});

test('cadangan tersandi hanya terbuka dengan kuncinya, dan pulih di tempat lain', async (t) => {
  const { home, service, run } = await setup(t);
  assert.match((await run(['--sandikan'])).out, /Belum ada cadangan/);
  await run(['--cadangkan']);
  const sealed = await run(['--sandikan']);
  assert.equal(sealed.code, 0, sealed.out);
  assert.match(sealed.out, /2 berkas, sudah dibuka kembali dan cocok. Belum dikirim ke mana pun[^]*Kunci baru dibuat/);
  const folder = join(service, 'cadangan/tersandi');
  const [name, ...rest] = await readdir(folder);
  assert.deepEqual(rest, []);
  const archive = join(folder, name);
  const key = join(home, '.config/grun-ai-office/cadangan.kunci');
  assert.deepEqual([(await stat(archive)).mode & 0o777, (await stat(key)).mode & 0o777], [0o600, 0o600]);
  const secret = await readFile(key, 'utf8');
  assert.ok(!sealed.out.includes(secret), 'kuncinya tidak dicetak');
  assert.ok(!(await readFile(archive)).includes('daftar.json'));

  assert.match((await run(['--uji', archive])).out, /2 berkas terbuka dan cocok/);
  const target = join(home, 'pulih');
  assert.equal((await run(['--pulihkan', archive, target])).code, 0);
  assert.equal(await readFile(join(target, 'vhp/uluwatu/rsvList/2027-01-01.json'), 'utf8'), '{"version":3}');
  assert.ok(!(await run(['--sandikan'])).out.includes('Kunci baru'), 'kunci yang sama dipakai lagi');

  await writeFile(key, 'kunci lain');
  const refused = await run(['--uji', archive]);
  assert.notEqual(refused.code, 0);
  assert.match(refused.out, /Periksa kuncinya/);
});

test('jadwal tanpa catatan dibedakan antara laptop mati dan job yang tidak berjalan', async (t) => {
  const { run } = await setup(t);
  const told = await run([], `import sys; sys.path.insert(0, ${JSON.stringify(dirname(script))}); import briefing_job as job; from datetime import datetime
at = lambda text: datetime.fromisoformat(f"2027-01-02T{text}:00+08:00"); spans = [(at("00:00"), at("03:54")), (at("19:29"), at("23:00"))]
print(job.absence(at("08:05"), spans)); print(job.absence(at("20:00"), spans)); print(job.absence(at("08:05"), []))`);
  assert.equal(told.out, 'terlewat, WSL mati sejak 02-01 03:54 sampai 02-01 19:29 WITA\nbelum tercatat\nbelum tercatat\n');
});

test('putaran rutin mencadangkan sekali sehari, menyimpan jumlah terbatas, dan mencatat temuannya', async (t) => {
  const { service, run, backups } = await setup(t);
  for (let day = 1; day <= 15; day += 1) {
    await mkdir(join(service, 'cadangan'), { recursive: true });
    await writeFile(join(service, 'cadangan', `202612${String(day).padStart(2, '0')}-120000.tar.gz`), 'lama');
  }
  assert.equal((await run(['--rutin'])).code, 0);
  const kept = (await backups()).sort();
  assert.deepEqual([kept.length, kept[0]], [14, '20261203-120000.tar.gz'], 'yang tertua dihapus lebih dulu');
  await run(['--rutin']);
  assert.deepEqual((await backups()).sort(), kept, 'tidak dicadangkan dua kali dalam sehari');
  const [note] = await readdir(join(service, 'pemeriksaan'));
  const found = JSON.parse(await readFile(join(service, 'pemeriksaan', note), 'utf8'));
  assert.equal(found.cadangan_gagal, null);
  assert.ok(found.hasil.some(({ nama, baik }) => nama === 'grun-briefing-preview.timer' && !baik), 'jadwal yang tidak ada dicatat sebagai temuan');
  assert.ok(found.hasil.some(({ nama, baik }) => nama === 'pemeriksaan sumber' && !baik), 'versi briefing yang rusak menjadi temuan');
  assert.ok(found.hasil.some(({ bagian }) => bagian === 'mesin'), 'bagian sesudahnya tetap diperiksa');
  assert.ok(!JSON.stringify(found).includes('RAHASIA'));
});

test('mulai ulang ditahan saat ada pekerjaan atau briefing segera terbit', async (t) => {
  const { put, run } = await setup(t);
  const at = (clock) => run([], `import sys; sys.path.insert(0, ${JSON.stringify(dirname(script))}); import operasi; from datetime import datetime
now = operasi.job.now(); sys.exit(0 if operasi.ready(now.replace(hour=${clock[0]}, minute=${clock[1]}, second=0)) else 1)`);
  const calm = await at([14, 0]);
  assert.equal(calm.code, 0, calm.out);
  assert.match(calm.out, /Aman untuk memulai ulang Windows sampai 18:35 WITA/);
  const soon = await at([12, 50]);
  assert.equal(soon.code, 1);
  assert.match(soon.out, /briefing 13:05 WITA kurang dari 30 menit lagi/);
  await put('preview-workspace/tasks/a.json', { status: { state: 'TASK_STATE_WORKING' } });
  const now = await run(['--siap-mulai-ulang']);
  assert.match(now.out, /ada tugas agen yang berjalan di preview-workspace/);
});
