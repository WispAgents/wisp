// The mic's listening and cleaning (dictate.ts's engine; v1 dictate.js, ADR-0209, ADR-0220). wisp's own voice types
// the words into the box as they're said (`listenLive`). A platform's recognizer hears the words (the box shows the
// wave meanwhile, not the words); on stop they are cleaned by the user's own harness through
// `runtime.quick` (punctuation, fillers and false starts out, code names put right) and typed where the caret was, a
// space from the words around it. Cleaning off, too slow, failed, or skipped by a press on the spinner: the words land
// as heard. Lazy, with dictate-voice.ts: only a page with voice on carries it (budget, ADR-0011).
import '../i18n/lazy.ts';
import { defineCommand } from '@wisp/client';
import type { ShellContext } from '../contract.ts';
import type { Dictation, DictationError } from '../platform/types.ts';
import type { AgentOffer } from './runner.ts';
import { VOICE_CLEAN_KEY, type MicBox, type VoiceHooks } from './dictate.ts';

/** `words` said between `before` and `after`: the box's text and where the caret goes. */
export function spoken(before: string, after: string, words: string): { text: string; caret: number } {
  const w = words.trim();
  const lead = w && before && !/\s$/.test(before) ? ' ' : '';
  const tail = w && after && !/^\s/.test(after) ? ' ' : '';
  return { text: before + lead + w + tail + after, caret: (before + lead + w).length };
}

/** Where words go for a caret at `from`..`to` in `v`: a bare caret inside a word moves to that word's end, so what was
 *  said never splits it ("in d|ark" → "in dark |"). */
export function outOfWord(v: string, from: number, to: number): number {
  if (from !== to || !/\S/.test(v[from - 1] ?? '') || !/\S/.test(v[from] ?? '')) return from;
  const end = v.slice(from).search(/\s/);
  return end < 0 ? v.length : from + end;
}

/** How long the harness has to clean (a cold CLI start is most of it). */
export const CLEAN_MS = 25_000;

/** The ask that cleans `said`: the words around the caret and the task's line as context for names. */
export function cleanPrompt(said: string, context: string): string {
  return [
    'You clean up dictated text before it goes into a coding agent\'s prompt box. Rewrite the words between <said> tags',
    'as the person meant to type them: add punctuation and capitals, drop filler words (um, uh, like, you know, so),',
    'drop false starts and words they took back ("no wait", "I mean"), and fix misheard code names, file names and',
    'commands using the context. Keep their meaning, order, wording and language; do not answer, summarize, add or',
    'explain anything. Plain text: no Markdown, no backticks or quotes round names. Reply with the cleaned text only,',
    'no preamble.',
    '',
    `<context>${context.slice(-1500)}</context>`,
    `<said>${said}</said>`,
  ].join('\n');
}

/** The harness's answer as the words to type, or undefined when it isn't a cleaned version of `said` (empty, an
 *  answer to it, a refusal: far longer than what was said). */
export function cleanedOf(answer: string, said: string): string | undefined {
  const t = answer.trim().replace(/^<said>|<\/said>$/g, '').replace(/^["“](.*)["”]$/s, '$1').trim();
  if (!t || t.length > said.length * 1.5 + 40) return undefined;
  return t;
}

/** Who cleans: the setting's 'agent:model', else the first signed-in harness on the model it calls fastest. */
export function cleanerOf(setting: string, offers: readonly AgentOffer[]): { agent: string; model: string; by: string } | undefined {
  const usable = offers.filter((o) => o.available && o.signedIn !== false);
  if (setting && setting !== 'off') {
    const [agent = '', model = ''] = setting.split(':');
    const o = offers.find((x) => x.id === agent);
    return { agent, model, by: o?.models.find((m) => m.id === model)?.label || o?.name || agent };
  }
  const o = usable[0];
  if (!o) return undefined;
  const fast = o.models.find((m) => /^fastest\b/i.test(m.hint ?? ''));
  return { agent: o.id, model: fast?.id ?? '', by: fast?.label ?? o.name };
}

