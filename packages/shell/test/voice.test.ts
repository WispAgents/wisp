// The prompt's mic (F-comp-14, ADR-0209 look A): a press listens (the box is the wave, the words aren't typed yet), a
// press on the stop ends it, the words are cleaned by the user's own harness (runtime.quick) and typed where the caret
// was, a space from the words around it; "Use what I said" puts them back as heard. Cleaning off, failed or skipped:
// the words as heard. The Android app always has the mic; a browser with a speech recognizer has it once Voice is on.
import { createRoot } from 'solid-js';
import { expect, test } from 'vitest';
import type { VoiceProps } from '@wisp/ui';
import { useMic, VOICE_CLEAN_KEY, VOICE_KEY } from '../src/frame/dictate.ts';
import { cleanedOf, cleanerOf, cleanPrompt, outOfWord, spoken } from '../src/frame/dictate-run.ts';
import type { AgentOffer } from '../src/frame/runner.ts';
import { androidDictation, androidPlatform } from '../src/platform/android.ts';
import { nullPlatform } from '../src/platform/index.ts';
import { webDictation } from '../src/platform/speech.ts';
import { heardOf, listen as webListen, speechError } from '../src/platform/speech-run.ts';
import type { ShellContext } from '../src/contract.ts';
import type { DictationEvent, Platform, PlatformWindow, SpeechRec } from '../src/platform/types.ts';

interface Fake {
  readonly shell: ShellContext;
  readonly toasts: string[];
  readonly asked: { id: string; args: Record<string, unknown> }[];
}

/** A shell whose settings are `settings` and whose `runtime.quick` answers `clean` (a promise it can hold). */
function fakeShell(platform: Platform, settings: Record<string, unknown>, clean: (prompt: string) => Promise<string>): Fake {
  const toasts: string[] = [];
  const asked: Fake['asked'] = [];
  const offers: AgentOffer[] = [
    { id: 'codex', name: 'Codex', available: false, models: [], efforts: [] },
    {
      id: 'claude',
      name: 'Claude Code',
      available: true,
      signedIn: true,
      efforts: [],
      models: [
        { id: '', label: 'Default' },
        { id: 'opus', label: 'Opus', hint: 'Most capable' },
        { id: 'haiku', label: 'Haiku', hint: 'Fastest, for quick tasks' },
      ] as AgentOffer['models'],
    },
  ];
  const shell = {
    platform,
    t: (k: string, v?: Record<string, unknown>) => (v ? `${k}(${Object.values(v).join(',')})` : k),
    toast: { show: (m: string) => toasts.push(m), error: (m: string) => toasts.push(`bad:${m}`) },
    client: {
      settings: { get: (k: string) => () => settings[k] },
      commands: {
        run: async (def: { id: string; wire: (a: unknown) => Record<string, unknown> }, args: Record<string, unknown>) => {
          asked.push({ id: def.id, args: def.wire(args) });
          if (def.id === 'runtime.agents') return offers;
          if (def.id === 'runtime.quick') return { text: await clean(String(def.wire(args)['prompt'])), agent: 'claude', model: 'haiku' };
          throw new Error(`unexpected ${def.id}`);
        },
      },
    },
  } as unknown as ShellContext;
  return { shell, toasts, asked };
}

function fakeWindow(app: PlatformWindow['wispAndroid']): PlatformWindow & { fire(detail: unknown): void } {
  const fns: ((e: Event) => void)[] = [];
  return {
    navigator: { platform: 'Linux', userAgent: 'wispMobile', language: 'en-US' } as Navigator,
    document: {} as Document,
    matchMedia: () => ({ matches: false }) as MediaQueryList,
    addEventListener: (_t: string, fn: (e: Event) => void) => fns.push(fn),
    removeEventListener: () => {},
    open: () => null,
    location: { reload: () => {}, origin: 'http://127.0.0.1:4791' },
    ...(app && { wispAndroid: app }),
    fire(detail) {
      for (const f of fns) f({ type: 'wisp-dictation', detail } as unknown as Event);
    },
  };
}

/** until `ok`, to a clock deadline */
async function until(ok: () => boolean): Promise<void> {
  const end = performance.now() + 4000;
  while (!ok() && performance.now() < end) await new Promise((r) => setTimeout(r, 0));
}

