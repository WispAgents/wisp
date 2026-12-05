// The phone bundle as the stores ship it (minified, split, its first-screen preloads), with the dev stand-ins for the
// native side and two mock computers, to measure the app's start in a browser (qa/phone-first-paint.mjs):
//   PERF_OUT=/tmp/phone-perf npx vite build -c vite.perf.config.ts
//   PERF_OUT=/tmp/phone-perf npx vite preview -c vite.perf.config.ts   → http://127.0.0.1:5192/?platform=android
import { defineConfig, mergeConfig, type UserConfig } from 'vite';
import base from './vite.config.ts';
import { mockPeer } from '../../apps/web/dev/vite-mock.ts';

export default defineConfig((env) => {
  const b = (base as (e: typeof env) => UserConfig)(env);
  return mergeConfig(b, {
    plugins: env.command === 'build' ? [] : [mockPeer()],
    // main.tsx takes the stand-ins only in DEV; the rest of the bundle is the production one
    define: { 'import.meta.env.DEV': 'true' },
    build: { outDir: process.env['PERF_OUT'] ?? '/tmp/phone-perf', emptyOutDir: true },
    preview: { port: 5192, host: '127.0.0.1' },
  });
});
