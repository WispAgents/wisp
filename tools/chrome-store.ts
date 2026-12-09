// wisp for Chrome on the Chrome Web Store (ADR-0192): upload apps/chrome/dist as a new version and submit it for review,
// through the store's v2 API as a service account. release.yml runs it after each stable release (chrome.yml), and
// Actions → chrome → Run workflow runs it by hand.
//
//   node tools/chrome-store.ts [--dist=apps/chrome/dist] [--version-name=1.0.0-alpha.32] [--force] [--dry-run]
//
// env: CWS_PUBLISHER_ID, CWS_ITEM_ID, and CWS_SERVICE_ACCOUNT (the service account's JSON key; its email is added
// in the Developer Dashboard → Account). Without the key, --dry-run still builds the zip and says what it would do.
//
// The version: Chrome wants a higher `version` on every upload, so the store's newest (published or in review) + 1
// in its last part, unless the manifest already says more. `version_name` is wisp's version, for people. A build
// whose files are the ones the last store version had (the `chrome-v*` tag's digest) isn't uploaded again, so a
// release that didn't change the extension doesn't queue a review (--force uploads anyway).
import { createHash, createSign } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';

const API = 'https://chromewebstore.googleapis.com';
const SCOPE = 'https://www.googleapis.com/auth/chromewebstore';
const TOKEN_URL = 'https://oauth2.googleapis.com/token';

// ── pure parts (tools/test/chrome-store.test.ts) ─────────────────────────────────────────────────────────────────

/** Chrome's version: 1 to 4 dot-separated integers, each 0–65535. */
export const isChromeVersion = (v: string): boolean =>
  /^\d+(\.\d+){0,3}$/.test(v) && v.split('.').every((p) => Number(p) <= 65535 && !(p.length > 1 && p.startsWith('0')));

/** -1, 0 or 1, comparing Chrome versions part by part (a missing part is 0). */
export function compareVersions(a: string, b: string): number {
  const x = a.split('.').map(Number);
  const y = b.split('.').map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] ?? 0) - (y[i] ?? 0);
    if (d) return Math.sign(d);
  }
  return 0;
}

/** The next version to upload: the manifest's when it's already above the store's, else the store's + 1 in its last part. */
export function nextVersion(manifest: string, store: string | undefined): string {
  if (!isChromeVersion(manifest)) throw new Error(`manifest version ${manifest} isn't a Chrome version`);
  if (store === undefined || compareVersions(manifest, store) > 0) return manifest;
  const parts = store.split('.').map(Number);
  while (parts.length < 3) parts.push(0);
  const last = parts.length - 1;
  parts[last] = (parts[last] ?? 0) + 1;
  if ((parts[last] ?? 0) > 65535) throw new Error(`store version ${store} has no room left in its last part`);
  return parts.join('.');
}

export interface Revision {
  readonly state?: string;
  readonly distributionChannels?: readonly {
    readonly crxVersion?: string;
    readonly deployPercentage?: number;
  }[];
}
export interface ItemStatus {
  readonly publishedItemRevisionStatus?: Revision;
  readonly submittedItemRevisionStatus?: Revision;
  readonly lastAsyncUploadState?: string;
  readonly takenDown?: boolean;
}

/** The highest version the store holds, published or submitted; undefined when it has none. */
export function storeVersion(s: ItemStatus): string | undefined {
  const all = [s.publishedItemRevisionStatus, s.submittedItemRevisionStatus]
    .flatMap((r) => r?.distributionChannels ?? [])
    .map((c) => c.crxVersion)
    .filter((v): v is string => typeof v === 'string' && isChromeVersion(v));
  return all.reduce<string | undefined>((best, v) => (best === undefined || compareVersions(v, best) > 0 ? v : best), undefined);
}

/** What a manifest says about the build, less what this script writes into it (version, version_name). */
const manifestBody = (text: string): string => {
  const { version: _v, version_name: _n, ...rest } = JSON.parse(text) as Record<string, unknown>;
  return JSON.stringify(rest);
};

/** One digest for a build: every file's path and bytes, in path order; the manifest without its version fields. */
export function digest(files: readonly (readonly [string, Uint8Array])[]): string {
  const h = createHash('sha256');
  for (const [path, bytes] of [...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
    h.update(`${path}\0`);
    h.update(path === 'manifest.json' ? manifestBody(Buffer.from(bytes).toString('utf8')) : bytes);
    h.update('\0');
  }
  return h.digest('hex');
}

export interface ServiceAccount {
  readonly client_email: string;
  readonly private_key: string;
}

/** The signed JWT a service account trades for an access token (RFC 7523, Google's OAuth 2.0 for service accounts). */
export function assertion(key: ServiceAccount, now: number): string {
  const b64 = (o: unknown): string => Buffer.from(JSON.stringify(o)).toString('base64url');
  const iat = Math.floor(now / 1000);
  const body = `${b64({ alg: 'RS256', typ: 'JWT' })}.${b64({ iss: key.client_email, scope: SCOPE, aud: TOKEN_URL, iat, exp: iat + 3600 })}`;
  return `${body}.${createSign('RSA-SHA256').update(body).sign(key.private_key).toString('base64url')}`;
}

// ── the run ──────────────────────────────────────────────────────────────────────────────────────────────────────

const arg = (name: string): string | undefined => process.argv.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
const flag = (name: string): boolean => process.argv.includes(`--${name}`);
const log = (s: string): void => console.log(`chrome-store: ${s}`);

function files(dir: string): [string, Uint8Array][] {
  const out: [string, Uint8Array][] = [];
  const walk = (d: string): void => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.isFile()) out.push([relative(dir, p).split('\\').join('/'), readFileSync(p)]);
    }
  };
  walk(dir);
  return out;
}