/** an Android app with a speech service, its mic in a box holding `text` with the caret at `caret` */
function androidBox(settings: Record<string, unknown>, clean: (prompt: string) => Promise<string>, text: string, caret: number) {
  const calls: string[] = [];
  const w = fakeWindow({ dictate: () => calls.push('start'), dictateStop: () => calls.push('stop'), dictation: () => true });
  const d = androidDictation(w);
  const fake = fakeShell(nullPlatform({ kind: 'android', ...(d && { dictation: d }) }), settings, clean);
  const box = { text, focused: 0 };
  const el = { selectionStart: caret, selectionEnd: caret, setSelectionRange: () => {}, focus: () => box.focused++ } as unknown as HTMLTextAreaElement;
  let dispose = (): void => {};
  const slot = createRoot((dd) => {
    dispose = dd;
    return useMic(fake.shell, { text: () => box.text, set: (v) => (box.text = v), el: () => el, peer: () => 'local', hint: () => 'Fix login', part: 'composer' });
  });
  const voice = (): VoiceProps | undefined => slot()?.props();
  return { ...fake, calls, w, box, voice, dispose };
}

/** the mic once its lazy half is here (it shows as that lands) */
async function ready(a: { voice: () => VoiceProps | undefined }): Promise<void> {
  a.voice();
  await until(() => a.voice() !== undefined);
}

test('the mic listens as a wave then types the cleaned words at the caret_v1_dictate', async () => {
  expect(spoken('fix the', '', 'login page')).toEqual({ text: 'fix the login page', caret: 18 });
  expect(spoken('fix ', 'now', 'it')).toEqual({ text: 'fix it now', caret: 6 });
  expect(spoken('', '', '  hello ')).toEqual({ text: 'hello', caret: 5 });
  // a bare caret inside a word: the words go after it, never splitting it
  expect(outOfWord('in dark mode', 4, 4)).toBe(7);
  expect(outOfWord('in dark', 4, 4)).toBe(7);
  expect(outOfWord('in dark', 3, 3), 'at a word start').toBe(3);
  expect(outOfWord('in dark', 3, 5), 'a selection is replaced as it is').toBe(3);
  // no bridge, or a phone without a speech service: no mic
  expect(androidDictation(fakeWindow(undefined))).toBeUndefined();
  expect(androidDictation(fakeWindow({ dictate: () => {}, dictateStop: () => {}, dictation: () => false }))).toBeUndefined();

  const a = androidBox({}, async (p) => (p.includes('um the login') ? 'the login page' : '?'), 'fix  bug', 4);
  await ready(a);
  const v = (): VoiceProps => {
    const x = a.voice();
    if (!x) throw new Error('no mic');
    return x;
  };
  expect(v().phase).toBe('idle');
  v().act.onClick?.();
  expect(v().phase, 'the stop shows at once').toBe('listening');
  expect(v().elapsed).toBe('0:00');
  await until(() => a.calls.includes('start'));
  // the words aren't typed while listening: the box is the wave, fed by the loudness
  a.w.fire({ state: 'partial', text: 'um the login' });
  a.w.fire({ state: 'level', text: '1' });
  expect(a.box.text).toBe('fix  bug');
  expect(v().level?.()).toBe(1);
  v().act.onClick?.();
  expect(a.calls.at(-1)).toBe('stop');
  expect(v().phase, 'the spinner shows at the press, before any answer').toBe('cleaning');
  expect(v().note).toBe('shell.mic.cleaningAny');
  a.w.fire({ state: 'final', text: 'um the login' });
  a.w.fire({ state: 'end' });
  await until(() => a.box.text !== 'fix  bug');
  // cleaned by the first signed-in harness on the model it calls fastest, with no project folder
  const quick = a.asked.find((q) => q.id === 'runtime.quick');
  expect(quick?.args).toMatchObject({ cwd: '', pick: { agent: 'claude', model: 'haiku' } });
  expect(String(quick?.args['prompt'])).toContain('<said>um the login</said>');
  expect(String(quick?.args['prompt'])).toContain('Fix login');
  expect(a.box.text).toBe('fix the login page bug');
  expect(v().phase).toBe('idle');
  expect(v().level?.()).toBe(0);
  // the words as said, once
  expect(v().raw?.label).toBe('shell.mic.raw');
  v().raw?.act.onClick?.();
  expect(a.box.text).toBe('fix um the login bug');
  expect(v().raw).toBeUndefined();
  expect(a.toasts).toEqual([]);
  a.dispose();
});

