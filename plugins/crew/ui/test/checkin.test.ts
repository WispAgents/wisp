// Check in now outcome and task key resolution (local, synced, remote/sandbox peer, queued).
import { expect, test } from 'vitest';
import type { EntityKey, PeerId } from '@wisp/client';
import { checkInOutcome, startedTaskKey } from '../src/checkin.ts';

const none = (): EntityKey | undefined => undefined;
const key = (s: string): EntityKey => s as EntityKey;
const peer = (s: string): PeerId => s as PeerId;

test('local_started_task_resolves_to_member_peer_key_or_existing_store_key', () => {
  expect(startedTaskKey(key('local:crew:ada'), 's-1', none)).toBe('local:s-1');
  expect(startedTaskKey(key('mac:crew:ada'), 's-1', (id) => (id === 'mac:s-1' ? key('mac:s-1') : undefined))).toBe('mac:s-1');
});

test('remote_machine_or_sandbox_task_resolves_machine_pipe_id_to_machine_peer_key', () => {
  const peers = [peer('local'), peer('box-1')];
  expect(startedTaskKey(key('local:crew:ada'), 'box-1|s-9', none, peers)).toBe('box-1:s-9');
  // already in store under machine peer
  expect(startedTaskKey(key('local:crew:ada'), 'box-1|s-9', (id) => (id === 'box-1:s-9' ? key('box-1:s-9') : undefined))).toBe('box-1:s-9');
  // machine peer not followed locally: falls back to member peer
  expect(startedTaskKey(key('local:crew:ada'), 'box-2|s-9', none, peers)).toBe('local:box-2|s-9');
});

test('checkin_outcome_opens_started_session_or_reports_queued', () => {
  expect(checkInOutcome(key('local:crew:ada'), { session: { id: 's-42' } }, none)).toEqual({ kind: 'open', key: 'local:s-42' });
  expect(checkInOutcome(key('local:crew:ada'), { queued: 'q-1', position: 1 }, none)).toEqual({ kind: 'queued' });
  expect(checkInOutcome(key('local:crew:ada'), {}, none)).toEqual({ kind: 'none' });
  expect(checkInOutcome(key('local:crew:ada'), undefined, none)).toEqual({ kind: 'none' });
});
