// Pemulihan preview setelah WSL dimulai ulang (scripts/preview.py --layani), dengan biner sungguhan dan HOME sementara.
// Tidak ada unit systemd, port preview, atau penyimpanan mesin ini yang tersentuh.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { chmod, cp, mkdir, mkdtemp, readFile, readdir, rename, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { binary, startOffice } from './support/office.js';

const scripts = fileURLToPath(new URL('../scripts', import.meta.url));

test('Preview pulih dari rilis tercatat tanpa membangun, mengganti rilis, atau menambah versi', async (t) => {
  const office = await startOffice();
  const home = await mkdtemp(resolve(tmpdir(), 'grun-pulih-test-'));
  const running = new Set();
  t.after(async () => {
    for (const child of running) child.kill('SIGKILL');
    await office.stop();
    await rm(home, { recursive: true, force: true });
  });
  const before = await (await office.get('/api/office/briefing')).json();
  const service = resolve(home, '.local/state/grun-ai-office');
  const state = resolve(service, 'preview');
  const release = resolve(state, 'release-uji');
  await mkdir(release, { recursive: true });
  await mkdir(resolve(service, 'fixture-runtime-4eb331b'));
  await writeFile(resolve(service, 'fixture-runtime-4eb331b/office-codes.json'), JSON.stringify({ office: office.pin }));
  await writeFile(resolve(state, 'running.json'), JSON.stringify({ sha: 'uji0000ffff', release, pid: 1 }));
  await cp(office.directory, resolve(state, 'tasks'), { recursive: true });
  const { TASK_DATA_DIR: _, PORT: __, ...env } = office.env;
  await writeFile(resolve(release, 'grun-ai-office'), `#!/bin/sh
exec env -i PORT="$PORT" TASK_DATA_DIR="$TASK_DATA_DIR" ${Object.entries(env).map(([name, value]) => `${name}='${value}'`).join(' ')} '${binary}'
`);
  await chmod(resolve(release, 'grun-ai-office'), 0o700);
  const probe = createServer();
  await once(probe.listen(0, '127.0.0.1'), 'listening');
  const { port } = probe.address();
  await new Promise((done) => probe.close(done));

  const driver = `import sys; sys.path.insert(0, ${JSON.stringify(scripts)}); import preview; preview.PORT = ${port}
preview.build = lambda: sys.exit("membangun"); sys.argv = ["preview.py", "--layani"]; preview.main()`;
  const serve = () => {
    const child = spawn('python3', ['-c', driver], { env: { PATH: process.env.PATH, HOME: home, PYTHONDONTWRITEBYTECODE: '1' } });
    running.add(child);
    let out = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (data) => { out += data; });
    const done = once(child, 'close').then(([code]) => { running.delete(child); return { code, out }; });
    return { child, done, log: () => out };
  };
  const briefing = async (task) => {
    for (let at = 0; at < 200; at += 1) {
      try {
        const response = await fetch(`http://127.0.0.1:${port}/api/office/briefing`, { headers: { 'x-access-code': office.pin } });
        if (response.ok) return await response.json();
      } catch {}
      await delay(50);
    }
    return assert.fail(`preview tidak siap: ${task.log()}`);
  };
  const files = async () => (await readdir(resolve(state, 'tasks/briefings'))).filter((name) => name.endsWith('.json')).sort();
  const record = async () => JSON.parse(await readFile(resolve(state, 'running.json'), 'utf8'));

  const kept = await files();
  for (let restart = 0; restart < 2; restart += 1) {
    const task = serve();
    const found = await briefing(task);
    assert.deepEqual([found.id, found.created_at, await files()], [before.id, before.created_at, kept], `nyala ke-${restart + 1}`);
    assert.deepEqual(await record(), { sha: 'uji0000ffff', release, pid: task.child.pid });
    // Pemicu kedua tidak mengganggu proses yang hidup.
    const second = await serve().done;
    assert.deepEqual([second.code, /sudah dipakai/.test(second.out), (await record()).pid], [0, true, task.child.pid], second.out);
    task.child.kill('SIGKILL'); // seperti WSL yang mati
    await task.done;
  }
  await rename(release, `${release}-hilang`);
  const missing = await serve().done;
  assert.deepEqual([missing.code, /tidak ditemukan/.test(missing.out), (await record()).sha], [1, true, 'uji0000ffff'], missing.out);
});
