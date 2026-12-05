// The Mac app's Developer ID path (desktop/scripts/package.mjs): a Developer ID signs with Apple's timestamp and
// needs the notary key, ad hoc needs neither, and a rejected notarization fails the build with Apple's log.

import assert from 'node:assert/strict';
import test from 'node:test';
// @ts-expect-error: a plain .mjs build script, no types
import { notarize, notaryKey, signArgs } from '../../desktop/scripts/package.mjs';

const key = { APPLE_API_KEY_PATH: '/tmp/AuthKey.p8', APPLE_API_KEY_ID: 'ABC123', APPLE_API_ISSUER: 'issuer-uuid' };

test('ad_hoc_signs_without_a_timestamp_and_a_developer_id_with_one', () => {
  assert.ok(signArgs('wisp.app').includes('--timestamp=none'));
  const dev = signArgs('wisp.app', 'Developer ID Application: X (TEAM)');
  assert.ok(dev.includes('--timestamp') && !dev.includes('--timestamp=none'));
  assert.deepEqual(dev.slice(0, 3), ['--force', '--options', 'runtime']);
});

test('ad_hoc_needs_no_notary_key_and_a_developer_id_without_one_stops', () => {
  assert.equal(notaryKey({}), null);
  assert.equal(notaryKey({ MAC_SIGN_IDENTITY: '-', ...key }), null);
  assert.throws(() => notaryKey({ MAC_SIGN_IDENTITY: 'Developer ID Application: X', APPLE_API_KEY_ID: 'ABC123' }), /APPLE_API_KEY_PATH, APPLE_API_ISSUER/);
  assert.deepEqual(notaryKey({ MAC_SIGN_IDENTITY: 'Developer ID Application: X', ...key }), { path: '/tmp/AuthKey.p8', id: 'ABC123', issuer: 'issuer-uuid' });
});

test('an_accepted_notarization_passes_and_a_rejected_one_prints_its_log_and_fails', () => {
  const k = { path: '/tmp/AuthKey.p8', id: 'ABC123', issuer: 'issuer-uuid' };
  const calls: string[][] = [];
  const exec = (status: string) => (cmd: string, args: string[]) => {
    calls.push([cmd, ...args]);
    return args[1] === 'submit' ? JSON.stringify({ id: 'sub-1', status, message: 'Processing complete' }) : '';
  };
  notarize('/out/wisp-mac-arm64.zip', k, { exec: exec('Accepted') });
  assert.deepEqual(calls[0]?.slice(0, 4), ['xcrun', 'notarytool', 'submit', '/out/wisp-mac-arm64.zip']);
  assert.ok(calls[0]?.includes('--wait'));
  assert.equal(calls.length, 1);
  calls.length = 0;
  assert.throws(() => notarize('/out/wisp-mac-arm64.dmg', k, { exec: exec('Invalid') }), /wisp-mac-arm64\.dmg ended Invalid/);
  assert.deepEqual(calls[1]?.slice(0, 4), ['xcrun', 'notarytool', 'log', 'sub-1']);
});
