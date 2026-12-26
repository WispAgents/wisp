// node build.mjs: writes index.html from page.html with the app's own icons and logos.
import { readFileSync, writeFileSync } from 'node:fs';
const src = (f) => readFileSync(new URL(`../../../apps/native/src/${f}`, import.meta.url), 'utf8');
const icons = {};
for (const m of src('icons.rs').matchAll(/^    ([A-Z_]+) = "([^"]+)";/gm)) icons[m[1]] = `<path d="${m[2]}" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/>`;
for (const m of src('logos.rs').matchAll(/name: "agent-(\w+)",\s+view: 24\.0,\s+body: r#"(.+?)"#/gs)) icons[m[1]] = m[2];
writeFileSync(new URL('index.html', import.meta.url), readFileSync(new URL('page.html', import.meta.url), 'utf8').replace('/*ICONS*/{}', () => JSON.stringify(icons)));
