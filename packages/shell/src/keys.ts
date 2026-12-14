// Keyboard shortcuts (v1 web/js/features/keys.js), as data: a combo string per shortcut, matched
// against the key event, plus the dispatch rules v1 learned:
//   - ⌘K / ⌘L work from anywhere, even mid-sentence ('always');
//   - single keys never fire while typing, with a modifier held, or with an overlay up ('idle');
//   - the task keys need a focused task ('task');
//   - Safari ends an IME composition before the keydown that ended it: an Enter or Escape with
//     keyCode 229 and isComposing false picked a word, and must not send or close anything;
//   - a user plugin can't take a key wisp uses itself (BUILT_IN_KEYS); built-ins (wisp.*) can.
// Pure: the dispatcher takes the event and the state, and returns what to run.

import type { KeyCombo, ShortcutDef } from './contract.ts';

/** The part of a KeyboardEvent the matcher reads. */
export interface KeyLike {
  readonly key: string;
  readonly code?: string;
  readonly keyCode?: number;
  readonly isComposing?: boolean;
  readonly metaKey: boolean;
  readonly ctrlKey: boolean;
  readonly altKey: boolean;
  readonly shiftKey: boolean;
}

/** Keys wisp's own plugins use (v1 keys.js BUILT_IN): a user plugin's shortcut can't take them. */
export const BUILT_IN_KEYS: ReadonlySet<string> = new Set([
  'n', 'j', 'k', 'o', 'enter', 'e', 'a', 'l', 'c', 'u', 'home', 'm', 'delete', 'backspace', 't', 'shift+r', 'shift+f',
  'shift+t', 'shift+u', 'shift+w', 'alt+arrowup', 'alt+arrowdown',
  's', 'r', 'v', '/', '?', 'escape', '\\', '[', ']', 'p', 'd', '1', '2', '3', '4', '5', '6', '7', '8', '9',
  'mod+k', 'mod+l', 'mod+f', 'ctrl+`', 'ctrl+.', 'ctrl+tab', 'ctrl+shift+tab',
  'mod+p', 'mod+0', 'mod+1', 'mod+2', 'mod+3', 'mod+4', 'mod+5', 'mod+6', 'mod+7', 'mod+8', 'mod+9',
]);

interface Parsed {
  readonly key: string;
  readonly mod: boolean;
  readonly ctrl: boolean;
  readonly alt: boolean;
  readonly shift: boolean;
}

const ALIASES: Record<string, string> = { esc: 'escape', return: 'enter', del: 'delete', space: ' ', backquote: '`' };

export function parseCombo(combo: KeyCombo): Parsed {
  const parts = combo.toLowerCase().split('+');
  // 'shift++' is shift and plus: an empty last part means the key was '+'
  const raw = parts.at(-1) === '' ? '+' : (parts.at(-1) ?? '');
  const mods = new Set(parts.slice(0, raw === '+' ? -2 : -1));
  return { key: ALIASES[raw] ?? raw, mod: mods.has('mod'), ctrl: mods.has('ctrl'), alt: mods.has('alt'), shift: mods.has('shift') };
}

/** Letters, digits and named keys carry Shift as a modifier; '?' or '{' already say it. */
const shiftMatters = (key: string): boolean => /^[a-z0-9]$/.test(key) || key.length > 1;

function keyOf(e: KeyLike): string {
  if (e.code === 'Backquote') return '`';
  // ⌥ on a Mac turns a letter into another character (⌥A is 'å'): the key's place says which letter it was
  if (e.altKey && e.code !== undefined && /^(Key[A-Z]|Digit[0-9])$/.test(e.code)) return e.code.slice(-1).toLowerCase();
  return e.key.length === 1 ? e.key.toLowerCase() : e.key.toLowerCase();
}

