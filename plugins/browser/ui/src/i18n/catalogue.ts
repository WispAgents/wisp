// This plugin's first-page strings (en.json), the catalogue index.ts registers with the client. On its own so the
// first page takes only these, not `t` (../i18n.ts), which only lazily loaded code calls (ADR-0011 budgets).
import en from './en.json' with { type: 'json' };

export const catalogue: Readonly<Record<string, string>> = en;
