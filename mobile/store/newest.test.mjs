import assert from 'node:assert/strict';
import { test } from 'node:test';
import { newest } from './newest.mjs';

const URL = 'https://testflight.apple.com/join/AbC123xy';
const build = (version, state) => ({
  b: { type: 'builds', id: `b${version}`, attributes: { version }, relationships: { buildBetaDetail: { data: { type: 'buildBetaDetails', id: `d${version}` } } } },
  d: { type: 'buildBetaDetails', id: `d${version}`, attributes: { externalBuildState: state } },
});
const answer = (...all) => ({ data: all.map((x) => x.b), included: all.map((x) => x.d) });

test('a build still in review is not said to be out', () => {
  assert.deepEqual(newest(answer(build('412', 'WAITING_FOR_BETA_REVIEW'), build('99', 'IN_BETA_TESTING'), build('401', 'IN_BETA_TESTING')), URL), { build: 401, url: URL });
});

test('no build out yet is null', () => {
  assert.equal(newest(answer(build('412', 'IN_BETA_REVIEW')), URL), null);
  assert.equal(newest({ data: [] }, URL), null);
});
