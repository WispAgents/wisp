// apps/chrome: `vite build` writes the extension's two pages (compose.html, the frame over the page; popup.html, the
// toolbar's) to dist/ with the kit's CSS; build-scripts.ts then bundles the service worker and the content script, which
// Chrome loads as plain scripts. Load dist/ unpacked in chrome://extensions.
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import { kitClasses } from '@wisp/ui/vite';

export default defineConfig({
  plugins: [kitClasses(), solid()],
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'chrome116',
    // an extension page loads its files from the extension: no inlined data: URLs (the pages' CSP)
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rollupOptions: { input: { compose: 'compose.html', popup: 'popup.html' } },
  },
});
