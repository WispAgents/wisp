#!/usr/bin/env node
// Is a build of the app within what apps/native/budgets.json lets people download? (ADR-0229)
//   node tools/native-size.ts <web|android-arm64-v8a|iphone> <file> [--gzip]   --gzip: as a store packs it

import { appendFileSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const [what, file] = process.argv.slice(2);
const budgets = JSON.parse(readFileSync(join(ROOT, 'apps/native/budgets.json'), 'utf8')) as Record<string, number | string>;
const most = budgets[what ?? ''];
if (typeof most !== 'number' || !file) {
  console.error('native-size: <web|android-arm64-v8a|iphone> <file> [--gzip]');
  process.exit(2);
}
const bytes = readFileSync(file);
const size = process.argv.includes('--gzip') ? gzipSync(bytes, { level: 9 }).length : bytes.length;
const line = `the app, ${what}: ${(size / 1e6).toFixed(2)} MB of ${(most / 1e6).toFixed(2)} MB`;
console.log(line);
const summary = process.env['GITHUB_STEP_SUMMARY'];
if (summary) appendFileSync(summary, `${line}\n`);
if (size > most) {
  console.error('native-size: over its budget (apps/native/budgets.json)');
  process.exit(1);
}
