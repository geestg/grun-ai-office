import { defineConfig, loadEnv } from 'vite';

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.GRUN_BACKEND_URL || `http://127.0.0.1:${env.PORT || 3001}`;
  const backend = { target, changeOrigin: true };
  return {
    server: {
      host: '127.0.0.1',
      port: 5173,
      strictPort: true,
      fs: {
        deny: [
          '.env',
          '.env.*',
          '*.{crt,pem,key,p12,pfx,cer,der}',
          '.npmrc',
          '.yarnrc.yml',
          '**/.git/**',
          '**/.local-work/**',
          'client_secret*.json',
        ],
      },
      proxy: { '/api': backend, '/.well-known': backend },
    },
    optimizeDeps: { include: ['three', 'three/examples/jsm/utils/BufferGeometryUtils.js', 'motion', 'lenis'] },
    build: { outDir: 'dist', chunkSizeWarningLimit: 900 },
  };
});