const agentsOf = defineCommand<{ peer: string }, AgentOffer[]>({ id: 'runtime.agents', owner: (a) => a.peer, wire: () => ({}), optimistic: 'none', pending: 'the harness list' });
const quick = defineCommand<{ peer: string; prompt: string; agent: string; model: string }, { text: string }>({
  id: 'runtime.quick',
  owner: (a) => a.peer,
  // no folder: the run reads no project's instructions (`cwd` '' is the server's own, as a quick check's)
  wire: (a) => ({ prompt: a.prompt, cwd: '', timeoutMs: CLEAN_MS, pick: { agent: a.agent, ...(a.model && { model: a.model }) } }),
  optimistic: 'none',
  pending: 'Cleaning what you said',
});

const QUIET: Readonly<Partial<Record<DictationError, true>>> = { silence: true };
/** the errors whose words name the phone: a browser or the desktop app says its own */
const PHONE_WORDS: Readonly<Partial<Record<DictationError, true>>> = { denied: true, blocked: true, network: true, busy: true, audio: true };

/** The words typed live into a box (wisp's voice, ADR-0220): each new guess of the whole dictation replaces the last
 *  one where the caret was. Typed over (the user edits while it listens): what is there stays as they left it, and
 *  only words said after that go in, at their caret then. */
export class LiveWords {
  private anchor: { before: string; after: string } | undefined;
  private shown: string | undefined;
  /** the dictation's words already in the box before the anchor moved: never typed again */
  private skipped: string[] = [];
  /** the dictation's words the box holds now */
  private words: string[] = [];
  private from: number;
  private to: number;
  private readonly box: Pick<MicBox, 'text' | 'set' | 'el'>;
  private readonly start: string;
  constructor(box: Pick<MicBox, 'text' | 'set' | 'el'>, start: string, at: { from: number; to: number }) {
    this.box = box;
    this.start = start;
    this.from = at.from;
    this.to = at.to;
  }

  /** the box's text now, and where the words go in it */
  private place(): { before: string; after: string } {
    const v = this.box.text();
    const same = this.shown === undefined ? v === this.start : v === this.shown;
    if (this.anchor && same) return this.anchor;
    const el = this.box.el();
    const f0 = same ? this.from : (el?.selectionStart ?? v.length);
    const t0 = same ? this.to : (el?.selectionEnd ?? v.length);
    const from = outOfWord(v, f0, t0);
    const to = f0 === t0 ? from : t0;
    this.anchor = { before: v.slice(0, from), after: v.slice(to) };
    return this.anchor;
  }

  /** Types `words` (all of the dictation so far); the box's text after it, and where its caret goes. */
  type(words: string): { text: string; caret: number } {
    const v = this.box.text();
    if (this.shown !== undefined && v !== this.shown) {
      // typed over: the words already shown stay where they are; new ones go at the caret now
      this.skipped = this.words;
      this.anchor = undefined;
    }
    const all = words.trim().split(/\s+/).filter(Boolean);
    const tail = all.slice(skipTo(this.skipped, all)).join(' ');
    const a = this.place();
    const s = spoken(a.before, a.after, tail);
    this.words = all;
    if (s.text !== v) this.box.set(s.text);
    this.shown = s.text;
    return s;
  }

  /** the box still holds exactly what was typed last */
  get intact(): boolean {
    return this.shown !== undefined && this.box.text() === this.shown;
  }

  /** where the words went (for the cleaned ones in their place): the text around them */
  get around(): { before: string; after: string } | undefined {
    return this.anchor;
  }
}

const wordKey = (w: string): string => w.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, '').toLowerCase();

/** Where the new words start in `all` (all of the dictation so far) when `skipped` are in the box already: past the
 *  last skipped word where `all` still has it (a later guess may merge or split words: "log in page" → "login page so"
 *  goes on at "so"), else past as many words. */
export function skipTo(skipped: readonly string[], all: readonly string[]): number {
  const last = skipped.at(-1);
  if (last === undefined) return 0;
  const k = wordKey(last);
  const near = skipped.length - 1;
  for (const d of [0, -1, 1, -2, 2]) {
    const i = near + d;
    if (i >= 0 && i < all.length && wordKey(all[i] ?? '') === k) return i + 1;
  }
  return Math.min(skipped.length, all.length);
}

/** Listens for `box` with words that come as they're said (wisp's voice): typed live, cleaned only when the user
 *  picked a harness to clean (they are punctuated already). Its stop. */
