import { defineConfig, loadEnv } from 'vite';
export default defineConfig(({mode}) => {
 const env = loadEnv(mode, process.cwd(), '');
 const backend = { target: `http://127.0.0.1:${env.PORT || 3001}`, changeOrigin: true };
 return { server: { host: '127.0.0.1', port: 5173, strictPort: true,
   proxy: { '/api': backend, '/.well-known': backend } },
   build: { outDir: 'dist', chunkSizeWarningLimit: 900 } };
});
