// Penjadwal briefing (scripts/briefing_job.py) dan kantor yang mengikuti briefing resmi, dengan biner sungguhan
// dan sumber sintetis di loopback. HOME-nya sementara, jadi penyimpanan dan unit di mesin ini tidak tersentuh.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { chmod, mkdir, mkdtemp, readFile, readdir, rename, rm, symlink, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { alertOf } from '../src/briefing.js';
import { binary, startOffice, wita } from './support/office.js';

const scripts = fileURLToPath(new URL('../scripts', import.meta.url));
const DRIVER = `
import json, os, sys
sys.path.insert(0, ${JSON.stringify(scripts)})
import briefing_job as job
for name, value in json.loads(os.environ["UJI"]).items():
    setattr(job, name, value)
address = job.HOST
job.hosts = lambda env: {"Supabase": tuple(address)}
sys.argv = ["briefing_job.py", os.environ.get("AKSI", "--jalankan")]
job.main()
`;

// Kantor resmi, HOME sementara berisi rilis palsu yang menjalankan biner sungguhan, dan pencatat pemanggilannya.
async function schedule(t) {
  const official = await startOffice();
  const home = await mkdtemp(resolve(tmpdir(), 'grun-jadwal-test-'));
  const running = new Set();
  t.after(async () => {
    for (const child of running) child.kill('SIGKILL');
    await official.stop();
    await rm(home, { recursive: true, force: true });
  });
  const service = resolve(home, '.local/state/grun-ai-office');
  const state = resolve(service, 'preview');
  const release = resolve(state, 'release-uji');
  await mkdir(release, { recursive: true });
  await mkdir(resolve(service, 'fixture-runtime-4eb331b'));
  await writeFile(resolve(service, 'fixture-runtime-4eb331b/office-codes.json'), JSON.stringify({ office: official.pin }));
  await writeFile(resolve(state, 'running.json'), JSON.stringify({ release }));
  await symlink(official.directory, resolve(state, 'tasks'));
  const { TASK_DATA_DIR: _, ...env } = official.env;
  const settings = Object.entries(env).map(([name, value]) => `${name}='${value}'`).join(' ');
  await writeFile(resolve(release, 'grun-ai-office'), `#!/bin/sh
echo jalan >> '${home}/panggilan'
[ -e '${home}/macet' ] && exec sleep 30
# Rilis yang mengenali penolakan keluar dengan kode 77; rilis lama hanya menulis kalimatnya.
for mode in ditolak lama; do [ -e "${home}/$mode" ] || continue
  env -i TASK_DATA_DIR="$TASK_DATA_DIR" ${settings} '${binary}' "$@"
  [ $mode = ditolak ] && exit 77
  echo 'Refresh Supabase Auth gagal.'; exit 1
done
exec env -i TASK_DATA_DIR="$TASK_DATA_DIR" ${settings} '${binary}' "$@"
`);
  await chmod(resolve(release, 'grun-ai-office'), 0o700);
  const address = new URL(official.env.GRUN_SUPABASE_RO_MOCK_URL);
  // Jadwal uji pukul 00:00 dan seterusnya, supaya selalu sudah jatuh tempo hari ini.
  const start = (options = {}) => {
    const child = spawn('python3', ['-c', DRIVER], { env: { PATH: process.env.PATH, HOME: home, PYTHONDONTWRITEBYTECODE: '1',
      UJI: JSON.stringify({ SCHEDULE: ['00:00'], PAUSES: [0, 0], READY_LIMIT: 0, READY_PAUSE: 0.05, HOST: ['127.0.0.1', Number(address.port)], ...options }) } });
    running.add(child);
    let out = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (data) => { out += data; });
    const done = once(child, 'close').then(([code]) => { running.delete(child); return { code, out }; });
    return { child, done, log: () => out };
  };
  const files = async () => (await readdir(resolve(official.directory, 'briefings'))).filter((name) => name.endsWith('.json')).sort();
  return {
    official, home, start, files,
    run: (options) => start(options).done,
    calls: async () => (await readFile(resolve(home, 'panggilan'), 'utf8').catch(() => '')).split('\n').filter(Boolean).length,
    // Sesi di profil: login mengganti isinya, dan hanya itu yang membuka jadwal yang ditolak.
    login: async (token) => { const profile = resolve(home, '.config/grun-ai-office/supabase-ro.env'); await mkdir(resolve(profile, '..'), { recursive: true }); await writeFile(profile, `sesi=${token}`); },
    mode: (name, on) => (on ? writeFile(resolve(home, name), '') : rm(resolve(home, name), { force: true })),
    stuck: (on) => (on ? writeFile(resolve(home, 'macet'), '') : rm(resolve(home, 'macet'), { force: true })),
    slots: async () => Object.values(JSON.parse(await readFile(resolve(state, 'jadwal/catatan.json'), 'utf8')).jadwal),
    briefing: async () => (await official.get('/api/office/briefing')).json(),
    notices: async () => (await (await official.get('/api/office/notifications')).json()).notifications.map((notice) => notice.id),
  };
}
const until = async (check) => { for (let at = 0; at < 200; at += 1) { if (await check()) return; await delay(25); } assert.fail('tidak tercapai dalam 5 detik'); };
const correct = (row) => ({ ...row, room_nights: row.room_nights + 1, pick_up: { ...row.pick_up, channels: row.pick_up.channels.map((channel, at) => (at ? channel : { ...channel, room_nights: channel.room_nights + 1 })) } });

