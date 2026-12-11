// The mic's listening and cleaning (dictate.ts's engine; v1 dictate.js, ADR-0209): the platform's recognizer hears the
// words (the box shows the wave meanwhile, not the words); on stop they are cleaned by the user's own harness through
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

/** Listens for `box`; on stop, cleans and types what was heard. Its stop. */
export function listen(shell: ShellContext, box: MicBox, d: Dictation, hooks: VoiceHooks): () => void {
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
