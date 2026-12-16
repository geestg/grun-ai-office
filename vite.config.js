import { defineConfig, loadEnv } from 'vite';

// Backend Rust berjalan terpisah (repo geestg/grun-ai-office). Vite meneruskan /api dan /.well-known ke sana.
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.GRUN_BACKEND_URL || 'http://127.0.0.1:3001';
  const proxy = { '/api': { target, changeOrigin: true }, '/.well-known': { target, changeOrigin: true } };
  return {
    server: { host: '127.0.0.1', port: 5173, strictPort: true, proxy },
    preview: { host: '127.0.0.1', port: 4173, strictPort: true, proxy },
    // three dipra-bundel saat server mulai, supaya muatan halaman pertama tidak memicu reload.
    optimizeDeps: { include: ['three'] },
    build: { outDir: 'dist', chunkSizeWarningLimit: 900 },
  };
});