// Jadwal uji 00:00 sampai 00:02 harus sudah jatuh tempo dan 23:59 belum, jadi uji di sekitar tengah malam WITA menunggu.
test.before(async () => {
  const minute = () => Math.floor((Date.now() / 60e3 + 8 * 60) % 1440);
  while (minute() >= 1438 || minute() < 3) await delay(5000);
});

test('Satu jadwal menerbitkan satu versi, dan pemicu berikutnya tidak mengulangnya', async (t) => {
  const job = await schedule(t);
  const first = await job.run();
  assert.equal(first.code, 0, first.out);
  assert.match(first.out, new RegExp(`selesai\\. Versi ${wita()}\\.1, versi baru`));
  for (let again = 0; again < 2; again += 1) assert.match((await job.run()).out, /sudah selesai dengan versi .*Tidak ada yang dijalankan/);
  assert.deepEqual([await job.calls(), await job.files()], [1, [`${wita()}.1.json`]]);
  // Jadwal berikutnya: tanpa koreksi versinya tetap, dengan koreksi naik satu.
  assert.match((await job.run({ SCHEDULE: ['00:00', '00:01'] })).out, new RegExp(`Versi ${wita()}\\.1, isi tidak berubah`));
  job.official.state.adjust = correct;
  assert.match((await job.run({ SCHEDULE: ['00:00', '00:01', '00:02'] })).out, new RegExp(`Versi ${wita()}\\.2, versi baru`));
  assert.equal((await job.briefing()).id, `${wita()}.2`, 'kantor resmi menampilkan hasil jadwal');
  assert.equal((await job.notices()).filter((id) => id.startsWith('briefing:')).length, 1);
  assert.deepEqual((await job.slots()).map((slot) => slot.status), ['selesai', 'selesai', 'selesai']);
});

test('Sumber putus: percobaan dibatasi, angka terakhir tetap, dan pemulihan tercatat', async (t) => {
  const job = await schedule(t);
  await job.run();
  const before = await job.briefing();
  const next = { SCHEDULE: ['00:00', '00:01'] };
  // Jaringan tidak siap: sumber dan penyimpanan tidak disentuh.
  const offline = await job.run({ ...next, HOST: ['127.0.0.1', 9] });
  assert.equal(offline.code, 1);
  assert.match(offline.out, /gagal \(1 dari 3 run\): jaringan tidak siap/);
  assert.deepEqual([await job.calls(), await job.briefing()], [1, before]);

  job.official.state.down = true;
  const failed = await job.run(next);
  assert.equal(failed.code, 1, failed.out);
  assert.match(failed.out, /percobaan 3 dari 3: sebagian sumber gagal dibaca, angka terakhir dipertahankan/);
  assert.equal(await job.calls(), 4);
  const kept = await job.briefing();
  assert.deepEqual([kept.id, kept.text, kept.refresh_failed], [before.id, before.text, true]);

  job.official.state.down = false;
  const healed = await job.run(next);
  assert.equal(healed.code, 0, healed.out);
  assert.match(healed.out, /Pulih setelah 2 kegagalan/);
  const after = await job.briefing();
  assert.deepEqual([after.id, after.refresh_failed, await job.files()], [before.id, false, [`${wita()}.1.json`]]);

  // Setelah tiga run gagal, pemicu lain menunggu jadwal berikutnya.
  const last = { SCHEDULE: ['00:00', '00:01', '00:02'], HOST: ['127.0.0.1', 9] };
  for (let at = 0; at < 3; at += 1) assert.equal((await job.run(last)).code, 1);
  const halted = await job.run(last);
  assert.deepEqual([halted.code, /sudah gagal 3 kali/.test(halted.out)], [0, true]);
});

