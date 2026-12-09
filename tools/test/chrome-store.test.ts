// tools/chrome-store.ts: the version it uploads, the build digest that skips an unchanged build, and the service
// account's JWT (ADR-0192).
import { createVerify, generateKeyPairSync } from 'node:crypto';
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { assertion, compareVersions, digest, isChromeVersion, nextVersion, storeVersion } from '../chrome-store.ts';

const enc = (s: string): Uint8Array => new TextEncoder().encode(s);

describe('versions', () => {
  it('knows a Chrome version', () => {
    for (const v of ['2', '2.0', '2.0.3', '1.2.3.4', '65535.0']) assert.equal(isChromeVersion(v), true, v);
    for (const v of ['', '2.', '2.0.3.4.5', '1.0.0-alpha.31', '65536', '01.2', 'v2']) assert.equal(isChromeVersion(v), false, v);
  });

  it('compares part by part, a missing part being 0', () => {
    assert.equal(compareVersions('2.0.10', '2.0.9'), 1);
    assert.equal(compareVersions('2.0', '2.0.0'), 0);
    assert.equal(compareVersions('1.9.9', '2'), -1);
  });

  it("uploads the store's + 1 unless the manifest is already ahead", () => {
    assert.equal(nextVersion('2.0.3', '2.0.0'), '2.0.3'); // the first API upload after a hand upload of 2.0.0
    assert.equal(nextVersion('2.0.3', '2.0.3'), '2.0.4');
    assert.equal(nextVersion('2.0.3', '2.0.9'), '2.0.10');
    assert.equal(nextVersion('2.0.3', '2.1'), '2.1.1');
    assert.equal(nextVersion('3.0.0', '2.0.9'), '3.0.0'); // a deliberate major bump in the manifest wins
    assert.equal(nextVersion('2.0.3', undefined), '2.0.3');
    assert.throws(() => nextVersion('2.0.3', '2.0.65535'), /no room/);
    assert.throws(() => nextVersion('1.0.0-alpha.31', '2.0.0'), /isn't a Chrome version/);
  });

  it("reads the store's newest version from published and submitted revisions", () => {
    assert.equal(storeVersion({}), undefined);
    assert.equal(
      storeVersion({
        publishedItemRevisionStatus: {
          state: 'PUBLISHED',
          distributionChannels: [{ crxVersion: '2.0.0', deployPercentage: 100 }],
        },
        submittedItemRevisionStatus: {
          state: 'PENDING_REVIEW',
          distributionChannels: [{ crxVersion: '2.0.4' }],
        },
      }),
      '2.0.4',
    );
    assert.equal(
      storeVersion({
        publishedItemRevisionStatus: {
          distributionChannels: [{ crxVersion: '2.0.10' }, { crxVersion: '2.0.9' }],
        },
      }),
      '2.0.10',
    );
  });
});

describe('the build digest', () => {
  const build = (manifest: object, js = 'a()'): [string, Uint8Array][] => [
    ['assets/x.js', enc(js)],
    ['manifest.json', enc(JSON.stringify(manifest))],
  ];

  it('ignores the version fields this script writes, and file order', () => {
    const a = digest(build({ name: 'wisp', version: '2.0.3' }));
    const b = digest(
      build({
        name: 'wisp',
        version: '2.0.9',
        version_name: '1.0.0-alpha.32',
      }).reverse(),
    );
    assert.equal(a, b);
  });

  it('changes with any file or any other manifest field', () => {
    const a = digest(build({ name: 'wisp', version: '2.0.3' }));
    assert.notEqual(digest(build({ name: 'wisp', version: '2.0.3' }, 'b()')), a);
    assert.notEqual(digest(build({ name: 'wisp', version: '2.0.3', permissions: ['tabs'] })), a);
    assert.notEqual(digest([...build({ name: 'wisp', version: '2.0.3' }), ['icon.png', enc('')]]), a);
  });
});

describe("the service account's JWT", () => {
  it('is RS256 for the store scope and Google token audience, an hour long, verifiable with the public key', () => {
    const { privateKey, publicKey } = generateKeyPairSync('rsa', {
      modulusLength: 2048,
    });
    const key = {
      client_email: 'ci@p.iam.gserviceaccount.com',
      private_key: privateKey.export({ type: 'pkcs8', format: 'pem' }).toString(),
    };
    const jwt = assertion(key, 1_800_000_000_000);
    const [h = '', c = '', s = ''] = jwt.split('.');
    assert.deepEqual(JSON.parse(Buffer.from(h, 'base64url').toString()), {
      alg: 'RS256',
      typ: 'JWT',
    });
    assert.deepEqual(JSON.parse(Buffer.from(c, 'base64url').toString()), {
      iss: 'ci@p.iam.gserviceaccount.com',
      scope: 'https://www.googleapis.com/auth/chromewebstore',
      aud: 'https://oauth2.googleapis.com/token',
      iat: 1_800_000_000,
      exp: 1_800_003_600,
    });
    assert.equal(createVerify('RSA-SHA256').update(`${h}.${c}`).verify(publicKey, Buffer.from(s, 'base64url')), true);
  });
});
