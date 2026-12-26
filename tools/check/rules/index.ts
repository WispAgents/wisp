import type { Rule } from '../core/types.ts';
import { adrNumbers } from './adr-numbers.ts';
import { commands } from './commands.ts';
import { cycles } from './cycles.ts';
import { fileUrls } from './file-urls.ts';
import { layers } from './layers.ts';
import { manifests } from './manifests.ts';
import { noAny } from './no-any.ts';
import { protocol } from './protocol.ts';
import { publicEntry } from './public-entry.ts';
import { RUST_RULES } from './rust.ts';
import { sizes } from './sizes.ts';
import { v1Coverage } from './v1-coverage.ts';

/** In ARCHITECTURE.md order. Turning one off needs an ADR (AGENTS.md). */
// `openapi` (rules/openapi.ts) is retired: it read v1's apps/server. The Rust edge builds /api/openapi.json
// from its route table, and crates/wisp/tests/serve_task.rs checks that table (ADR-0019).
export const RULES: readonly Rule[] = [layers, publicEntry, cycles, manifests, protocol, sizes, noAny, v1Coverage, commands, fileUrls, adrNumbers, ...RUST_RULES];
