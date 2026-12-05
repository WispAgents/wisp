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
  /** the ways it signs in (ADR-0164) */
  methods?: AuthMethod[];
  /** a failed test's one fix (ADR-0164) */
  fix?: Fix;
}

/** How wisp signs it in with one method: asks it (`authenticate`), keeps keys, or runs its login command. */
export type AuthKind = 'agent' | 'key' | 'terminal';

export interface AuthVar {
  name: string;
  label?: string;
  secret: boolean;
  optional: boolean;
}

export interface AuthMethod {
  id: string;
  name: string;
  description?: string;
  kind: AuthKind;
  vars?: AuthVar[];
  /** where to get the key */
  link?: string;
  command?: string;
  args?: string[];
  env?: Record<string, string>;
  /** a key method whose values are sent in `authenticate` (ADR-0166) */
  inAuthenticate?: boolean;
  /** one group of the boxes must be filled: Vertex AI's key, or its project and location (ADR-0167) */
  oneOf?: string[][];
  /** chosen with `authenticate {methodId}` before every session; its values are in the env (ADR-0167) */
  select?: boolean;
  /** without its key it reads Google Cloud's sign-in: wisp runs `gcloud auth application-default login` (ADR-0167) */
  gcloud?: boolean;
}

export type FixKind = 'install' | 'args' | 'key' | 'retry';

export interface Fix {
  kind: FixKind;
  /** install: the program (Node.js, uv, the agent) */
  what?: string;
  url?: string;
  /** install: a command that installs it, to copy */
  command?: string;
  /** args: the command line to start it with instead */
  line?: string;
  /** key: the env var it asked for */
  env?: string;
}

/** A sign-in under way, or the last one that failed. */
export interface Signing {
  method: string;
  at: number;
  link?: string;
  code?: string;
  /** a terminal login: it reads a code typed back */
  input: boolean;
  error?: string;
  live: boolean;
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
  signing?: Signing;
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