test('Sesi yang ditolak tidak dicoba berulang, dan login melanjutkan jadwal yang sama tanpa versi ganda', async (t) => {
  const job = await schedule(t);
  await job.login('satu');
  await job.run();
  const before = await job.briefing();
  const next = { SCHEDULE: ['00:00', '00:01'] };
  job.official.state.down = true;
  await job.mode('ditolak', true);
  const refused = await job.run(next);
  assert.equal(refused.code, 1, refused.out);
  assert.match(refused.out, /percobaan 1 dari 3: sesi Supabase ditolak, menunggu login ulang; angka terakhir dipertahankan/);
  assert.equal(await job.calls(), 2, 'satu percobaan, bukan tiga');
  const kept = await job.briefing();
  assert.deepEqual([kept.id, kept.text, kept.refresh_failed], [before.id, before.text, true]);
  // Pemicu ulang systemd tidak menyentuh sumber selama sesinya sama.
  for (let again = 0; again < 2; again += 1) {
    const waiting = await job.run(next);
    assert.deepEqual([waiting.code, /masih ditolak/.test(waiting.out), await job.calls()], [0, true, 2], waiting.out);
  }
  // Login: jadwal yang sama dilanjutkan, versinya tetap satu, dan peringatannya hilang.
  job.official.state.down = false;
  await job.mode('ditolak', false);
  await job.login('dua');
  const healed = await job.run(next);
  assert.equal(healed.code, 0, healed.out);
  assert.match(healed.out, /sudah diperbarui[\s\S]*selesai/);
  const after = await job.briefing();
  assert.deepEqual([after.id, after.refresh_failed, await job.files()], [before.id, false, [`${wita()}.1.json`]]);
  const notices = await job.notices();
  assert.equal(new Set(notices).size, notices.length);
  assert.deepEqual([notices.filter((id) => id.startsWith('briefing:')).length, notices.filter((id) => id.startsWith('sumber-gagal')).length], [1, 0]);

  // Rilis lama tidak membedakan penyebabnya: satu kegagalan diulang sekali, yang kedua dibaca sebagai penolakan.
  job.official.state.down = true;
  await job.mode('lama', true);
  const calls = await job.calls();
  const old = await job.run({ SCHEDULE: ['00:00', '00:01', '00:02'] });
  assert.deepEqual([old.code, await job.calls() - calls], [1, 2], old.out);
  assert.match(old.out, /percobaan 2 dari 3: sesi Supabase ditolak/);
});

test('Jaringan yang datang terlambat ditunggu, dan pemuatan VHP yang belum ada dicoba lagi', async (t) => {
  const job = await schedule(t);
  const probe = createServer();
  await once(probe.listen(0, '127.0.0.1'), 'listening');
  const { port } = probe.address();
  await new Promise((done) => probe.close(done));
  const waiting = { READY_LIMIT: 20, HOST: ['127.0.0.1', port] };
  // Dihentikan selagi menunggu: tercatat terputus, dan sumber belum dibaca.
  const stopped = job.start(waiting);
  await until(() => stopped.log().includes('Menunggu jaringan: Supabase belum terjangkau.'));
  stopped.child.kill('SIGTERM');
  assert.equal((await stopped.done).code, 143);
  assert.deepEqual([(await job.slots())[0].status, await job.calls()], ['terputus', 0]);
  // Jaringan kembali di tengah tunggu.
  const late = job.start(waiting);
  await until(() => late.log().includes('Menunggu jaringan'));
  const network = createServer((socket) => socket.end());
  t.after(() => network.close());
  await once(network.listen(port, '127.0.0.1'), 'listening');
  const ready = await late.done;
  assert.equal(ready.code, 0, ready.out);
  assert.match(ready.out, /melanjutkan run yang terputus[\s\S]*Jaringan siap setelah[\s\S]*versi baru/);

  // Pemuatan terakhir masih pukul 18.00 WITA kemarin, jauh sebelum jadwal ini.
  job.official.state.adjust = (row) => {
    const last_loaded_at = `${row.business_date}T10:00:00Z`;
    return { ...row, last_loaded_at, pick_up: { ...row.pick_up, last_loaded_at } };
  };
  const old = await job.run({ SCHEDULE: ['00:00', '00:01'] });
  assert.equal(old.code, 0, old.out);
  assert.equal(old.out.match(/percobaan \d dari 3: pemuatan VHP untuk jadwal ini belum ada/g)?.length, 2, old.out);
  assert.match(old.out, /selesai\. .*pemuatan VHP untuk jadwal ini belum ada/);
  assert.equal((await job.files()).length, 1);
});