export function matches(combo: KeyCombo, e: KeyLike, apple: boolean): boolean {
  const p = parseCombo(combo);
  if (keyOf(e) !== p.key) return false;
  const wantMeta = p.mod && apple;
  const wantCtrl = p.ctrl || (p.mod && !apple);
  if (e.metaKey !== wantMeta || e.ctrlKey !== wantCtrl || e.altKey !== p.alt) return false;
  return !shiftMatters(p.key) || e.shiftKey === p.shift;
}

/** How a combo reads on this computer, for <Kbd keys>: ['⌘', 'K'] or ['Ctrl', 'K']. */
export function displayCombo(combo: KeyCombo, apple: boolean): string[] {
  const p = parseCombo(combo);
  const out: string[] = [];
  if (p.ctrl) out.push(apple ? '⌃' : 'Ctrl');
  if (p.mod) out.push(apple ? '⌘' : 'Ctrl');
  if (p.alt) out.push(apple ? '⌥' : 'Alt');
  if (p.shift) out.push('⇧');
  const named: Record<string, string> = { escape: 'esc', enter: '↵', delete: 'Del', backspace: '⌫', home: 'Home', end: 'End', tab: 'Tab', ' ': 'Space', space: 'Space', arrowup: '↑', arrowdown: '↓', arrowleft: '←', arrowright: '→', pageup: 'PgUp', pagedown: 'PgDn' };
  out.push(named[p.key] ?? (p.key.length === 1 || /^f\d{1,2}$/.test(p.key) ? p.key.toUpperCase() : p.key));
  return out;
}

/** The IME guard: this keydown only picked a word in Safari. */
export function imeArtifact(e: KeyLike): boolean {
  return e.keyCode === 229 && e.isComposing !== true && (e.key === 'Enter' || e.key === 'Escape');
}

export interface KeyState {
  readonly typing: boolean;
  readonly overlay: boolean;
  readonly focused: string | undefined;
  readonly apple: boolean;
}

/** a shortcut with its plugin; `rebound`: the person set its keys in Settings → Keyboard shortcuts */
export type Owned = ShortcutDef & { readonly plugin: string; readonly rebound?: boolean };

/** May this plugin's shortcut take its key? A key the person gave it themselves, always. */
export function allowed(s: Owned): boolean {
  if (s.plugin.startsWith('wisp.') || s.plugin === 'shell' || s.rebound === true) return true;
  const p = parseCombo(s.keys);
  const canon = `${p.mod ? 'mod+' : ''}${p.ctrl ? 'ctrl+' : ''}${p.alt ? 'alt+' : ''}${p.shift ? 'shift+' : ''}${p.key}`;
  return !BUILT_IN_KEYS.has(canon);
}

/** The shortcuts this key may run, in the order to try them (later registrations first). */
export function candidates(list: readonly Owned[], e: KeyLike, st: KeyState): Owned[] {
  const modded = e.metaKey || e.ctrlKey || e.altKey;
  const out: Owned[] = [];
  for (let i = list.length - 1; i >= 0; i--) {
    const s = list[i];
    if (!s || !matches(s.keys, e, st.apple) || !allowed(s)) continue;
    const when = s.when ?? 'idle';
    if (when !== 'always') {
      // a single key while typing is a letter; with an overlay up it's the overlay's
      const isEscape = parseCombo(s.keys).key === 'escape';
      if ((st.typing && !isEscape) || st.overlay) continue;
      if (modded && !parseCombo(s.keys).mod && !parseCombo(s.keys).ctrl && !parseCombo(s.keys).alt) continue;
      if (when === 'task' && st.focused === undefined) continue;
    }
    out.push(s);
  }
  return out;
}

// ── The person's own keys (Settings → Keyboard shortcuts, ADR-0218) ──────────────────────────────────────────────
// The `shell.keys` device setting maps a shortcut's ref (`plugin:id`) to the combo the person gave it, or to '' for
// one they took the key from (Override on a clash). The shell dispatches, and the ? sheet lists, the shortcuts with
// these applied; a plugin's own default is never changed.

/** `{ 'plugin:id': combo | '' }` */
export type KeyOverrides = Readonly<Record<string, string>>;