test('cleaning off failed or skipped types the words as heard', async () => {
  // off: no harness asked
  const off = androidBox({ [VOICE_CLEAN_KEY]: 'off' }, async () => 'never', '', 0);
  await ready(off);
  off.voice()?.act.onClick?.();
  await until(() => off.calls.includes('start'));
  off.w.fire({ state: 'final', text: 'so um hello' });
  off.w.fire({ state: 'end' });
  await until(() => off.box.text !== '');
  expect(off.box.text).toBe('so um hello');
  expect(off.asked).toEqual([]);
  expect(off.voice()?.raw).toBeUndefined();
  off.dispose();

  // the harness fails: as heard, and a quiet word why
  const bad = androidBox({ [VOICE_CLEAN_KEY]: 'claude:sonnet' }, async () => Promise.reject(new Error('signed out')), 'x', 1);
  await ready(bad);
  bad.voice()?.act.onClick?.();
  await until(() => bad.calls.includes('start'));
  bad.w.fire({ state: 'final', text: 'hello there' });
  bad.w.fire({ state: 'end' });
  await until(() => bad.box.text !== 'x');
  expect(bad.box.text).toBe('x hello there');
  expect(bad.asked.map((q) => q.id), 'a picked harness needs no list').toEqual(['runtime.quick']);
  expect(bad.toasts).toEqual(['shell.mic.cleanFailed(signed out)']);
  bad.dispose();

  // a press on the spinner: as heard at once; the answer that comes later changes nothing
  let answer = (_: string): void => {};
  const slow = androidBox({}, () => new Promise<string>((r) => (answer = r)), '', 0);
  await ready(slow);
  slow.voice()?.act.onClick?.();
  await until(() => slow.calls.includes('start'));
  slow.w.fire({ state: 'final', text: 'um ship it' });
  slow.w.fire({ state: 'end' });
  await until(() => slow.voice()?.note === 'shell.mic.cleaning(Haiku)');
  expect(slow.voice()?.phase).toBe('cleaning');
  slow.voice()?.act.onClick?.();
  expect(slow.box.text).toBe('um ship it');
  expect(slow.voice()?.phase).toBe('idle');
  answer('Ship it.');
  await new Promise((r) => setTimeout(r, 0));
  expect(slow.box.text).toBe('um ship it');
  slow.dispose();

  // nothing heard: nothing typed, nothing asked; the recognizer's own words for why
  const quiet = androidBox({}, async () => 'never', 'a', 1);
  await ready(quiet);
  quiet.voice()?.act.onClick?.();
  await until(() => quiet.calls.includes('start'));
  quiet.w.fire({ state: 'error', error: 'blocked' });
  await until(() => quiet.voice()?.phase === 'idle');
  expect(quiet.box.text).toBe('a');
  expect(quiet.asked).toEqual([]);
  expect(quiet.toasts).toEqual(['bad:shell.mic.blocked']);
  quiet.voice()?.act.onClick?.();
  expect(quiet.voice()?.phase, 'a press after a failure listens again').toBe('listening');
  quiet.dispose();
});

test('a browser shows the mic only with a recognizer and Voice on', async () => {
  const rec = { start: () => () => {} };
  const show = async (platform: Platform, settings: Record<string, unknown>): Promise<boolean> => {
    let dispose = (): void => {};
    const v = createRoot((d) => ((dispose = d), useMic(fakeShell(platform, settings, async () => '').shell, { text: () => '', set: () => {}, el: () => undefined, peer: () => 'local', part: 'launcher' })));
    v();
    await new Promise((r) => setTimeout(r, 50));
    const shown = v() !== undefined;
    dispose();
    return shown;
  };
  expect(await show(nullPlatform(), { [VOICE_KEY]: true }), 'no recognizer (Firefox)').toBe(false);
  expect(await show(nullPlatform({ dictation: rec }), {}), 'off by default').toBe(false);
  expect(await show(nullPlatform({ dictation: rec }), { [VOICE_KEY]: true })).toBe(true);
  expect(await show(nullPlatform({ dictation: { ...rec, native: true } }), {}), 'the Android app always (v1)').toBe(true);
  // the Android WebView's own Web Speech API answers nothing: the app's recognizer or none
  const w = { ...fakeWindow({}), webkitSpeechRecognition: class {} as never };
  expect(androidPlatform(w).dictation).toBeUndefined();
});

