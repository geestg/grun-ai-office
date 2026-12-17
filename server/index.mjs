// Menjalankan backend lokal (dan mock Luna bila LUNA_BASE_URL kosong).
//   node server/index.mjs            → API di http://127.0.0.1:4310, melayani dist/ bila sudah di-build
// Semua pengaturan lewat env (lihat .env.example). Port bawaan sengaja bukan 3001/9121 (runtime Ops).
import { existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createBackend } from './app.mjs';
import { createLuna } from './luna.mjs';
import { createMockLuna } from './mock-luna.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const DEFAULT_PORT = 4310;

// Muat .env repo (bila ada) ke process.env; nilai yang sudah ada di env tidak ditimpa.
export function loadDotEnv() {
  const file = path.join(root, '.env');
  if (process.env.GRUN_NO_DOTENV !== '1' && existsSync(file)) process.loadEnvFile(file);
}

const number = (env, key, fallback) => {
  const raw = env[key];
  if (raw === undefined || raw === '') return fallback;
  const value = Number(raw);
  if (!Number.isInteger(value) || value < 0) throw new Error(`${key} harus bilangan bulat ≥ 0.`);
  return value;
};

/** Nyalakan backend dari env. Mengembalikan { url, lunaUrl, mock, close }. */
export async function startLocal(env = process.env, extra = {}) {
  let mock = null;
  let baseUrl = env.LUNA_BASE_URL;
  if (!baseUrl) {
    mock = createMockLuna();
    baseUrl = await mock.listen();
  }
  const luna = createLuna({ baseUrl, apiKey: env.LUNA_API_KEY || '', model: env.LUNA_MODEL || undefined, maxTokens: number(env, 'MAX_TOKENS', 1500) });
  const backend = createBackend({
    port: number(env, 'PORT', DEFAULT_PORT),
    accessCode: env.ACCESS_CODE || '',
    origins: [...(env.ALLOWED_ORIGINS || '').split(',').map((s) => s.trim()).filter(Boolean), ...(extra.origins || [])],
    publicUrl: env.A2A_PUBLIC_URL || '',
    opsFixture: env.OPS_FIXTURE || '',
    ratePerMinute: number(env, 'RATE_PER_MINUTE', 15) || 15,
    dailyMax: number(env, 'DAILY_MAX_REQUESTS', 300) || 300,
    staticDir: env.STATIC_DIR || path.join(root, 'dist'),
    luna,
  });
  let url;
  try {
    url = await backend.listen(env.HOST || '127.0.0.1');
  } catch (error) {
    await mock?.close();
    throw error;
  }
  return {
    url,
    luna: mock ? 'mock Luna lokal' : 'LUNA_BASE_URL',
    close: async () => { await backend.close(); await mock?.close(); },
  };
}

if (import.meta.url === pathToFileURL(process.argv[1] || '').href) {
  try {
    loadDotEnv();
    const app = await startLocal();
    console.log(`Backend lokal GRÜN AI Office Visual: ${app.url} (chat: ${app.luna}, laporan: fixture sintetis)`);
    const quit = async () => { await app.close(); process.exit(0); };
    process.on('SIGINT', quit);
    process.on('SIGTERM', quit);
  } catch (error) {
    console.error(`Backend lokal gagal dimulai: ${error.message}`);
    process.exit(1);
  }
}
