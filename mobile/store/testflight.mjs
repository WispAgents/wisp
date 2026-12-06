// After ios.yml uploads a build: wait for Apple to process it, give it its *What to Test*, add it to the external
// "Early access" group (the one whose public link the grid emails, ADR-0174) and submit it for beta review, so every
// release reaches the people already in early access with nothing done by hand. Each step is safe to run again.
//
// env: API_KEY_ID, API_ISSUER, and the key as API_KEY (the .p8 text) or ~/.appstoreconnect/private_keys/AuthKey_<id>.p8;
// VERSION (1.0.0), BUILD (the run number), WHATS_NEW (optional), GROUP (default "Early access"), DRY_RUN=1 (reads only).
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';

const env = process.env;
const BUNDLE = 'dev.trywisp.mobile';
const GROUP = env.GROUP || 'Early access';
const DRY = env.DRY_RUN === '1';
const WAIT_MS = Number(env.WAIT_MINUTES || 40) * 60_000;
const WHATS_NEW =
  env.WHATS_NEW ||
  'Sign in to wisp Cloud (Apple, GitHub or Google), open your cloud computer, then try: open a task and read its report, reply to an agent, start a new task. Send feedback from TestFlight or to hello@trywisp.dev.';

const keyId = must('API_KEY_ID');
const issuer = must('API_ISSUER');
const key = env.API_KEY || fs.readFileSync(`${os.homedir()}/.appstoreconnect/private_keys/AuthKey_${keyId}.p8`, 'utf8');
const version = must('VERSION');
const build = must('BUILD');

function must(name) {
  if (!env[name]) throw new Error(`${name} is not set`);
  return env[name];
}

function token() {
  const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
  const now = Math.floor(Date.now() / 1000);
  const data = `${b64({ alg: 'ES256', kid: keyId, typ: 'JWT' })}.${b64({ iss: issuer, iat: now, exp: now + 900, aud: 'appstoreconnect-v1' })}`;
  return `${data}.${crypto.sign('sha256', Buffer.from(data), { key, dsaEncoding: 'ieee-p1363' }).toString('base64url')}`;
}

async function api(path, method = 'GET', body) {
  const r = await fetch(`https://api.appstoreconnect.apple.com${path}`, {
    method,
    headers: { Authorization: `Bearer ${token()}`, 'Content-Type': 'application/json' },
    ...(body && { body: JSON.stringify(body) }),
  });
  const text = await r.text();
  const json = text ? JSON.parse(text) : {};
  return { status: r.status, json };
}

async function write(what, path, method, body, ok = []) {
  if (DRY) return console.log(`dry run: would ${what}`);
  const r = await api(path, method, body);
  if (r.status < 300 || ok.includes(r.status)) return console.log(`${what}: ${r.status < 300 ? 'done' : 'already'}`);
  throw new Error(`${what}: ${r.status} ${JSON.stringify(r.json.errors ?? r.json)}`);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const app = (await api(`/v1/apps?filter[bundleId]=${BUNDLE}`)).json.data?.[0];
if (!app) throw new Error(`no App Store Connect app for ${BUNDLE}`);

// 1. Apple processes the upload (usually 5 to 15 minutes)
let b;
for (const until = Date.now() + WAIT_MS; ; ) {
  const r = await api(`/v1/builds?filter[app]=${app.id}&filter[version]=${build}&filter[preReleaseVersion.version]=${version}&fields[builds]=processingState,version`);
  b = r.json.data?.[0];
  const state = b?.attributes?.processingState ?? 'not there yet';
  if (state === 'VALID') break;
  if (state === 'FAILED' || state === 'INVALID') throw new Error(`build ${version} (${build}) is ${state} in App Store Connect`);
  if (Date.now() > until) throw new Error(`build ${version} (${build}) still ${state} after ${WAIT_MS / 60_000} min: add it to ${GROUP} by hand`);
  console.log(`build ${version} (${build}): ${state}; checking again in 30 s`);
  await sleep(30_000);
}
console.log(`build ${version} (${build}) is processed: ${b.id}`);

// 2. What to Test (en-US)
const locs = (await api(`/v1/builds/${b.id}/betaBuildLocalizations`)).json.data ?? [];
const en = locs.find((l) => l.attributes.locale === 'en-US');
if (en) await write('set What to Test', `/v1/betaBuildLocalizations/${en.id}`, 'PATCH', { data: { type: 'betaBuildLocalizations', id: en.id, attributes: { whatsNew: WHATS_NEW } } });
else
  await write('add What to Test', '/v1/betaBuildLocalizations', 'POST', {
    data: { type: 'betaBuildLocalizations', attributes: { locale: 'en-US', whatsNew: WHATS_NEW }, relationships: { build: { data: { type: 'builds', id: b.id } } } },
  });

// 3. The external group whose public link the grid emails
const groups = (await api(`/v1/betaGroups?filter[app]=${app.id}&fields[betaGroups]=name,isInternalGroup`)).json.data ?? [];
const group = groups.find((g) => g.attributes.name === GROUP && !g.attributes.isInternalGroup);
if (!group) throw new Error(`no external TestFlight group named ${GROUP}`);
await write(`add to ${GROUP}`, `/v1/betaGroups/${group.id}/relationships/builds`, 'POST', { data: [{ type: 'builds', id: b.id }] });

// 4. Beta review: Apple reviews the first build of a version; later builds are usually approved at once
await write('submit for beta review', '/v1/betaAppReviewSubmissions', 'POST', { data: { type: 'betaAppReviewSubmissions', relationships: { build: { data: { type: 'builds', id: b.id } } } } }, [409]);