test('the cleaner and its answer', () => {
  const offers: AgentOffer[] = [
    { id: 'gemini', name: 'Gemini', available: true, signedIn: false, models: [{ id: 'flash', label: 'Flash', hint: 'Fastest' }] as AgentOffer['models'], efforts: [] },
    { id: 'codex', name: 'Codex', available: true, signedIn: true, models: [{ id: '', label: 'Default' }] as AgentOffer['models'], efforts: [] },
  ];
  expect(cleanerOf('', offers), 'signed out is skipped; no fastest model is its default').toEqual({ agent: 'codex', model: '', by: 'Codex' });
  expect(cleanerOf('', [])).toBeUndefined();
  expect(cleanerOf('gemini:flash', offers)).toEqual({ agent: 'gemini', model: 'flash', by: 'Flash' });
  expect(cleanerOf('claude', [])).toEqual({ agent: 'claude', model: '', by: 'claude' });
  expect(cleanedOf('  "Ship it."  ', 'um ship it')).toBe('Ship it.');
  expect(cleanedOf('', 'ship it')).toBeUndefined();
  expect(cleanedOf('Sure! Here is a long plan for shipping it with many steps and more words than said.', 'ship it'), 'an answer, not the words').toBeUndefined();
  expect(cleanPrompt('x', 'a'.repeat(3000))).toContain(`<context>${'a'.repeat(1500)}</context>`);
});

test('the Web Speech recognizer hears continuously and ends with the words', async () => {
  expect(speechError('aborted')).toBeUndefined();
  expect(speechError('not-allowed')).toBe('denied');
  expect(speechError('no-speech')).toBe('silence');
  expect(speechError('whatever')).toBe('failed');
  expect(heardOf([[{ transcript: 'fix the ' }], [{ transcript: ' login  page' }]])).toBe('fix the login page');
  expect(webDictation(fakeWindow(undefined))).toBeUndefined();

  let rec: SpeechRec | undefined;
  class Rec implements SpeechRec {
    continuous = false;
    interimResults = false;
    lang = '';
    onstart: SpeechRec['onstart'] = null;
    onresult: SpeechRec['onresult'] = null;
    onerror: SpeechRec['onerror'] = null;
    onend: SpeechRec['onend'] = null;
    constructor() {
      rec = this;
    }
    start(): void {
      this.onstart?.();
    }
    stop(): void {
      this.onend?.();
    }
  }
  const w = { ...fakeWindow(undefined), webkitSpeechRecognition: Rec };
  const seen: DictationEvent[] = [];
  const stop = webListen(w, Rec, (e) => seen.push(e));
  expect(rec?.continuous && rec.interimResults && rec.lang).toBe('en-US');
  rec?.onresult?.({ results: [[{ transcript: 'ship' }]] });
  rec?.onresult?.({ results: [[{ transcript: 'ship' }], [{ transcript: ' it' }]] });
  // no mic stream here (the desktop app's WebKit has no mediaDevices): the wave follows the words as they land
  await until(() => seen.some((e) => e.state === 'level'));
  const lv = seen.filter((e): e is Extract<DictationEvent, { state: 'level' }> => e.state === 'level');
  expect(lv[0]?.level).toBeGreaterThan(0.3);
  seen.splice(0, seen.length, ...seen.filter((e) => e.state !== 'level'));
  stop();
  stop(); // twice: once
  const ticks = seen.length;
  await new Promise((r) => setTimeout(r, 80));
  expect(seen.length, 'no level after the stop').toBe(ticks);
  expect(seen).toEqual([{ state: 'listening' }, { state: 'partial', text: 'ship' }, { state: 'partial', text: 'ship it' }, { state: 'final', text: 'ship it' }, { state: 'end' }]);
  // silence after words keeps them; refused says so
  const seen2: DictationEvent[] = [];
  webListen(w, Rec, (e) => e.state !== 'level' && seen2.push(e));
  rec?.onerror?.({ error: 'not-allowed' });
  rec?.onend?.();
  expect(seen2.slice(1)).toEqual([{ state: 'error', error: 'denied' }, { state: 'end' }]);
  // the lazy start: a stop before the engine arrived stops it as it starts, and it still ends (no words)
  const d = webDictation(w);
  const seen3: DictationEvent[] = [];
  d?.start((e) => e.state !== 'level' && seen3.push(e))();
  await until(() => seen3.some((e) => e.state === 'end'));
  expect(seen3.at(-1)).toEqual({ state: 'end' });
  expect(seen3.filter((e) => (e.state === 'partial' || e.state === 'final') && e.text !== '')).toEqual([]);
});