function listenLive(shell: ShellContext, box: MicBox, d: Dictation, hooks: VoiceHooks): () => void {
  const el = box.el();
  const start = box.text();
  const live = new LiveWords(box, start, { from: el?.selectionStart ?? start.length, to: el?.selectionEnd ?? start.length });
  let heard = '';
  let over = false;
  let caret = -1;
  const type = (words: string): void => {
    if (!words.trim()) return;
    heard = words;
    const t = box.el();
    // the caret follows the words while it's where they put it; one the user moved (a click, a selection) stays,
    // moved along by the words' change when it's after them (setting the text puts a caret at its end)
    const follows = !t || caret < 0 || (t.selectionStart === caret && t.selectionEnd === caret);
    const sel = t ? { from: t.selectionStart, to: t.selectionEnd, len: t.value.length } : undefined;
    caret = live.type(words).caret;
    if (!t || !w0(t)) return;
    // without taking the focus (a phone's keyboard stays down while it listens)
    if (follows || !sel) return t.setSelectionRange(caret, caret);
    // past the words (in the text after them): moved by their change; in or before them: where it was
    const end = sel.len - (live.around?.after.length ?? 0);
    const shift = (i: number): number => Math.min(i < end ? i : i + t.value.length - sel.len, t.value.length);
    t.setSelectionRange(shift(sel.from), shift(sel.to));
  };
  return d.start((e) => {
    if (e.state === 'level') return hooks.level(e.level);
    if (e.state === 'loading') return hooks.loading?.(e.progress);
    if (e.state === 'listening') return hooks.loading?.(undefined);
    if (e.state === 'partial' || e.state === 'final') type(e.text);
    if (e.state === 'error') {
      if (e.text) type(e.text);
      if (!(e.error === 'silence' && heard.trim())) sayError(shell, d, e.error);
    }
    if ((e.state === 'end' || e.state === 'error') && !over) {
      over = true;
      hooks.level(0);
      hooks.loading?.(undefined);
      if (!heard.trim()) return hooks.done();
      queueMicrotask(() => {
        const t = box.el();
        const moved = !!t && caret >= 0 && (t.selectionStart !== caret || t.selectionEnd !== caret);
        t?.focus();
        if (caret >= 0 && !moved) t?.setSelectionRange(caret, caret);
      });
      const setting = String(shell.client.settings.get(VOICE_CLEAN_KEY)() ?? '');
      // punctuated already: a harness cleans only when the user picked one (Settings → Voice → Cleaned by); the
      // device's recognizer, when it took over, is cleaned as it always was (unless cleaning is off)
      const auto = d.fellBack?.() === true;
      if (setting === 'off' || (!setting && !auto)) return (hooks.landed(box.text(), undefined), hooks.done());
      void cleanLive(shell, box, hooks, live, heard.trim(), setting);
    }
  });
}

/** whether a textarea can take a caret now (in the page, not disabled) */
const w0 = (t: HTMLTextAreaElement): boolean => t.isConnected && !t.disabled;

/** The live words, cleaned by the harness the user picked, in their place, when the box still holds them as typed. */
async function cleanLive(shell: ShellContext, box: MicBox, hooks: VoiceHooks, live: LiveWords, said: string, setting: string): Promise<void> {
  let settled = false;
  const finish = (): void => {
    if (settled) return;
    settled = true;
    hooks.done();
  };
  hooks.cleaning('', finish);
  try {
    const peer = box.peer();
    const offers = await shell.client.commands.run(agentsOf, { peer }).catch(() => [] as AgentOffer[]);
    const who = settled ? undefined : cleanerOf(setting, offers);
    if (!who) return finish();
    hooks.cleaning(who.by, finish);
    const context = [box.hint?.() ?? '', live.around?.before ?? ''].filter(Boolean).join('\n');
    const answer = await shell.client.commands.run(quick, { peer, prompt: cleanPrompt(said, context), agent: who.agent, model: who.model });
    const clean = cleanedOf(answer.text, said);
    const around = live.around;
    if (settled || !clean || !around || !live.intact) return finish();
    const asSaid = box.text();
    const s = spoken(around.before, around.after, clean);
    box.set(s.text);
    queueMicrotask(() => box.el()?.setSelectionRange(s.caret, s.caret));
    settled = true;
    hooks.landed(s.text, () => box.text() === s.text && box.set(asSaid));
    hooks.done();
  } catch (err) {
    if (!settled) shell.toast.show(shell.t('shell.mic.cleanFailed', { why: err instanceof Error ? err.message : String(err) }));
    finish();
  }
}

