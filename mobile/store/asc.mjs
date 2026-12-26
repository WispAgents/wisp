// App Store Connect's API, for the scripts beside this one.
// env: API_KEY_ID, API_ISSUER, and the key as API_KEY (the .p8 text) or ~/.appstoreconnect/private_keys/AuthKey_<id>.p8.
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';

export const BUNDLE = 'dev.trywisp.mobile';

export function must(name) {
  if (!process.env[name]) throw new Error(`${name} is not set`);
  return process.env[name];
}

function token() {
  const keyId = must('API_KEY_ID');
  const key = process.env.API_KEY || fs.readFileSync(`${os.homedir()}/.appstoreconnect/private_keys/AuthKey_${keyId}.p8`, 'utf8');
  const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
  const now = Math.floor(Date.now() / 1000);
  const data = `${b64({ alg: 'ES256', kid: keyId, typ: 'JWT' })}.${b64({ iss: must('API_ISSUER'), iat: now, exp: now + 900, aud: 'appstoreconnect-v1' })}`;
  return `${data}.${crypto.sign('sha256', Buffer.from(data), { key, dsaEncoding: 'ieee-p1363' }).toString('base64url')}`;
}

export async function api(path, method = 'GET', body) {
  const r = await fetch(`https://api.appstoreconnect.apple.com${path}`, {
    method,
    headers: { Authorization: `Bearer ${token()}`, 'Content-Type': 'application/json' },
    ...(body && { body: JSON.stringify(body) }),
  });
  const text = await r.text();
  const json = text ? JSON.parse(text) : {};
  return { status: r.status, json };
}
