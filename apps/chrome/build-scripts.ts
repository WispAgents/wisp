// The extension's two plain scripts, after `vite build` wrote the pages: the service worker (an ES module) and the
// content script (one IIFE: Chrome injects it into the page as a classic script).
import { build } from 'esbuild';

const common = { bundle: true, target: 'chrome116', legalComments: 'none', minify: true, logLevel: 'warning' } as const;
await build({ ...common, entryPoints: ['src/background.ts'], outfile: 'dist/background.js', format: 'esm' });
await build({ ...common, entryPoints: ['src/content.ts'], outfile: 'dist/content.js', format: 'iife' });
console.log('apps/chrome: dist/ is ready (chrome://extensions → Load unpacked)');