function sayError(shell: ShellContext, d: Dictation, error: DictationError): void {
  const msg = shell.t(`shell.mic.${error}${!d.native && PHONE_WORDS[error] ? '.web' : ''}`);
  if (QUIET[error]) shell.toast.show(msg);
  else shell.toast.error(msg, { duration: error === 'blocked' ? 8000 : 4200 });
}

/** Listens for `box`; on stop, cleans and types what was heard. Its stop. */
export function listen(shell: ShellContext, box: MicBox, d: Dictation, hooks: VoiceHooks): () => void {
  if (d.live) return listenLive(shell, box, d, hooks);
  // where the words go: the caret as the mic was pressed (the box may be typed in meanwhile: then its caret then)
  const el = box.el();
  const start = box.text();
  const at = { from: el?.selectionStart ?? start.length, to: el?.selectionEnd ?? start.length };
  let heard = '';
  let over = false;
  const say = (error: DictationError): void => {
    const msg = shell.t(`shell.mic.${error}${!d.native && PHONE_WORDS[error] ? '.web' : ''}`);
    if (QUIET[error]) shell.toast.show(msg);
    else shell.toast.error(msg, { duration: error === 'blocked' ? 8000 : 4200 });
  };
  const stop = d.start((e) => {
    if (e.state === 'level') return hooks.level(e.level);
    if (e.state === 'partial' || e.state === 'final') heard = e.text || heard;
    if (e.state === 'error') {
      if (e.text) heard = e.text;
      if (!(e.error === 'silence' && heard.trim())) say(e.error);
    }
    if ((e.state === 'end' || e.state === 'error') && !over) {
      over = true;
      hooks.level(0);
      if (!heard.trim()) return hooks.done();
      void land(shell, box, hooks, heard.trim(), start, at);
    }
  });
  return stop;
}

/** Cleans `said` and types it in. */
async function land(shell: ShellContext, box: MicBox, hooks: VoiceHooks, said: string, start: string, at: { from: number; to: number }): Promise<void> {
  // the box as it is now: unchanged since the press, the words go where the caret was; else where it is now
  const put = (words: string): { text: string; before: string; after: string } => {
    const v = box.text();
    const el = box.el();
    const same = v === start;
    const f0 = same ? at.from : (el?.selectionStart ?? v.length);
    const t0 = same ? at.to : (el?.selectionEnd ?? v.length);
    const from = outOfWord(v, f0, t0);
    const to = f0 === t0 ? from : t0;
    const before = v.slice(0, from);
    const after = v.slice(to);
    const s = spoken(before, after, words);
    box.set(s.text);
    queueMicrotask(() => {
      const t = box.el();
      t?.focus();
      t?.setSelectionRange(s.caret, s.caret);
    });
    return { text: s.text, before, after };
  };
  const setting = String(shell.client.settings.get(VOICE_CLEAN_KEY)() ?? '');
  if (setting === 'off') return (hooks.landed(put(said).text, undefined), hooks.done());
  const peer = box.peer();
  let settled = false;
  const finish = (words: string, raw: boolean): void => {
    if (settled) return;
    settled = true;
    const p = put(words);
    // the words as said, offered while the box still holds what was typed for them
    hooks.landed(p.text, raw ? undefined : () => box.text() === p.text && box.set(spoken(p.before, p.after, said).text));
    hooks.done();
  };
  // a press on the spinner keeps the words as heard, from now on (the harness list may take a moment)
  hooks.cleaning('', () => finish(said, true));
  try {
    const offers = setting ? [] : await shell.client.commands.run(agentsOf, { peer }).catch(() => [] as AgentOffer[]);
    if (settled) return;
    const who = cleanerOf(setting, offers);
    if (!who) return finish(said, true);
    hooks.cleaning(who.by, () => finish(said, true));
    const context = [box.hint?.() ?? '', start].filter(Boolean).join('\n');
    const answer = await shell.client.commands.run(quick, { peer, prompt: cleanPrompt(said, context), agent: who.agent, model: who.model });
    const clean = cleanedOf(answer.text, said);
    if (!clean && !settled) shell.toast.show(shell.t('shell.mic.unclean'));
    finish(clean ?? said, !clean);
  } catch (err) {
    if (!settled) shell.toast.show(shell.t('shell.mic.cleanFailed', { why: err instanceof Error ? err.message : String(err) }));
    finish(said, true);
  }
}
