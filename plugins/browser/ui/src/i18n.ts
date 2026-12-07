// t('key'): this plugin's strings (src/i18n/en.json, registered with the client through the
// catalogue in index.ts, i18n/catalogue.ts). PluginClient has no `t` yet, so the lookup is local and follows
// @wisp/client's rules: `{name}` placeholders, and `key.one` / `key.other` with a numeric `count`.
// Keys are typed: a missing string fails typecheck.

import { catalogue } from './i18n/catalogue.ts';

type EagerJson = typeof import('./i18n/en.json', { with: { type: 'json' } });
type Eager = EagerJson extends { default: infer D } ? D : EagerJson;
type LazyJson = typeof import('./i18n/en.lazy.json', { with: { type: 'json' } });
type Lazy = LazyJson extends { default: infer D } ? D : LazyJson;
type Raw = keyof Eager | keyof Lazy;
type Base<K> = K extends `${infer B}.one` ? B : K extends `${infer B}.other` ? B : K;
export type Key = Base<Raw> | Raw;
export type Vars = Readonly<Record<string, string | number>>;


const fill = (s: string, vars: Vars | undefined): string =>
  vars ? s.replace(/\{(\w+)\}/g, (m, name: string) => (Object.hasOwn(vars, name) ? String(vars[name]) : m)) : s;

export function t(key: Key, vars?: Vars): string {
  const count = vars?.['count'];
  const plural = typeof count === 'number' ? catalogue[`${key}.${count === 1 ? 'one' : 'other'}`] : undefined;
  return fill(plural ?? catalogue[key] ?? key, vars);
}
