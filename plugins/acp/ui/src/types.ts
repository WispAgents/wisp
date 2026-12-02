// What wisp.acp's UI reads and sends (ADR-0158), field for field as plugins/acp/api/bindings/acp/*.ts (camelCase).
// One file, so switching to the generated types is one edit.
//
// Rows, on TOPIC from the home peer:
//   acp.agent   id = harness id   AgentRow (never a secret's value: its key and whether it's set)
// The switch is the `acp.enabled` setting row; the registry is `acp.registry`'s answer (cached a day on the server).

import type { PeerId } from '@wisp/client';
import type { Topic } from '@wisp/protocol';

export const TOPIC = 'plugin:wisp.acp:agents' as Topic;
export const AGENT = 'acp.agent';
export const SETTING = 'acp.enabled';

export type Via = 'npx' | 'uvx' | 'binary';

export interface TestResult {
  ok: boolean;
  at: number;
  agent?: string;
  version?: string;
  resume: boolean;
  mcp: boolean;
  images: boolean;
  signedOut: boolean;
  auth?: string[];
  error?: string;
}

export interface EnvVar {
  key: string;
  secret: boolean;
  /** the value (empty for a secret: it never leaves secrets.json) */
  value: string;
  set: boolean;
}

export interface AgentRow {
  id: string;
  name: string;
  /** the registry id it came from ('' : added by its command) */
  registry: string;
  command: string;
  args: string[];
  /** the command line as one string */
  line: string;
  env: EnvVar[];
  website: string;
  enabled: boolean;
  test?: TestResult;
  testing: boolean;
}

export interface RegistryEntry {
  id: string;
  /** the harness id adding it gives ('' : it needs one) */
  harness: string;
  name: string;
  description: string;
  version: string;
  website: string;
  via: Via;
  line: string;
  /** its program is on this computer */
  found: boolean;
  /** it's added already, as this harness id */
  added?: string;
}

export interface RegistryView {
  entries: RegistryEntry[];
  /** when the copy was fetched (ms); 0: never */
  fetchedAt: number;
  error?: string;
}

export interface EnvSet {
  key: string;
  value: string;
  secret: boolean;
}

export interface OnPeer {
  peer: PeerId;
}
