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
    if (args[1] === 'submit') return JSON.stringify({ id: 'sub-1', message: 'Successfully uploaded file' });
    return args[1] === 'wait' ? JSON.stringify({ id: 'sub-1', status, message: 'Processing complete' }) : '';
  };
  notarize('/out/wisp-mac-arm64.zip', k, { exec: exec('Accepted') });
  assert.deepEqual(calls[0]?.slice(0, 4), ['xcrun', 'notarytool', 'submit', '/out/wisp-mac-arm64.zip']);
  assert.ok(!calls[0]?.includes('--wait'));
  assert.deepEqual(calls[1]?.slice(0, 4), ['xcrun', 'notarytool', 'wait', 'sub-1']);
  assert.equal(calls.length, 2);
  calls.length = 0;
  assert.throws(() => notarize('/out/wisp-mac-arm64.dmg', k, { exec: exec('Invalid') }), /wisp-mac-arm64\.dmg ended Invalid/);
  assert.deepEqual(calls[2]?.slice(0, 4), ['xcrun', 'notarytool', 'log', 'sub-1']);
});

// alpha.36: the runner went offline for a moment while notarytool polled Apple, and the 70-minute Mac job failed.
test('a_wait_that_loses_the_network_waits_again_on_the_same_submission_without_uploading_twice', () => {
  const k = { path: '/tmp/AuthKey.p8', id: 'ABC123', issuer: 'issuer-uuid' };
  const calls: string[][] = [];
  const pauses: number[] = [];
  let waits = 0;
  const exec = (cmd: string, args: string[]) => {
    calls.push([cmd, ...args]);
    if (args[1] === 'submit') return JSON.stringify({ id: 'sub-2', message: 'Successfully uploaded file' });
    waits += 1;
    if (waits < 3) throw new Error('Error: HTTPError(statusCode: nil, error: The Internet connection appears to be offline.)');
    return JSON.stringify({ id: 'sub-2', status: 'Accepted' });
  };
  notarize('/out/wisp-mac-x64.dmg', k, { exec, pause: (ms: number) => pauses.push(ms) });
  assert.equal(calls.filter((c) => c[2] === 'submit').length, 1);
  assert.deepEqual(calls.filter((c) => c[2] === 'wait').map((c) => c[3]), ['sub-2', 'sub-2', 'sub-2']);
  assert.deepEqual(pauses, [30_000, 60_000]);
});

test('a_network_that_stays_down_fails_after_the_last_try_with_its_error', () => {
  const k = { path: '/tmp/AuthKey.p8', id: 'ABC123', issuer: 'issuer-uuid' };
  let n = 0;
  const exec = () => {
    n += 1;
    throw new Error('The Internet connection appears to be offline.');
  };
  assert.throws(() => notarize('/out/wisp-mac-x64.zip', k, { exec, pause: () => {}, tries: 3 }), /appears to be offline/);
  assert.equal(n, 3);
});

test('a_rejection_that_exits_non_zero_is_read_as_the_verdict_not_tried_again', () => {
  const k = { path: '/tmp/AuthKey.p8', id: 'ABC123', issuer: 'issuer-uuid' };
  const calls: string[][] = [];
  const exec = (cmd: string, args: string[]) => {
    calls.push([cmd, ...args]);
    if (args[1] === 'submit') return JSON.stringify({ id: 'sub-3' });
    if (args[1] === 'log') return '';
    throw Object.assign(new Error('Command failed'), { stdout: JSON.stringify({ id: 'sub-3', status: 'Invalid', message: 'Processing complete' }) });
  };
  assert.throws(() => notarize('/out/wisp-mac-x64.zip', k, { exec, pause: () => assert.fail('no retry') }), /ended Invalid/);
  assert.deepEqual(calls.map((c) => c[2]), ['submit', 'wait', 'log']);
});
