// npm run dev: backend lokal + mock Luna (di proses ini) dan server dev Vite yang mem-proxy /api ke backend itu.
// Tidak butuh repo inti, Rust, atau kredensial. Ctrl-C menghentikan semuanya.
import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadDotEnv, startLocal } from '../server/index.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
loadDotEnv();
const vitePort = Number(process.env.VITE_PORT || 5173);
const app = await startLocal(process.env, { origins: [`http://127.0.0.1:${vitePort}`, `http://localhost:${vitePort}`] });
console.log(`Backend lokal: ${app.url} (chat: ${app.luna}, laporan: fixture sintetis)`);

const vite = spawn(path.join(root, 'node_modules/.bin/vite'), ['--port', String(vitePort), '--strictPort'], {
  cwd: root,
  stdio: 'inherit',
  env: { ...process.env, GRUN_BACKEND_URL: app.url },
});
let stopping = false;
const stop = async (code = 0) => {
  if (stopping) return;
  stopping = true;
  if (vite.exitCode === null) vite.kill();
  await app.close();
  process.exit(code);
};
vite.on('exit', (code) => stop(code ?? 0));
process.on('SIGINT', () => stop(0));
process.on('SIGTERM', () => stop(0));