export const refOf = (s: Pick<Owned, 'plugin' | 'id'>): string => `${s.plugin}:${s.id}`;

/** The setting's value as overrides: anything but a string per key is dropped (a hand-edited or older value). */
export function readOverrides(v: unknown): KeyOverrides {
  if (v === null || typeof v !== 'object' || Array.isArray(v)) return {};
  const out: Record<string, string> = {};
  for (const [k, c] of Object.entries(v as Record<string, unknown>)) if (typeof c === 'string') out[k] = c;
  return out;
}

/** One combo as one string, the same for every way of writing it on this computer ('Ctrl+K' and 'mod+k' off a Mac). */
export function canonical(combo: KeyCombo, apple: boolean): string {
  const p = parseCombo(combo);
  const meta = p.mod && apple;
  const ctrl = p.ctrl || (p.mod && !apple);
  const shift = p.shift && shiftMatters(p.key);
  return `${meta ? 'meta+' : ''}${ctrl ? 'ctrl+' : ''}${p.alt ? 'alt+' : ''}${shift ? 'shift+' : ''}${p.key}`;
}

const MODIFIER_KEYS = new Set(['shift', 'control', 'alt', 'meta', 'os', 'capslock', 'fn', 'altgraph', 'dead', 'process', 'unidentified']);

/** The combo a key press makes, as `matches` reads it; undefined for a modifier alone (still being held down) or a
 *  key this computer can't bind (⊞ Windows on a PC: the OS takes it). */
export function comboOf(e: KeyLike, apple: boolean): KeyCombo | undefined {
  const key = keyOf(e);
  if (MODIFIER_KEYS.has(key)) return undefined;
  if (e.metaKey && !apple) return undefined;
  const parts: string[] = [];
  if (apple && e.metaKey) parts.push('mod');
  if (e.ctrlKey) parts.push(apple ? 'ctrl' : 'mod');
  if (e.altKey) parts.push('alt');
  if (e.shiftKey && shiftMatters(key)) parts.push('shift');
  // '+' after a modifier reads 'shift++' (parseCombo); a space is written 'space'
  parts.push(key === ' ' ? 'space' : key);
  return parts.join('+');
}

/** A combo with no ⌘, Ctrl or ⌥: a letter while typing. Escape and the F keys are never typed. */
export function bare(combo: KeyCombo): boolean {
  const p = parseCombo(combo);
  return !p.mod && !p.ctrl && !p.alt && p.key !== 'escape' && !/^f\d{1,2}$/.test(p.key);
}

/** The shortcuts with the person's keys: a rebound one takes its new combo (a bare one no longer runs while typing,
 *  or it would fire as a letter), one whose key was taken is left out. */
export function rebind(list: readonly Owned[], o: KeyOverrides): Owned[] {
  const out: Owned[] = [];
  for (const s of list) {
    const c = o[refOf(s)];
    if (c === undefined) out.push(s);
    else if (c !== '') out.push({ ...s, keys: c, rebound: true, ...(s.when === 'always' && bare(c) && { when: 'idle' as const }) });
  }
  return out;
}

/** The other shortcuts already on `combo` (by ref), as this computer reads keys: what Override takes the key from. */
export function clashes(list: readonly Owned[], ref: string, combo: KeyCombo, apple: boolean): Owned[] {
  const want = canonical(combo, apple);
  return list.filter((s) => refOf(s) !== ref && canonical(s.keys, apple) === want);
}

/** Overrides with `ref` on `combo` and the clashing shortcuts' keys taken (Override); a combo back on its default
 *  drops the override rather than keeping a copy of it. */
export function assign(o: KeyOverrides, ref: string, combo: KeyCombo, dflt: KeyCombo | undefined, taken: readonly string[], apple: boolean): KeyOverrides {
  const out: Record<string, string> = { ...o };
  if (dflt !== undefined && canonical(dflt, apple) === canonical(combo, apple)) delete out[ref];
  else out[ref] = combo;
  for (const r of taken) out[r] = '';
  return out;
}
