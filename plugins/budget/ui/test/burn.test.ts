import { expect, test } from 'vitest';
import { burnLines, burnReport, burnRows, type BurnRate } from '../src/burn.ts';

const rate = (version: string, perM: number, tokens: number, model = 'gemini-3-pro', enough = tokens >= 2e6): BurnRate => ({ window: 'five_hour', label: '5-hour', model, version, perM, tokens, runs: 5, enough, since: 1 });

// TRY-37: each window and model is one row, its versions newest first, a version under 2M tokens says it can't compare yet
test('burn_rates_group_by_window_and_model_and_the_jump_names_both_versions', () => {
  const list = [rate('1.5.17', 8, 2.5e6), rate('1.5.16', 2, 2.5e6), rate('1.5.16', 3, 1e6, 'gemini-3-flash')];
  const rows = burnRows(list);
  expect(rows.map((r) => `${r.model} ${r.words}`)).toEqual(['gemini-3-pro 5-hour', 'gemini-3-flash 5-hour']);
  expect(rows[0]?.accounts.map((a) => a.label)).toEqual(['1.5.17', '1.5.16']);
  expect(rows[0]?.accounts[0]?.parts[0]).toBe('8.00% per 1M');
  expect(rows[1]?.accounts[0]?.parts).toContain('too few to compare');
  const j = { id: 'burn:five_hour|gemini-3-pro|1.5.16|1.5.17', window: 'five_hour', label: '5-hour', model: 'gemini-3-pro', from: '1.5.16', to: '1.5.17', ratio: 4, fromPerM: 2, toPerM: 8 };
  expect(burnLines(j, 'Antigravity').title).toBe('Antigravity 1.5.17 uses 4.0x the plan per token of 1.5.16');
  expect(burnLines(j, 'Antigravity').text).toContain('1.5.17 takes 8.00% of the 5-hour window per 1M tokens; 1.5.16 took 2.00%');
  expect(burnReport('Antigravity', '', list).split('\n')).toHaveLength(4);
});