/** The digest the last store version was built from: the newest `chrome-v*` tag's message, `dist <sha256>`. */
function lastDigest(): string | undefined {
  try {
    const msg = execFileSync('git', ['for-each-ref', '--sort=-creatordate', '--count=1', '--format=%(contents)', 'refs/tags/chrome-v*'], { encoding: 'utf8' });
    return /dist ([0-9a-f]{64})/.exec(msg)?.[1];
  } catch {
    return undefined;
  }
}

async function call<T>(token: string, method: string, path: string, body?: string | Uint8Array, type = 'application/json'): Promise<T> {
  const r = await fetch(`${API}${path}`, {
    method,
    headers: {
      authorization: `Bearer ${token}`,
      ...(body !== undefined && { 'content-type': type }),
    },
    ...(body !== undefined && { body }),
  });
  const text = await r.text();
  if (!r.ok) throw new Error(`${method} ${path}: HTTP ${r.status} ${text.slice(0, 600)}`);
  return (text ? JSON.parse(text) : {}) as T;
}

async function accessToken(key: ServiceAccount): Promise<string> {
  const r = await fetch(TOKEN_URL, {
    method: 'POST',
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({
      grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer',
      assertion: assertion(key, Date.now()),
    }),
  });
  const j = (await r.json()) as {
    access_token?: string;
    error_description?: string;
    error?: string;
  };
  if (!r.ok || !j.access_token) throw new Error(`token: HTTP ${r.status} ${j.error ?? ''} ${j.error_description ?? ''}`.trim());
  return j.access_token;
}

const output = (name: string, value: string): void => {
  if (process.env['GITHUB_OUTPUT']) appendFileSync(process.env['GITHUB_OUTPUT'], `${name}=${value}\n`);
};

async function main(): Promise<void> {
  const dist = arg('dist') ?? 'apps/chrome/dist';
  const dry = flag('dry-run');
  const publisher = process.env['CWS_PUBLISHER_ID'] ?? '';
  const item = process.env['CWS_ITEM_ID'] ?? '';
  const raw = process.env['CWS_SERVICE_ACCOUNT'] ?? '';
  if (!dry && (!publisher || !item || !raw)) throw new Error('CWS_PUBLISHER_ID, CWS_ITEM_ID and CWS_SERVICE_ACCOUNT are needed (or --dry-run)');

  const built = files(dist);
  const sum = digest(built);
  const last = lastDigest();
  output('digest', sum);
  if (last === sum && !flag('force')) {
    log(`dist is the build the store already has (dist ${sum.slice(0, 12)}): nothing to upload`);
    output('uploaded', 'false');
    return;
  }

  const token = raw ? await accessToken(JSON.parse(raw) as ServiceAccount) : undefined;
  const base = `/v2/publishers/${publisher}/items/${item}`;
  const status = token ? await call<ItemStatus>(token, 'GET', `${base}:fetchStatus`) : {};
  if (status.takenDown) throw new Error('the item was taken down: see the Developer Dashboard');
  const manifestPath = join(dist, 'manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as Record<string, unknown>;
  const have = storeVersion(status);
  const version = nextVersion(String(manifest['version']), have);
  const name = arg('version-name');
  log(
    `store has ${have ?? 'nothing yet'}${status.submittedItemRevisionStatus?.state ? ` (submitted: ${status.submittedItemRevisionStatus.state})` : ''}; uploading ${version}${name ? ` (${name})` : ''}`,
  );

  writeFileSync(manifestPath, `${JSON.stringify({ ...manifest, version, ...(name && { version_name: name }) }, null, 2)}\n`);
  const zip = join(dist, '..', `wisp-for-chrome-${version}.zip`);
  execFileSync('zip', ['-qrX', relative(dist, zip), '.'], { cwd: dist });
  output('version', version);
  output('zip', zip);
  if (dry || !token) {
    log(`dry run: ${zip} built, nothing sent`);
    output('uploaded', 'false');
    return;
  }

  // a newer build replaces one still waiting for review (the store takes one submission at a time)
  if (status.submittedItemRevisionStatus?.state === 'PENDING_REVIEW') {
    log('cancelling the submission still in review, to submit this one');
    await call(token, 'POST', `${base}:cancelSubmission`);
  }
  let up = await call<{ uploadState?: string; crxVersion?: string }>(token, 'POST', `/upload${base}:upload`, readFileSync(zip), 'application/zip');
  for (let i = 0; up.uploadState === 'IN_PROGRESS' && i < 60; i++) {
    await new Promise((r) => setTimeout(r, 5000));
    const s = await call<ItemStatus>(token, 'GET', `${base}:fetchStatus`);
    up = { uploadState: s.lastAsyncUploadState ?? 'IN_PROGRESS' };
  }
  if (up.uploadState !== 'SUCCEEDED') throw new Error(`upload ended ${up.uploadState ?? 'without a state'}`);
  const pub = await call<{ state?: string; warningInfo?: unknown }>(token, 'POST', `${base}:publish`, JSON.stringify({}));
  log(`${version} uploaded and submitted: ${pub.state ?? 'no state'}${pub.warningInfo ? ` (warnings: ${JSON.stringify(pub.warningInfo)})` : ''}`);
  output('uploaded', 'true');
  output('state', pub.state ?? '');
}

if (import.meta.filename === process.argv[1]) {
  main().catch((e: unknown) => {
    console.error(`chrome-store: ${e instanceof Error ? e.message : String(e)}`);
    process.exit(1);
  });
}