test('Run yang mati mendadak dilanjutkan, dan dua run tidak berjalan bersamaan', async (t) => {
  const job = await schedule(t);
  await job.stuck(true);
  const killed = job.start();
  await until(async () => await job.calls() === 1);
  const second = await job.run();
  assert.deepEqual([second.code, /Run lain masih berjalan/.test(second.out), await job.calls()], [0, true, 1]);
  killed.child.kill('SIGKILL'); // seperti WSL yang mati: tidak ada kesempatan mencatat
  await killed.done;
  assert.deepEqual([(await job.slots())[0].status, await job.files()], ['berjalan', []]);
  await job.stuck(false);
  const resumed = await job.run();
  assert.equal(resumed.code, 0, resumed.out);
  assert.match(resumed.out, /terputus sebelum selesai[\s\S]*melanjutkan run yang terputus[\s\S]*versi baru/);
  assert.deepEqual(await job.files(), [`${wita()}.1.json`]);
  // Pembacaan yang macet dihentikan pada batas waktunya.
  await job.stuck(true);
  const hung = await job.run({ SCHEDULE: ['00:00', '00:01'], ATTEMPT_LIMIT: 0.3 });
  assert.deepEqual([hung.code, hung.out.match(/melewati 0\.3 detik\./g).length >= 3], [1, true], hung.out);
  await job.stuck(false);
  // Jadwal kemarin tidak dijalankan pada tanggal hari ini.
  const missed = await job.run({ SCHEDULE: ['23:59'] });
  assert.deepEqual([missed.code, /terlewat/.test(missed.out)], [0, true]);
  assert.deepEqual(await job.files(), [`${wita()}.1.json`]);
});

test('Kantor pengikut: versi sama dengan yang resmi, tidak pernah membuat sendiri, dan laporan khusus tetap jalan', async (t) => {
  const job = await schedule(t);
  const env = { GRUN_BRIEFING_OFFICIAL_DIR: job.official.directory };
  let office = await startOffice({ env });
  t.after(() => office.stop());
  const read = async (method = 'GET') => { const response = await office.get('/api/office/briefing', { method }); return { status: response.status, ...(await response.json()) }; };
  // Belum ada briefing resmi: membuka dan memperbarui halaman tidak menerbitkan apa pun.
  for (const method of ['GET', 'POST']) assert.equal((await read(method)).status, 404);
  assert.equal(office.state.reads, 0);

  await job.run();
  const first = await read();
  assert.deepEqual([first.id, first.official], [`${wita()}.1`, { waiting_for: null, lost_since: null }]);
  job.official.state.adjust = correct;
  await job.run({ SCHEDULE: ['00:00', '00:01'] });
  // Halaman hasil agen, yang diperiksa tiap menit, sudah membawa versi baru tanpa dimuat ulang.
  const feed = await (await office.get('/api/office/feed')).json();
  assert.equal(feed.reports.filter((entry) => entry.id === `${wita()}.2`).length, 1);
  const second = await read('POST');
  const { official: _, ...mine } = second;
  assert.deepEqual(mine, { status: 200, ...(await job.briefing()) });
  assert.equal(office.state.reads, 0, 'sumber hanya dibaca oleh jadwal');

  // Laporan khusus dan revisinya milik kantor ini, dan tidak masuk penyimpanan resmi.
  const made = await office.ask(`Buat laporan Pick Up Uluwatu ${wita(-1)} dalam PDF`);
  assert.ok(made.report?.id, made.text);
  assert.equal((await office.get(`/api/office/reports/${made.report.id}/laporan.pdf`)).status, 200);
  const revised = await office.ask('Tambahkan format HTML', { report: made.report.id, history: [{ role: 'user', content: 'Buat laporan' }, { role: 'assistant', content: made.text }] });
  assert.ok(revised.report?.id && revised.report.id !== made.report.id, revised.text);
  assert.equal((await readdir(job.official.directory)).includes('reports'), false);

  // Penyimpanan resmi hilang lalu kembali.
  const folder = resolve(job.official.directory, 'briefings');
  await rename(folder, `${folder}-pindah`);
  const lost = await read();
  assert.deepEqual([lost.id, typeof lost.official.lost_since], [`${wita()}.2`, 'string']);
  assert.match(alertOf(lost), /terputus\. Salinan terakhir tetap ditampilkan/);
  await rename(`${folder}-pindah`, folder);
  assert.equal((await read()).official.lost_since, null);
  assert.match(office.log(), /gagal, salinan terakhir dipakai[\s\S]*Sinkronisasi briefing resmi pulih/);
});

test('Peringatan papan menyebut briefing yang belum terbit, bukan menutupnya', () => {
  const base = { date: '2026-12-31', refresh_failed: false, source_alert: false };
  assert.equal(alertOf(base), '');
  assert.equal(alertOf({ ...base, official: { waiting_for: '2027-01-01', lost_since: null } }), 'Briefing resmi 1 Januari belum terbit. Ini briefing 31 Desember.');
  assert.equal(alertOf({ ...base, refresh_failed: true, official: { waiting_for: null, lost_since: null } }), 'Sebagian sumber gagal dibaca. Angka terakhir dipertahankan.');
});
