// Home as v1 shows it (web/js/features/split.js renderHome, launcher.js, tips.js): the greeting, the
// prompt box, what needs you (up to five), the tips. Every control answers at once
// (design/feedback.md): a pick changes its label, a toggle flips, a menu opens, and sending shows the
// new task's row and page straight away (Starting…), the box cleared; a refusal puts the text back
// and the client toasts why.

import { afterNextPaint } from './task-paint.ts';
import { useProjects } from './projects.ts';
import { usePromptMenu } from './prompt-menu-lazy.ts';
import { useAttachments } from './attach.ts';
import { attachAct } from './capture.ts';
import { useMic } from './dictate.ts';
import { INSTALLABLE, useSetup } from './setup.ts';
import { useRecipes } from './recipes.ts';
import type { PickOptions } from '../platform/types.ts';
import { Show, createComputed, createEffect, createMemo, createResource, createSignal, getOwner, lazy, on, onCleanup, runWithOwner, untrack, type JSX } from 'solid-js';
import { githubTip, tools as githubTools } from './github-tip.ts';
import { TIPS_SHOWN, tipOrder as tipsFor, tipPage } from './home-tips.ts';
import { computed, entityKey, newRowId, ownerOf, type EntityKey, type Json, type PeerId } from '@wisp/client';
import { Callout, KeysHint, Launcher, NextList, Reserved, SplitHome, Tips, lazyPart, lazyView, useDerived, useSignal, warm as warmPart, type Act, type LauncherProps, type LauncherTool, type PlainTip, type SetupTip } from '@wisp/ui';
import { useShell } from '../context.tsx';
import type { LaunchTargetDef, PaletteItem, RunFor, SendHold } from '../contract.ts';
import { aheadLabel, startsAt, waitable, whenTip } from './hold.ts';
import { Slot, useExtensions, usePluginClient } from '../slot.tsx';
import { useNow } from '../clock.ts';
import { SESSION, type SessionRow } from '../rows.ts';
import { prWhyOf } from './pr-why.ts';
import { TASK_ORDER, homeNeeds, longTime, shortAgo, statusOf, sessionKey, taskProjects } from './rows-view.ts';
import { autoBlocked, autoPreview, autoRules, create, setSetting, trial, type Attachment } from './commands.ts';
import { newRun, runWords, sameSetup, settingModel, trialVary, variantWords, type Variant } from './trial.ts';
import { modelWord, useHarnessRows, useSignedOut, type Runner, useDefaultWords } from './runner.ts';
import { usePlanRing } from './plan-ring.ts';
import { AUTO_SETTING, FACTORY, LAUNCH_SETTING, autoEnabled, readLaunch, startRunner, withPick, withWhere, type LaunchPick } from './launch-pick.ts';
import { goalGate, goalOf, goalSent, goalWire, isBareGoal, typedInFull, type DeclaredGoal, type HomeGoal } from './goal-gate.ts';
import { useGoalKit } from './goal-kit.ts';
import { isFeedback } from './feedback.ts';
import { autoPick, neverRule, runnerParts, runnerPick, overrideOf, PREVIEW_DEBOUNCE, type AutoPreview } from './auto.ts';
// what will Auto run (v1 openPop): its own chunk, drawn only when Auto's pick is pressed
const HomeAutoPop = lazy(() => import('./home-auto-pop.tsx'));
import { defaultHarness, harnessOf } from './harness.ts';
import { MAX_RUNNERS, newGroup, nextRun } from './runs-small.ts';
import { barMode, firstRunTools, launcherFull, type BarMode } from './first-run.ts';
import { sandboxPeers, targetValue, whereItems } from './where.ts';
import { placeOn, stillAt } from './run-on.ts';
import { dirsOf, isOn, launchOf, launchProject, parsePick, pickLabel, pickedProjects, placePick, placeValue, readPlace } from './project-pick.ts';
import { openPlaces, releasePlaces, type PlaceTarget } from './project-switch.ts';
import { projectMenu } from './project-menu.ts';
import { hereName, openRunOn, releaseRunOn, type RunOnTarget } from './runon-switch.ts';
import { ALL_COMPUTERS } from './computer-filter.ts';
import { COMPUTERS_VIEW } from './destinations.ts';
import { promptKeys, remember, sentStore } from './prompt-keys.ts';
import { runForText, shownRun, type PickedRun } from './run-for.ts';
import { displayCombo } from '../keys.ts';
import { draftValue, launcherDraft, withShareLink } from './drafts.ts';
import { homePlaceholderKey } from './reply-hint.ts';
import type { SendShortcut } from '@wisp/ui';

const sendShortcutOf = (v: unknown): SendShortcut => (v === 'mod-enter-multiline' || v === 'mod-enter' ? v : 'enter');
import { MODES, MODE_ICON, agentName, modeMenu, whenAt, whenMenu, type Mode, type When } from './pickers.ts';
import { newRecipeIntent } from './recipe-new.ts';
import { foldTail } from './phone-bar.ts';
import { plusTool } from './composer-plus.ts';
import type { FormulaPick } from './formula-pick.ts';
import { barArgs, fileRunner } from './file-runner.ts';
import { TEAMS_SETTING, presetsOf, teamFromSetting, teamSize, teamToSend, type Delegate } from './team.ts';
import type { DelegatePlace } from './DelegatePanel.tsx';
import '../i18n/home.ts';

// Delegate's panel: its own chunk, loaded when it first opens (ADR-0011)
const DelegatePanel = lazy(() => import('./DelegatePanel.tsx'));

// the harness picker opens on a press: it loads apart from the first page (ADR-0011, ADR-0067), as Home first draws,
// with the controls once the page is idle (preloadControls) and on the pill's first hover or focus, so the first press
// finds it there and it shows within the frame
const pickerPart = lazyPart(() => import('./RunnerPicker.tsx'));
// Run on's places inside a plugin's place (wisp.sandbox's destinations): after the first screen, as their choices are
const choicesPart = lazyPart(() => import('./where-choices.ts'));
// New task's bar in the phone apps (ADR-0065 step 13): in the phone heads' chunk, so the browser never downloads it
const PhoneCompose = lazy(() => import('./PhoneHead.tsx').then((m) => ({ default: m.PhoneCompose })));
const RunnerPicker = lazyView(pickerPart, (m) => m.RunnerPicker);
const warmPicker = warmPart(pickerPart);

interface SettingRow {
  readonly key: string;
  readonly value: unknown;
}

/** A compare run's button on New task (the `i`th), for its picker to anchor on; undefined when there's none. */
export const compareButton = (i: number | undefined): Element | undefined =>
  i === undefined ? undefined : document.querySelectorAll('[data-part="launcher.compare.runner"]')[i];

/** New task's Worktree / In place default (wisp.worktrees declares it). */
const WORKTREE_KEY = 'worktrees.worktree';

export function HomeView(props: { readonly onBack?: () => void }): JSX.Element {
  const shell = useShell();
  // the harness picker's code: fetched once the first screen is drawn (ADR-0105), so the first press finds it
  shell.afterFirstScreen?.(() => void Promise.all([pickerPart.load(), choicesPart.load()]).catch(() => undefined));
  // the phone apps (Android, iPhone): New task's own bar; set once, as the platform never changes
  const phone = shell.platform.phone;
  // the phone apps' New task sheet / page holds the prompt box alone (r291): no greeting (its bar says New task), no
  // Needs you, cards, tips, keys or feedback line under it; the browser at a phone's width keeps v1's whole Home
  const sheet = (): boolean => phone && props.onBack !== undefined;
  // the phone's setup sheet (the agent, the project, where it runs, Delegate), opened from New task's title
  const [setupOpen, setSetupOpen] = createSignal(false);
  const t = shell.t;
  const home = usePluginClient('shell').home;
  // gh signed in or not, as Settings → Agents' GitHub row says it: the Sign in to GitHub tip waits for the answer
  const [ghTools] = createResource(() => shell.client.commands.run(githubTools, { peer: home }).catch(() => null));
  // Run on (v1 launch.where): this computer, or another one you added (machines); only one at a time (F-comp-10)
  const peerIds = useSignal(shell.client.peers.list());
  // the pick is kept in `runtime.launch` (its `where`), so the next New task starts on the same computer; until it
  // loads, or once that computer is gone, it's this one (target())
  const [ownRunOn, setOwnRunOn] = createSignal<string>();
  // a phone showing one computer's tasks starts the new one there (owner 2026-12-03: the computer you look at is the one
  // you work on); All computers keeps the kept pick
  const filtered = useSignal(shell.computerFilter?.value ?? (() => ALL_COMPUTERS));
  const narrowed = (): string | undefined => (phone && filtered() !== ALL_COMPUTERS ? filtered() : undefined);
  const runOn = (): string => ownRunOn() ?? narrowed() ?? kept().where ?? home;
  const setRunOn = (v: string): void => {
    setOwnRunOn(v);
    // a place picked with a draft typed gets ready at once (ADR-0202)
    warmPlace();
    void shell.client.commands.run(setSetting, { peer: home, key: LAUNCH_SETTING, value: withWhere(kept(), v) as unknown as Json }).catch(() => undefined);
  };
  const target = (): PeerId => (peerIds().includes(runOn() as PeerId) ? runOn() : home) as PeerId;
  // a sandbox is the task's that made it, never a computer to run on (where.ts); plugins' places come after (TRY-19)
  const keptMachines = useSignal(shell.client.entities.list<{ id: unknown; body?: { data?: unknown } }>('machines_peer'));
  const runOnPeers = (): readonly string[] => {
    const boxes = sandboxPeers(keptMachines());
    return peerIds().filter((p) => !boxes.has(p));
  };
  const launchTargets = useSignal(shell.launchTargets());
  const targets = (): readonly LaunchTargetDef[] => launchTargets().filter((d) => d.offered?.(shell.client.plugin('shell')) ?? true);
  const placeOf = (): LaunchTargetDef | undefined => targets().find((d) => targetValue(d.id) === runOn());
  // the places inside a plugin's place (wisp.sandbox's destinations, ADR-0192): listed under it; a pick picks both
  const choiceSets = () => choicesPart.ready()?.choiceSets(targets(), shell.client.plugin('shell')) ?? [];
  const pickWhere = (v: string): void => {
    const m = choicesPart.ready();
    if (m) m.pickWhere(targets(), v, setRunOn);
    else setRunOn(v);
  };
  const sessions = useSignal(shell.client.entities.list<SessionRow>(SESSION));
  const { list: projects } = useProjects(shell, usePluginClient('shell').home);
  // this computer's settings, each read by its key under `home`: on the phone every computer's `setting` rows share one
  // store, and the first row with the key (another computer's) put New task's kept harness back on each open
  const keys = [LAUNCH_SETTING, AUTO_SETTING, TASK_ORDER, 'runtime.subagentModel', 'runtime.subagents', TEAMS_SETTING, WORKTREE_KEY, 'settings.sendShortcut'];
  const settingRows = new Map(keys.map((k) => [k, useSignal(shell.client.entities.row<SettingRow>('setting', entityKey(home as PeerId, k)))] as const));
  const setting = (key: string): unknown => settingRows.get(key)?.()?.value;
  // New task's kept pick (`runtime.launch`), before anything reads it: runOn() is read as soon as the ring and the
  // default model's name are made, below
  const kept = (): LaunchPick => readLaunch(setting(LAUNCH_SETTING));
  const now = useNow(shell.client);
  const harnesses = useSignal(shell.harnesses());
  // what a harness's Default runs, by name, when its config says (UX 2026-11-18 #9: "Claude Code · Opus")
  // in the picked project: what it pins, else this computer's (owner's delegate 2026-11-18)
  const defaultName = useDefaultWords(shell.client, () => target(), () => project()?.path);
  /** what Auto runs today: the default harness (wisp's router picks per task once it's there) */
  const auto = (): string => defaultHarness(harnesses()) ?? '';
  // New task's text is a draft (kind 5): kept across reloads and updates (v1 F-task-32), under `<home>:launcher` → text,
  // where wisp.stuff's share-in puts what was shared to wisp
  const [draftKey, draftField] = launcherDraft(home);
  const draft = useSignal(shell.client.drafts.get<string>(draftKey, draftField));
  const text = (): string => draft() ?? '';
  const setText = (v: string): void => shell.client.drafts.set(draftKey, draftField, draftValue(v));
  // a share link the page was opened with (the Grid's share page: docs/ux/2026-11-18-grid.md #8): into the box as text,
  // once; the person presses Send, nothing is sent for them
  {
    const link = shell.client.nav.takeShare?.();
    if (link) setText(withShareLink(untrack(draft) ?? '', link));
  }
  const [mode, setMode] = createSignal<Mode>('auto');
  // the first frame starts on what's kept already, never on Auto while it's off (owner #36, #37)
  const first = untrack(() =>
    startRunner(
      readLaunch(setting(LAUNCH_SETTING)),
      harnesses().map((h) => h.id),
      autoEnabled(setting(AUTO_SETTING)),
    ),
  );
  const [ownAgent, setAgent] = createSignal(first.agent);
  // the model and thinking level picked for the harness (Default: '')
  const [ownModel, setModel] = createSignal(first.model);
  // the model's name for the pill (v1 .rb-m shows the label, never the id)
  const [ownModelLabel, setModelLabel] = createSignal(first.modelLabel);
  const [ownEffort, setEffort] = createSignal(first.effort);
  // `@Ada …`: the text is for Ada's own run (a plugin's runFor, v1 crewRun), which the pill shows and the send takes;
  // a pick while she's addressed is for that job only (jobPick), never kept as New task's
  const [jobPick, setJobPick] = createSignal<PickedRun>();
  // set once the menu (which encodes the text's mentions) is made, below
  const [addressed, setAddressed] = createSignal<RunFor | undefined>(undefined, {
    equals: (a, b) => a?.key === b?.key && a?.agent === b?.agent && a?.model === b?.model && a?.effort === b?.effort,
  });
  const forRun = (): PickedRun | undefined => shownRun(addressed(), jobPick());
  const agent = (): string => forRun()?.agent ?? ownAgent();
  const model = (): string => (forRun() ? (forRun()?.model ?? '') : ownModel());
  const modelLabel = (): string => (forRun() ? (forRun()?.modelLabel ?? '') : ownModelLabel());
  const effort = (): string => (forRun() ? (forRun()?.effort ?? '') : ownEffort());
  // the account picked for the harness ('' : Auto, your saved one) and its name for the bar (F-acct-3)
  const [account, setAccount] = createSignal<{ id: string; label: string } | undefined>();
  // UX 2026-11-18 #8: the picked harness's usage ring on its chip (where Home's usage bar was; plan-ring.ts)
  const ring = usePlanRing(shell, { peer: () => target(), agent, account: () => account()?.id ?? '' });
  // Auto's one switch (`runtime.auto`, default off: owner #37) and New task's kept pick (`runtime.launch`, owner #36:
  // the pick was a plain signal, so a page change or a reload put it back on Auto)
  const autoOn = (): boolean => autoEnabled(setting(AUTO_SETTING));
  const harnessRows = useHarnessRows(shell.client.entities, () => home);
  const signedOut = useSignedOut(shell.client, () => home, harnessRows);
  // the picked harness, on this computer, known signed out: its sign-in shows under the composer before the first
  // task, not as that task's failure (grid first run, 2026-12-01: a fresh box picks Claude Code, signed out)
  const signedOutHere = (): string => {
    const a = agent();
    if (!a || a === 'auto' || target() !== home) return '';
    const r = harnessRows().find((x) => x.id === a);
    return r && r.state === 'installed' && signedOut().has(a) ? a : '';
  };
  const readyIds = (): string[] => {
    // a signed-out harness last: with nothing kept, New task starts on one that can run (a fresh grid box: opencode,
    // not a signed-out Claude Code; 2026-12-01). Picking a signed-out one still shows its sign-in.
    const found = harnessRows()
      .filter((r) => r.state === 'installed')
      .sort((a, b) => Number(signedOut().has(a.id)) - Number(signedOut().has(b.id)) || a.ord - b.ord)
      .map((r) => r.id);
    return found.length ? found : harnesses().map((h) => h.id);
  };
  // until you pick, New task follows what's kept (it lands after the first frame, as do the harnesses)
  let runnerTouched = false;
  // the harness's own mode (Settings → Agents, `runtime.launch` modes) until you pick one here
  let modeTouched = false;
  const harnessMode = (a: string): void => {
    const m = kept().modes?.[a];
    if (!modeTouched && m && (MODES as readonly string[]).includes(m)) setMode(m as Mode);
  };
  createEffect(() => {
    const r = startRunner(kept(), readyIds(), autoOn());
    if (runnerTouched) return;
    setAgent(r.agent);
    setModel(r.model);
    setModelLabel(r.modelLabel);
    setEffort(r.effort);
    harnessMode(r.agent);
  });
  const keepPick = (a: string, m: string, label: string, e: string): void => {
    runnerTouched = true;
    void shell.client.commands.run(setSetting, { peer: home, key: LAUNCH_SETTING, value: withPick(kept(), a, m, label, e) as unknown as Json }).catch(() => undefined);
  };
  const pickAgent = (a: string): void => {
    // the harness's own model and level, as it was last picked (v1 savedModel / savedEffort)
    const r = startRunner({ ...kept(), agent: a }, [a], false);
    setAgent(a);
    setModel(r.model);
    setModelLabel(r.modelLabel);
    setEffort(r.effort);
    setAccount(undefined);
    harnessMode(a);
    keepPick(a, r.model, r.modelLabel, r.effort);
  };
  const [picker, setPicker] = createSignal(false);
  // the pill says it's open in the press's own frame; the card mounts the frame after (audit H tasks NEW #3: the press
  // built the whole picker first, 102–130 ms to anything visible in WebKit). Closing is at once.
  const [pickerShown, setPickerShown] = createSignal(false);
  createEffect(
    on(picker, (o) => {
      if (!o || typeof requestAnimationFrame !== 'function') return void setPickerShown(o);
      const frame = requestAnimationFrame(() => setPickerShown(true));
      onCleanup(() => cancelAnimationFrame(frame));
    }),
  );
  // What Auto will run (v1 auto-preview.js openPop): from the Auto pick while Auto picks
  const [autoPop, setAutoPop] = createSignal(false);
  // v1 modelLabel: the model alone (what a Never rule acts on), or "<harness>'s default model"
  const neverModel = (pk: { agent: string; model: string; label: string }): string =>
    pk.model ? (pk.label.split(' · ')[1] ?? pk.model) : t('shell.auto.defaultModel', { name: agentName(t, harnesses(), pk.agent) });
  const typeWord = (type: string): string => (type === 'ui' ? 'UI' : type);
  // Never pick this model for this kind of task: said at once with Undo, the toast says why if the peer refuses
  // The toast shows on the press, before the list is read (it used to wait for the read). A failed read writes nothing:
  // `[rule]` alone would replace every rule already on the list.
  const never = (pk: { agent: string; model: string; label: string }, type: string): void => {
    const rule = neverRule(pk, type);
    const set = (list: readonly string[]): Promise<unknown> => shell.client.commands.run(autoBlocked, { peer: home, blocked: list }).then(() => ask(text()));
    // the list as it was before this press (undefined: unread, nothing written), once added to
    const before = shell.client.commands.run(autoRules, { peer: home }).then(
      async (v) => {
        const now = v.settings?.blocked ?? [];
        if (!now.includes(rule)) await set([...now, rule]).catch(() => undefined);
        return now;
      },
      () => {
        shell.toast.error(t('shell.auto.neverFailed'));
        return undefined;
      },
    );
    shell.toast.show(t('shell.auto.wont', { model: neverModel(pk), kind: typeWord(type) }), {
      action: { label: t('shell.auto.undo'), onClick: () => void before.then((now) => (now && !now.includes(rule) ? set(now) : undefined)).catch(() => undefined) },
    });
  };
  // Until your first task the box is the prompt, how it runs and Send; the rest waits behind More options (v1
  // launcher.js firstRun). Once opened, or once there's a task of yours, it stays full (kept in this browser).
  const fullStore = launcherFull(shell.client);
  const full = useSignal(fullStore.value);
  const [ready, setReady] = createSignal(false);
  void fullStore.ready.then(() => setReady(true));
  // a task of yours on this computer (v1 counted its own server's list, the one the first run waits for): another
  // computer's tasks, synced later, would flip the bar when they land
  const sessionKeys = useSignal(shell.client.entities.keys(SESSION));
  const mine = createMemo(() => (sessions(), sessionKeys().some((k) => ownerOf(k) === home && shell.client.entities.peek<SessionRow>(SESSION, k)?.agent !== 'wisp')));
  createEffect(() => {
    if (mine() && full() !== true) fullStore.set(true);
  });
  // the task list in whole: an empty one is then really empty, not still coming
  const loaded = useSignal(shell.client.entities.loaded(home, 'list'));
  const barNow = createMemo<BarMode>((drawn) => barMode(drawn, { full: full() === true, mine: mine(), ready: ready(), loaded: loaded() }), 'full');
  const firstRun = (): boolean => barNow() === 'first';
  const openFull = (): void => {
    fullStore.set(true);
    input?.focus();
  };
  // vs (v1 launcher.js compare): the same task on more harnesses, side by side; picks here don't touch the defaults
  // each its own harness, model, thinking and account, picked in the same harness picker as the lead (v1 runnerPicker)
  const [runs, setRuns] = createSignal<readonly Runner[]>([]);
  // the run whose harness picker is open (its place in runs), if any
  const [cmpPicker, setCmpPicker] = createSignal<number | undefined>();
  // Try it two ways (v1 #650, #771): the one run added with + on the lead's harness may change one setting
  const [vary, setVary] = createSignal<Variant | undefined>();
  const subSetting = (): string => settingModel(setting('runtime.subagentModel'));
  /** What's different: only for a lone copy of the lead (its harness, model and thinking: one setting changes) on a
   * harness that runs variants */
  const varies = (r: Runner, i: number): readonly string[] =>
    // each run needs a worktree of its own: no project, no trial (the launch would be a plain compare)
    i === 0 && runs().length === 1 && sameSetup(r, { agent: agent(), model: model(), effort: effort() }) && project() ? (harnesses().find((h) => h.id === r.agent)?.variants ?? []) : [];
  const [team, setTeam] = createSignal<readonly Delegate[]>([]);
  // the team new tasks start with (Settings, `runtime.subagents`): pre-filled until you pick your own
  let teamTouched = false;
  const subagents = (): unknown => setting('runtime.subagents');
  createEffect(() => {
    const pre = teamFromSetting(subagents());
    if (!teamTouched) setTeam(pre);
  });
  // the preset the team came from (v1 teamPreset): its name is the button's
  const [preset, setPreset] = createSignal('');
  const presetName = (): string | undefined => (preset() ? presetsOf(setting(TEAMS_SETTING)).find((p) => p.id === preset())?.name : undefined);
  const pickTeam = (next: readonly Delegate[]): void => {
    teamTouched = true;
    setTeam(next);
  };
  // Goal: off for every new prompt, Done when's text a draft (v1 launcherGoal: `home-goal`, kept over a reload)
  const [goalOn, setGoalOn] = createSignal(false);
  const goalDraft = useSignal(shell.client.drafts.get<string>(draftKey, 'goal'));
  const homeGoal = (): HomeGoal => ({ on: goalOn(), text: goalDraft() ?? '' });
  const putGoal = (g: HomeGoal): void => {
    setGoalOn(g.on);
    shell.client.drafts.set(draftKey, 'goal', draftValue(g.text));
  };
  const goal = (): string | undefined => goalOf(homeGoal());
  // a goal declared by name (`goals:`, ADR-0110), picked from Goal…: sent by name while Done when still reads its text
  const [picked, setPicked] = createSignal<DeclaredGoal>();
  const sentGoal = (g: string): string | { readonly name: string } => goalWire(g, picked()) ?? g;
  // a goal another peer declared is no goal here: a new place forgets the pick (Done when keeps its words)
  createEffect(on(target, () => (setPicked(undefined), goals.reset(), goals.warm()), { defer: true }));
  // Ask near the limit (ADR-0177): the checks asked as New task opens and its harness or computer changes, so Send
  // answers from what's known in its first frame. Warmed after the first screen: the checks' code (the budget plugin's
  // hold and plan parts) isn't the first screen's, and a Send before then asks them itself
  createEffect(() => {
    const a = agent() === 'auto' ? '' : agent();
    const ask = { peer: target(), agent: a, ...(account()?.id && { account: account()?.id ?? '' }) };
    const warm = (): void => shell.sendHolds?.warm?.(ask);
    if (a) untrack(() => (shell.afterFirstScreen ? shell.afterFirstScreen(warm) : warm()));
  });
  const setGoal = (v: string | undefined): void => {
    if (v === undefined) setGoalOn(false);
    else putGoal({ on: true, text: v });
  };
  const [when, setWhen] = createSignal<When | undefined>(undefined);
  // files with the new task: picked, pasted or dropped, each uploading at once to this computer
  // up to the computer it runs on: an attachment is an upload id only that computer knows
  const att = useAttachments(shell, () => target());
  const files = att.files;
  const [picking, setPicking] = createSignal(false);
  // `+` → Formula or task file…: what the picked file adds to the task, until its chip's ✕ (./formula-pick.ts)
  const [formula, setFormula] = createSignal<FormulaPick>();
  const [tipAt, setTipAt] = createSignal(0);
  // each visit to Home draws its own order of tips
  const tipSeed = Math.floor(Math.random() * 2 ** 32);
  // what Auto would run for the prompt (v1 auto-preview.js): asked after a pause in typing, the newest answer wins;
  // kept when you then pick your own harness, so the task tells Auto what it had shown (autoOverride)
  const [preview, setPreview] = createSignal<AutoPreview | undefined>(undefined);
  let asked = 0;
  const scope = shell.client.scope.child('home');
  onCleanup(() => scope.dispose());
  let cancel: (() => void) | undefined;
  const ask = (v: string, now = false): void => {
    cancel?.();
    if (agent() !== 'auto') return;
    const n = ++asked;
    const go = (): void =>
      void shell.client.commands
        .run(autoPreview, {
          peer: home,
          prompt: v.trim(), // empty too: v1 shows Auto's pick before you type
          ...(files().length > 0 && { attachments: files().length }),
          // Auto's goal (balanced, cheap, best), not Done when's condition: the router reads it as the goal it picks for
          ...(agent() === 'auto' && model() ? { goal: model() } : {}),
          ...(team().length > 0 && { team: true }),
        })
        .then((p) => n === asked && setPreview(p))
        .catch(() => undefined);
    // typing waits for a pause; the first ask goes at once (once setup is done: what it reads is declared below)
    if (now) {
      cancel = undefined;
      queueMicrotask(() => n === asked && go());
    } else cancel = scope.timeout(PREVIEW_DEBOUNCE, go);
  };
  ask('', true); // v1 refresh({ now: true }): Auto's pick shows from the start
  let input: HTMLTextAreaElement | undefined;
  onCleanup(shell.focusTargets.provide('launcher', () => input?.focus()));
  // a plugin may fill this prompt (Start from an issue): set it, the caret at its end; files shared to the phone app
  // come as its attachments
  const box = {
    text: () => text(),
    set: (v: string) => (setText(v), menu.typed(v)),
    focus: () => (input?.focus(), input?.setSelectionRange(input.value.length, input.value.length)),
    attach: (fs: readonly File[]) => att.add(fs),
  };
  if (shell.prompts) onCleanup(shell.prompts.provide('launcher', box));
  // v1 puts the caret in the prompt a beat after Home shows; never taken from what holds it already (a menu or a
  // dialog opened while Home was still loading kept its focus in v1, whose Home was there from the start)
  // in the frame after Home's first: focusing in the click's render forced a style and layout of the whole half-built
  // Home inside the click (perf r1 #10: New task 357 ms at 4×). What holds the focus by then keeps it
  const caret = (): void => {
    const at = document.activeElement;
    // the phone sheet opens to write in: the caret is in the prompt (the keyboard comes up), whatever was pressed
    if (sheet() || !at || at === document.body) input?.focus();
  };
  // the phone sheet focuses in the tap itself: a keyboard comes up only for a focus inside the tap's gesture. The phone
  // apps' Home in a landscape split (a rotation mounts it) never takes the caret: the keyboard would cover the screen
  // on every turn of the phone (IOS-22); a tap in the box focuses it
  if (sheet()) queueMicrotask(caret);
  else if (!phone) {
    if (typeof requestAnimationFrame === 'function') onCleanup(afterNextPaint(caret));
    else queueMicrotask(caret);
  }
  // what's under the prompt box (usage, Needs you, the cards, tips, keys) is built in the frame after Home's first, as the
  // task page's body is (task-paint.ts): New task pressed on an open task built all of Home in the press (perf r2 #7,
  // 149 ms at 4×). Their rooms are held (Reserved), so nothing under them moves as they come in
  const [rest, setRest] = createSignal(typeof requestAnimationFrame !== 'function');
  if (!rest()) onCleanup(afterNextPaint(() => setRest(true)));
  // several projects picked over the list (project-pick.ts): New task starts in the first, and also works in the others
  // (runtime.create `dirs`, F-comp-47) until you leave one out with its ×; + on any other chip (or ⌘-click) adds it
  const listFilter = useSignal(shell.projectFilter?.value ?? (() => 'all'));
  const listPick = createMemo(() => launchOf(parsePick(listFilter()), projects()));
  // the place picked in New task's own selector (`shell.home.place`): its ids, where it starts first, or 'none' for No
  // folder; '' follows the list's pick. Kept on this device, so going back to Home (or a reload) finds the project
  // you picked, not the list's first again (it was a plain signal, reset on every visit)
  const placeSaved = useSignal(() => String(shell.client.settings.get('shell.home.place')() ?? ''));
  const savePlace = (v: string): void => void shell.client.settings.set('shell.home.place', v).catch(() => undefined);
  const where = (): string | undefined => readPlace(placeSaved()).where;
  const ownAlso = (): readonly string[] | undefined => readPlace(placeSaved()).also;
  // the pick over the list changed: New task follows it again. Keyed on the setting itself, not on the projects it
  // resolves to, which change as the list loads on each visit (that would drop your own pick every time you come back)
  createEffect(on(() => parsePick(listFilter()).join(','), () => savePlace(''), { defer: true }));
  // the list holds every connected computer's projects (a cloud box's `app` at /home/wisp/…): the one on this computer
  // first when two share a name, and the default is one of this computer's, never a folder that isn't here
  const onHome = (p: { peer?: string } | undefined): boolean => isOn(p, home);
  const project = createMemo(() => (where() === 'none' ? undefined : launchProject(projects(), where() ?? listPick().start, home)));
  const also = createMemo(() => (project() ? (ownAlso() ?? listPick().also).filter((id) => id !== project()?.id) : []));
  // wisp.worktrees' `worktrees.worktree` ('on' | 'off'), the same switch as Settings → General (B54: New task read and
  // wrote `defaults.worktree`, which no plugin declares, so its toggle never stuck and Settings' did nothing)
  const worktree = createMemo(() => !['off', false].includes(setting(WORKTREE_KEY) as never));
  // the usage row's room from last time (Reserved): it loads after the first screen and must not move Needs you
  const usageExt = useExtensions('shell.home:usage');
  // none attached (wisp.budget off): no room held for it
  const usageH = (): number => (usageExt().length ? usageSaved() : 0);
  const usageSaved = useSignal(() => Number(shell.client.settings.get('shell.home.usageHeight')() ?? 0));
  // the cards under Needs you (wisp.budget's Spare allowance) load after the first screen too: their room from last time
  const cardsExt = useExtensions('shell.home:cards');
  const cardsSaved = useSignal(() => Number(shell.client.settings.get('shell.home.cardsHeight')() ?? 0));
  const cardsH = (): number => (cardsExt().length ? cardsSaved() : 0);
  // the list's own rules (saved for later, Scheduled, a subagent's run: not here), asking first, so Home agrees with it
  // and the list's project pick, so Home's count is the sidebar's
  const needs = createMemo(() => homeNeeds(sessions(), { ids: parsePick(listFilter()), projects: projects() }, setting(TASK_ORDER)));
  // the @ and / menus (plugins' prompt sources), New task's own
  // @ offers the Run on computer's tasks (its own mentions are the ones it reads: new1); the mentions are kept beside
  // the draft, so a reload still sends them (doc25a)
  const menu = usePromptMenu({ shell, where: 'home', draft: [draftKey, draftField], text, setText, input: () => input, id: 'launcher-suggest', project: () => project()?.path, peer: target });
  // useDerived: the sources and what runFor reads (the crew's rows) are alien signals a Solid computation wouldn't follow
  const runForNow = useDerived(() => runForText(shell.promptSources()(), menu.encode(text()), shell.client.plugin('shell')));
  createComputed(() => setAddressed(runForNow()));
  let goalInput: HTMLInputElement | undefined;
  const [promptFocused, setPromptFocused] = createSignal(false);
  // a phone or a touch-only screen has no shortcut to advertise (v1: MOBILE || (hover: none))
  const touchOnly = phone || (typeof matchMedia === 'function' && matchMedia('(hover: none)').matches);
  const promptHint = (): string => t(homePlaceholderKey({ touch: touchOnly, focused: promptFocused() }), { key: displayCombo('mod+l', shell.platform.apple).join('') });
  // the goal plugin's Judges at the end of Done when (v1 #judgesBtn): made once, the first time the line shows (made at
  // setup it loaded the Judges chain, popovers and pickers, ~45 KB br, on every first screen: perf r1 #1), then kept
  const owner = getOwner();
  let goalEndEl: JSX.Element | undefined;
  const goalEnd = (): JSX.Element => (goalEndEl ??= runWithOwner(owner, () => <Slot input="shell.home:goalLine" layout="contents" />));
  // ↑ brings back what you sent, Shift+Tab cycles the mode (v1 prompt-history.js, F-task-31, F-comp-4)
  const sent = sentStore(shell.client);
  const sentList = useSignal(sent.value);
  const onKey = promptKeys({ sent: () => sentList() as readonly string[], value: text, set: (v) => menu.typed(menu.restore(v)), mode: { get: mode, set: (m: Mode) => ((modeTouched = true), setMode(m)) } });
  // a command typed in full (`/goal`, `/feedback`): the menu's Enter sends it rather than picking what's there
  const suggest = createMemo(() => {
    const s = menu.suggest();
    return s && { ...s, onPick: (v: string) => (typedInFull(v, text()) ? (s.onClose(), send()) : s.onPick(v)) };
  });
  // ADR-0067: plugins' prompt sources may still be on their way (the page's first moments, or a load tried again):
  // a send waits for them once, then goes whatever they did
  let waited = false;
  // Ask near the limit (v1 hold.js, ADR-0091): asked before the send goes; `pass` lets the next send() through once
  // checked ('checked'), after Start anyway ('confirmed': confirmLimit), or to wait for the reset ('wait': at)
  const [hold, setHold] = createSignal<SendHold | undefined>(undefined);
  const [checking, setChecking] = createSignal(false);
  let pass: { readonly kind: 'checked' | 'confirmed' } | { readonly kind: 'wait'; readonly at: number } | undefined;
  const send = (): void => {
    const wait = waited ? undefined : shell.laterReady?.();
    if (wait) {
      return void wait.then(() => {
        waited = true;
        try {
          send();
        } finally {
          waited = false;
        }
      });
    }
    // /feedback … or /bug …: to the wisp team, never a task (v1 launcher.js)
    if (isFeedback(text())) {
      const typed = text();
      setText('');
      // sending it is its own chunk (feedback-send.ts)
      return void import('./feedback-send.ts').then((m) => m.feedbackCommand(shell, typed, { home, restore: () => text() === '' && setText(typed) })).catch(() => text() === '' && setText(typed));
    }
    // a bare /goal: Done when opens, to type it there (v1 box.goalOpen); `/goal <condition>` goes, the peer reads it
    if (isBareGoal(text())) {
      setText('');
      setGoalOn(true);
      queueMicrotask(() => goalInput?.focus());
      return;
    }
    const prompt = menu.encode(text().trim());
    if (prompt) sent.set((cur) => remember(cur as readonly string[], prompt));
    // Goal on and Done when empty: ask first, so a task meant to keep going doesn't start as a one-shot (v1 #769)
    const gate = goalGate(prompt, goal());
    if (gate === 'askGoal') {
      goalInput?.focus();
      shell.toast.show(t('shell.goal.empty'), { action: { label: t('shell.goal.sendWithout'), onClick: () => (setGoal(undefined), send()) } });
      return;
    }
    if (gate !== 'send') {
      if (gate === 'sayWhat') shell.toast.show(t('shell.goal.sayWhat'));
      input?.focus();
      return;
    }
    // asked before anything is taken (the goal, the menu, the box): a held send leaves New task as it was
    const through = pass;
    pass = undefined;
    setHold(undefined);
    const holds = shell.sendHolds;
    if (!through && holds && !when() && !prompt.startsWith('/')) {
      if (checking()) return;
      setChecking(true);
      // Auto: the harness its preview says it will run (the peer checks its own pick again)
      const lead = agent() === 'auto' ? (autoPick(preview())?.agent ?? '') : agent();
      const asks = [{ agent: lead, account: agent() === 'auto' ? undefined : account()?.id }, ...runs().map((r) => ({ agent: r.agent, account: r.account }))];
      void (async () => {
        for (const r of asks) {
          const h = await holds.check({ peer: target(), agent: r.agent, ...(r.account && { account: r.account }) });
          if (h) return h;
        }
        return undefined;
      })().then((h) => {
        setChecking(false);
        if (h) return void (setHold(h), input?.focus());
        pass = { kind: 'checked' };
        send();
      });
      return;
    }
    // a time picked (Start later, or Wait until the reset): only a prompt source plans it, and a plan carries no
    // files yet, so with files it's refused with New task as it was; starting now would ignore the time
    const w = when();
    const at = w ? whenAt(w, now()) : through?.kind === 'wait' ? through.at : undefined;
    if (at !== undefined && files().length > 0) {
      shell.toast.error(t('shell.when.noFiles'));
      return;
    }
    menu.reset();
    const p = project();
    const id = entityKey(target(), newRowId());
    const g = goal();
    // sent: Done when empties and Goal goes off for the next prompt; a refused launch puts both back
    const taken = goalSent(homeGoal());
    if (g !== undefined) putGoal(taken.next);
    // unless Done when was opened and typed in again meanwhile
    const goalBack = (): void => void (g !== undefined && !goalOn() && !goalDraft() && putGoal(taken.back));
    // a plugin's prompt source may take it (`/sandbox …`: a sandbox of its own), with what New task picked
    const launch = {
      // the project and its Worktree / In place pick go with it: Start later's plan starts as Send would (orch #13)
      ...(p && { cwd: p.path, projectId: p.id, worktree: worktree() }),
      agent: agent(),
      mode: mode(),
      // Auto's 'model' is its goal, the router's own: never sent as a model
      ...(agent() !== 'auto' && model() && { model: model() }),
      ...(effort() && { effort: effort() }),
      ...(g && { goal: sentGoal(g) }),
      ...(at !== undefined && { at }),
    };
    const pc = shell.client.plugin('shell');
    const place = placeOf();
    if (place) {
      // a plugin's place (a sandbox) takes the prompt with New task's picks; attached files stay for a computer
      if (files().length > 0) {
        shell.toast.error(t('shell.home.placeNoFiles', { place: place.label() }));
        return;
      }
      place.launch(prompt, { client: pc, launch });
      setText('');
      setWhen(undefined);
      return;
    }
    if (
      files().length === 0 &&
      shell
        .promptSources()()
        .some((s) => (s.where ?? ['home']).includes('home') && s.send?.(prompt, { client: pc, task: '', launch, say: (m) => shell.toast.show(m) }) === true)
    ) {
      setText('');
      setWhen(undefined);
      return;
    }
    // no source planned it (Start later's plugin off or still away): never started now in its place
    if (at !== undefined) {
      goalBack();
      shell.toast.error(t('shell.when.noLater'));
      return;
    }
    // the row and the page at once (optimistic), the box cleared; a refusal puts the text back. With files, the
    // task starts once they're up (usually already: they went when they were added)
    setText('');
    // Auto with a preview: the router picks on the peer (the same pick); the row shows it until the peer's arrives
    const ap = agent() === 'auto' ? autoPick(preview()) : undefined;
    const ov = overrideOf(preview(), { agent: agent(), model: model() });
    const runner = { agent: ap ? 'auto' : agent() === 'auto' ? auto() : agent(), ...(ap && { shows: ap.agent }), ...(ov && { autoOverride: ov }) };
    asked++;
    setPreview(undefined);
    // several runs: one group, so Compare runs shows them side by side (v1: one shared groupId)
    const extra = runs();
    const group = extra.length > 0 ? newGroup(crypto.getRandomValues(new Uint8Array(6))) : undefined;
    // the copy of the lead with one setting changed: one runtime.trial (both runs linked, a worktree each)
    const tried = p && runner.agent !== 'auto' && extra.length === 1 && varies(extra[0] as Runner, 0).length > 0 ? trialVary(agent(), extra.map((r) => r.agent), vary(), subSetting()) : undefined;
    setRuns([]);
    setCmpPicker(undefined);
    setVary(undefined);
    // the other folders it works in: on this computer only (another one has its own checkouts, placed per folder later)
    const dirs = target() === home && onHome(p) ? dirsOf(p, also(), projects().filter(onHome)) : [];
    // the folders it also worked in go with this task; where it starts stays for the next one
    savePlace(where() ?? '');
    // Try it two ways: one runtime.trial for both runs (linked, a worktree each), both rows at once
    // `open`: show the task once it's made (Send's own frame), or only offer it (it was set up elsewhere first, and you
    // moved on meanwhile: R1-01)
    const opened = (open: boolean): void => {
      if (open) return void shell.navigate({ t: 'openTask', id: id as EntityKey as never });
      shell.toast.success(t('shell.runOn.started', { where: shell.client.peers.name(target()) }), { action: { label: t('shell.runOn.open'), onClick: () => shell.navigate({ t: 'openTask', id: id as EntityKey as never }) } });
    };
    const yes = through?.kind === 'confirmed';
    // the peer knew better (a harness wisp picked, another computer's plan): refused before anything was made, so
    // back to Home with the row, the words back in the box (v1 launcher.js: the hold row once the prompt is back)
    const heldBack = (err: unknown): void => {
      const reason = (err as { reason?: string } | null)?.reason;
      const answer = shell.sendHolds?.answers(reason);
      if (!answer) return;
      shell.navigate({ t: 'home' });
      const fallback = { reason: reason ?? '', say: (err as Error).message };
      void answer({ peer: target(), agent: runner.agent, ...((a) => (a ? { account: a.id } : {}))(account()) }).then(
        (h) => setHold(h ?? fallback),
        () => setHold(fallback),
      );
    };
    const startTrial = (attachments: readonly Attachment[], cwd: string, open: boolean): boolean => {
      if (!tried || !p || !group) return false;
      shell.client.commands
        .run(trial, {
          peer: target(),
          ids: [id, entityKey(target(), newRowId())],
          group,
          vary: tried,
          task: {
            prompt,
            agent: agent(),
            mode: mode(),
            at: Date.now(),
            cwd,
            projectId: p.id,
            ...(p.color && { color: p.color }),
            ...(dirs.length > 0 && { dirs }),
            ...(g && { goal: sentGoal(g) }),
            ...(attachments.length > 0 && { attachments }),
            ...(model() && { model: model() }),
            ...(effort() && { effort: effort() }),
            ...((a) => (a ? { account: a.id } : {}))(account()),
            ...(team().length > 0 && { team: teamToSend(team()) }),
            ...(yes && { confirmLimit: true }),
          },
        })
        .catch((err: unknown) => (menu.restore(prompt), goalBack(), heldBack(err)));
      opened(open);
      return true;
    };
    const start = (attachments: readonly Attachment[], cwd: string, open = true): void => {
      if (startTrial(attachments, cwd, open)) return;
      shell.client.commands
        .run(create, {
          peer: target(),
          id,
          prompt,
          ...runner,
          ...(group && { group }),
          mode: mode(),
          at: Date.now(),
          ...(p && { cwd, projectId: p.id, color: p.color, worktree: worktree() }),
          ...(dirs.length > 0 && { dirs }),
          ...(g && { goal: sentGoal(g) }),
          ...(attachments.length > 0 && { attachments }),
          // a picked task file's own agent brings its model: never the bar's (audit I4)
          ...barArgs(fileRunner(formula()), { agent: agent(), model: model(), effort: effort(), ...((a) => (a ? { account: a.id } : {}))(account()) }),
          ...(team().length > 0 && { team: teamToSend(team()) }),
          ...(yes && { confirmLimit: true }),
          ...formula()?.args,
        })
        .catch((err: unknown) => (menu.restore(prompt), goalBack(), heldBack(err)));
      // the other runs after the lead, so the lead is run A (Compare orders runs by when they started)
      for (const r of extra) {
        shell.client.commands
          .run(create, {
            peer: target(),
            id: entityKey(target(), newRowId()),
            prompt,
            agent: r.agent,
            ...(r.model && { model: r.model }),
            ...(r.effort && { effort: r.effort }),
            ...(r.account && { account: r.account }),
            mode: mode(),
            at: Date.now(),
            group: group ?? '',
            // each run of a compare in its own checkout, or they'd edit one folder (v1 forced it)
            ...(p && { cwd, projectId: p.id, color: p.color, worktree: true }),
            ...(dirs.length > 0 && { dirs }),
            ...(attachments.length > 0 && { attachments }),
            ...(yes && { confirmLimit: true }),
          })
          .catch(() => undefined);
      }
      opened(open);
    };
    // on another computer: its checkout of the project's repo first, found or cloned there (v1 places.js), said meanwhile
    const go = (attachments: readonly Attachment[]): void => {
      const peer = target();
      // the computer the project's folder is on: this one, or another one whose project it is (a cloud box's)
      const from = (p?.peer ?? home) as PeerId;
      if (!p || peer === from) return start(attachments, p?.path ?? '');
      const where = shell.client.peers.name(peer);
      // its folder is read there first (its origin): a computer that isn't connected would leave Send waiting
      if (shell.client.peers.status(from)().kind !== 'online') {
        menu.restore(prompt);
        goalBack();
        shell.toast.error(t('shell.runOn.away', { name: p.name, from: shell.client.peers.name(from), where }));
        return;
      }
      // Send answers in its frame (R1-01: a clone there takes seconds, and nothing showed): the phone's New task closes,
      // a toast says it's being set up for as long as it takes; the task opens once it starts only if you're still
      // where Send left you, else the toast that says so has Open. A failure says why and puts the words back
      const pending = shell.toast.show(t('shell.runOn.setting', { name: p.name, where }), { tone: 'loading', duration: Number.POSITIVE_INFINITY });
      if (sheet()) props.onBack?.();
      const left = untrack(() => shell.nav().main);
      placeOn({ cwd: p.path, peer, home: from, name: p.name, where, run: (cmd, args) => shell.client.commands.run(cmd, args), say: (name, w) => t('shell.runOn.noOrigin', { name, where: w }) }).then(
        (cwd) => {
          shell.toast.dismiss(pending);
          start(attachments, cwd, stillAt(left, untrack(() => shell.nav().main)));
        },
        (err: unknown) => {
          shell.toast.dismiss(pending);
          menu.restore(prompt);
          goalBack();
          shell.toast.error(err instanceof Error ? err.message : t('shell.runOn.failed', { where }));
        },
      );
    };
    if (files().length === 0) go([]);
    else void att.take().then(go);
  };
  const attach = (o: PickOptions): void => {
    setPicking(true);
    void shell.platform.pickFiles(o).then((picked) => {
      setPicking(false);
      if (picked.length) att.add(picked);
    });
  };
  // the repo is fetched while you type, so Send starts at once (v1 warmLaunch);
  // typed a while, it asks for the project's worktree made ahead too (ADR-0198, with worktrees.makeAhead on)
  // the warm-up's code loads on the first key, off the first screen (it sends nothing the page waits on)
  let warmUp: ((path: string | undefined) => void) | undefined;
  let warmLoad: Promise<void> | undefined;
  // Sandbox picked (a plugin's place): it gets ready while you type too (ADR-0202)
  const warmPlace = (): void => placeOf()?.warm?.(text(), { client: shell.client.plugin('shell'), launch: { cwd: project()?.path ?? '' } });
  const warmIt = (): void => {
    warmPlace();
    const path = worktree() && target() === home && onHome(project()) ? project()?.path : undefined;
    if (warmUp) return warmUp(path);
    warmLoad ??= import('./warm.ts').then((m) => {
      warmUp = m.warmer(Date.now, (p, ahead) => void shell.client.commands.run(m.warm, { peer: home, path: p, ...(ahead && { ahead, mode: mode() }) }).catch(() => undefined));
      warmIt();
    });
  };
  // no coding agent on this computer: the install strip (v1 setup.js)
  const setup = useSetup(shell, () => home, () => harnessOf(harnesses(), INSTALLABLE).logo, () => input?.focus());
  // the Recipes row: the picked project's recipes, each opening its run dialog (v1 renderLaunchRecipes)
  const recipes = useRecipes(shell, () => home, () => (target() === home && onHome(project()) ? project()?.path : undefined));
  const newRecipeAct = { onClick: () => shell.navigate(newRecipeIntent(project()?.path, mode())) };
  // Start from an issue (wisp.issues' picker, an overlay view; without that plugin, navigation drops it)
  const issueAct = {
    onClick: () => shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'issues.picker' as never, params: { project: project()?.id ?? '', name: project()?.name ?? '' } } }),
  };
  // the phone apps fold the bar's tail into More, once it's full (a first run has its own More options)
  const foldPhone = (): boolean => phone && !firstRun();
  // vs + (v1 launcher.js compare): the next harness as another run; the phone's More offers it too (QA phone r4 #1)
  const compareAct: Act = {
    onClick: () => {
      const was = runs();
      const next = nextRun(
        agent(),
        was.map((r) => r.agent),
        harnesses().map((h) => h.id),
      );
      if (next) {
        const a = account();
        setRuns([...was, newRun(next, { agent: agent(), model: model(), effort: effort(), account: a?.id ?? '', ...(modelLabel() && { modelLabel: modelLabel() }), ...(a && { accountLabel: a.label }) })]);
        // What's different is for one copy: a third run makes it a compare again
        setVary(undefined);
        // a repeat is rarely the one you want: straight into picking it (v1 vsBtn.onclick)
        if (next === agent() || was.some((r) => r.agent === next)) (setPicker(false), setAutoPop(false), setCmpPicker(was.length));
      }
    },
  };
  // the mic left of Send (v1 dictate.js, ADR-0209): the words cleaned by a harness on the computer it starts on
  const mic = useMic(shell, { text, set: (v) => (setText(v), menu.typed(v), ask(v)), el: () => input, peer: () => target(), part: 'launcher' });
  const tool = (id: string, part: string, icon: LauncherTool['icon'], label: string, title: string, more: Partial<LauncherTool> = {}): LauncherTool => ({ id, part, icon, label, title, ...more });
  const view = (id: string): void => shell.navigate({ t: 'openView', id: id as never, params: null as Json });
  // Add a computer…: on a phone, the Computers tab's own Add sheet (the phone's computers; the desktop's Machines page
  // reaches computers from the launched one, not from the phone)
  const addComputer = (): void =>
    phone ? shell.navigate({ t: 'openView', id: COMPUTERS_VIEW as never, params: { add: true } as Json }) : view('machine.this');
  const here = (): string => hereName(shell);
  const settingsSheet = (pane: string): void => shell.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane } } });
  const shown = (): { agent: string; label: string } | undefined => (agent() === 'auto' ? autoPick(preview()) : undefined);
  const pick = (): { name: string; logo?: string } => harnessOf(harnesses(), shown()?.agent ?? (agent() === 'auto' ? auto() : agent()));
  // where New task runs (the bar's place button and the Delegate panel's lead): this computer, a machine, a plugin's place
  const whereAct = (): Act => ({
    menu: {
      title: t('shell.home.whereSheet'),
      items: [
        ...whereItems(
          runOnPeers(),
          placeOf() ? runOn() : target(),
          home,
          (p) => shell.client.peers.name(p as PeerId),
          t,
          targets().map((d) => ({ id: d.id, label: d.label(), icon: d.icon })),
          here(),
        ),
        ...(choicesPart.ready()?.choiceGroups(choiceSets(), placeOf() ? runOn() : target()) ?? []),
        { kind: 'separator' },
        { value: 'add', label: t('shell.home.addMachine'), icon: 'plus' },
      ],
      // a pick is the one place (the menu closes on it, as every menu does)
      onSelect: (v) => (v === 'add' ? addComputer() : pickWhere(v)),
    },
  });
  // where a delegate can run away from the lead (v1 team.js whereMenu): this computer when the lead is elsewhere, and
  // every other machine
  const delegatePlaces = (): DelegatePlace[] => [
    ...(target() === home ? [] : [{ id: 'here', label: here(), icon: 'laptop' as const }]),
    ...runOnPeers()
      .filter((p) => p !== home && p !== target())
      .map((p) => ({ id: p, label: shell.client.peers.name(p as PeerId), icon: 'server' as const })),
  ];
  // where it works (owner, 2026-11-15): the one project selector, the same list as ⌘P on this box's place
  const placeTarget: PlaceTarget = {
    pick: () => placePick(project()?.id, also()),
    set: (ids) => {
      savePlace(placeValue(ids));
    },
    other: () => shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'shell.projects' as never, params: null } }),
  };
  onCleanup(() => releasePlaces(placeTarget));
  const place = (): LauncherProps['place'] => {
    const p = project();
    const picked = p ? [p, ...pickedProjects(also(), projects())] : [];
    const label = p ? pickLabel(picked, t) : t('shell.home.noFolder');
    const tip = p ? picked.map((x) => x.path).join('\n') : t('shell.home.noFolderTitle');
    return {
      label,
      colors: picked.map((x) => x.color || 'slate'),
      names: picked.map((x) => x.name),
      icon: 'text',
      title: `${tip}\n${t('shell.home.placeTitle')}`,
      ariaLabel: t('shell.home.placeAria', { name: label }),
      onOpen: () => openPlaces(shell, placeTarget),
      // one project: a right-click edits or removes it (v1 #663)
      ...(p && picked.length === 1 && { menu: ((m) => ({ items: m.items, onSelect: m.select }))(projectMenu(shell, p)) }),
    };
  };
  const extras = () => [
    ...files().map((f, i) => ({ id: `file:${i}:${f.name}`, icon: 'clip' as const, label: f.name, removeLabel: t('shell.home.remove', { name: f.name }), onRemove: () => att.remove(f) })),
    ...(when()
      ? [{ id: 'when', icon: 'clock' as const, label: t('shell.when.chip', { when: startsAt(whenAt(when() ?? 'hour', now()), now()) }), removeLabel: t('shell.when.clear'), onRemove: () => setWhen(undefined) }]
      : []),
    // a formula or task file picked from the phone's More: its chip and ✕ (the desktop's is in its footer's chips)
    ...((f) => (f ? [{ id: 'formula', icon: 'file' as const, label: t('shell.home.formulaChip', { name: f.name }), removeLabel: t('shell.home.formulaOff'), onRemove: () => setFormula(undefined) }] : []))(formula()),
  ];
  const pluginTips = useSignal(computed(() => (shell.homeTips?.()() ?? []).filter((d) => d.offered?.(d.client) ?? true)));
  // three tips, in an order drawn at random for this visit; a setup card (GitHub, the Grid) takes one row of the three,
  // and More tips moves on to the next three
  const tipOrder = createMemo(() => tipsFor(tipSeed, { autoOn: autoOn(), firstRun: firstRun() }));
  const setupTips = (): SetupTip[] => [
    ...(githubTip(ghTools())
      ? [{ kind: 'tool' as const, icon: 'github' as const, title: t('shell.tips.github'), body: t('shell.tips.githubBody'), cta: t('shell.tips.signIn'), onClick: () => settingsSheet('accounts') }]
      : []),
    // plugins' set-up tips (wisp.grid-client: Reach this wisp from anywhere, never on a grid box; docs/ux/2026-11-18-grid.md #9)
    ...pluginTips().map((d): SetupTip => ({ kind: 'grid', icon: d.icon, title: d.title(), body: d.body(), cta: d.cta(), onClick: () => d.open({ client: d.client, settings: settingsSheet }) })),
  ];
  const tipNow = createMemo(() => tipPage(tipAt(), setupTips().length, tipOrder(), TIPS_SHOWN));
  const tips = (): PlainTip[] =>
    tipNow().flatMap((p) => (p.kind === 'tip' ? [{ before: t(`shell.tips.${p.tip.id}`), bold: t(`shell.tips.${p.tip.id}b`), after: t(`shell.tips.${p.tip.id}a`), href: p.tip.href }] : []));
  const setupNow = (): SetupTip[] => tipNow().flatMap((p) => (p.kind === 'setup' ? setupTips().slice(p.i, p.i + 1) : []));
  // the footer's tools, one definition each: the old footer (the phone's sheet, the first run) and the desktop's one
  // footer (docs/ux/2026-11-18-desktop.md #3) draw the same controls
  const whereTool = (): LauncherTool =>
    tool(
      'where',
      'launcher.where',
      placeOf()?.icon ?? (target() === home ? 'laptop' : 'server'),
      // a phone's setup chip names the place in two words (UX 2026-11-18 phone #5); the sentence stays its tooltip
      placeOf()?.label() ?? (target() === home ? (phone ? here() : t('shell.home.where')) : shell.client.peers.name(target())),
      t('shell.home.where'),
      {
        // the phone's setup is a list of rows: each says what it sets before its value (*Runs on* … Studio)
        ...(phone && { rowLabel: t('shell.home.whereSheet') }),
        text: target() !== home || placeOf() !== undefined,
        ...((target() !== home || placeOf() !== undefined) && { on: true }),
        act: whereAct(),
      },
    );
  const teamTool = (): LauncherTool =>
    tool('team', 'launcher.team', 'agent', team().length ? presetName() ?? t(teamSize(team()) === 1 ? 'shell.home.delegates.one' : 'shell.home.delegates.other', { count: teamSize(team()) }) : t('shell.home.delegate'), t('shell.home.delegateTitle'), {
      text: true,
      ...(team().length > 0 && { on: true }),
      act: {
        panel: {
          label: t('shell.home.delegate'),
          part: 'launcher.team.panel',
          cardPart: 'delegate.panel',
          content: () => (
            <DelegatePanel
              lead={{
                agent: agent(),
                run: [agentName(t, harnesses(), agent()), agent() === 'auto' ? (shown()?.label ?? '') : runnerPick({ agent: agent(), name: pick().name, model: modelWord({ model: model(), modelLabel: modelLabel() }), effort: effort(), account: '', fallback: defaultName(agent(), t('shell.runner.default')) })].filter(Boolean).join(' · '),
                logo: agent() === 'auto' ? undefined : harnessOf(harnesses(), agent()).logo,
                place: { icon: placeOf()?.icon ?? (target() === home ? 'laptop' : 'server'), label: placeOf()?.label() ?? (target() === home ? here() : shell.client.peers.name(target())), title: t('shell.home.where') },
                placeAct: whereAct(),
              }}
              team={team()}
              onChange={pickTeam}
              peer={target()}
              places={delegatePlaces()}
              onAddMachine={addComputer}
              preset={preset()}
              onPreset={setPreset}
            />
          ),
        },
      },
    });
  const goalTool = (): LauncherTool =>
    tool('goal', 'launcher.goal', 'target', t('shell.home.goal'), t('shell.home.goalTitle'), {
      text: true,
      ...(goalOn() && { on: true }),
      act: { onClick: () => (setGoalOn(!goalOn()), queueMicrotask(() => (goalOn() ? goalInput : input)?.focus())) },
    });
  const worktreeTool = (): LauncherTool =>
    tool('worktree', 'launcher.worktree', 'branch', worktree() ? t('shell.home.worktree') : t('shell.home.inPlace'), t('shell.home.worktreeTitle'), {
      text: true,
      on: worktree(),
      act: { onClick: () => void shell.client.commands.run(setSetting, { peer: home, key: WORKTREE_KEY, value: worktree() ? 'off' : 'on' }).catch(() => undefined) },
    });
  const laterTool = (): LauncherTool =>
    tool('later', 'launcher.later', 'clock', t('shell.home.later'), t('shell.home.later'), {
      ...(when() && { on: true }),
      act: { menu: { title: t('shell.home.later'), items: whenMenu(t, now()), onSelect: (v) => setWhen(v as When) } },
    });
  // UX 2026-11-18 #3 (docs/ux/2026-11-18-desktop.md, decided by the owner's delegate): the desktop's one footer, `+`, the
  // mode, the harness · model, Where and Send; what's on shows as a chip with its ✕. The phone's sheet and the first run
  // keep their own bar
  const desk = (): boolean => !phone && !firstRun();
  // Delegate… in `+` opens the Delegate panel on its chip (shown while the panel is open or the team has someone)
  const [delegateOpen, setDelegateOpen] = createSignal(false);
  const canCompare = (): boolean =>
    runs().length < MAX_RUNNERS - 1 &&
    nextRun(
      agent(),
      runs().map((r) => r.agent),
      harnesses().map((h) => h.id),
    ) !== undefined;
  const setWorktree = (on: boolean): void => void shell.client.commands.run(setSetting, { peer: home, key: WORKTREE_KEY, value: on ? 'on' : 'off' }).catch(() => undefined);
  // Goal…: the peer's declared goals (recent in this project first, then A–Z; past seven a filter and All goals…), then a
  // new one to write; with none declared, straight to Done when. Its code and the goals are fetched as `+` is warmed or
  // pressed, never with the first screen (ADR-0105)
  const goals = useGoalKit(shell, target);
  const declared = (): readonly DeclaredGoal[] => goals.declared();
  const newGoal = (): void => (setPicked(undefined), setGoalOn(true), queueMicrotask(() => goalInput?.focus()));
  const takeGoal = (g: DeclaredGoal): void => {
    setPicked(g);
    putGoal({ on: true, text: g.text });
    queueMicrotask(() => input?.focus());
  };
  const goalRowAct = (): Act =>
    goals.kit()?.goalAct({ shell, declared: declared(), recent: () => goals.kit()?.recentGoals(sessions(), projects(), project()?.id) ?? [], t, take: takeGoal, fresh: newGoal }) ?? { onClick: newGoal };
  // Recipes: the project's recipes, capped and filtered as Goal… is once the menu's code is here
  const recipeRowAct = (): Act => {
    const rows = recipes.items().map((r) => ({ value: `recipe:${r.id}`, label: r.label }));
    const run = (v: string): void => recipes.items().find((r) => `recipe:${r.id}` === v)?.act.onClick?.();
    return (
      goals.kit()?.recipeAct({ shell, rows, newLabel: t('shell.home.recipesNew'), t, run, fresh: newRecipeAct.onClick }) ?? {
        menu: { items: [...rows, { value: 'recipe:new', label: t('shell.home.recipesNew'), icon: 'plus' as const }], onSelect: (v) => (v === 'recipe:new' ? newRecipeAct.onClick() : run(v)) },
      }
    );
  };
  // Formula or task file…: a file picked from this device (the desktop's dialog, a phone's file picker)
  const formulaAct: Act = { onClick: () => void import('./formula-pick.ts').then((m) => m.pickFormula(shell, target(), project()?.path, setFormula, (v) => text().trim() === '' && setText(v))) };
  const formulaTool = (): LauncherTool => tool('formula', 'launcher.formula', 'file', t('shell.home.formulaRow'), t('shell.home.formulaRow'), { text: true, act: formulaAct });
  const plus = (): LauncherTool =>
    plusTool({
      part: 'launcher.plus',
      label: t('shell.home.plus'),
      title: t('shell.home.plusTitle'),
      refocus: () => input?.focus(),
      onWarm: goals.warm,
      sections: [
        [
          { id: 'attach', part: 'launcher.attach', icon: 'clip', label: t('shell.home.attach'), act: attachAct(shell, attach, picking()) },
          { id: 'issue', part: 'launcher.issue', icon: 'issue', label: t('shell.home.issueRow'), act: issueAct },
          {
            id: 'recipes',
            part: 'launcher.recipes',
            icon: 'bolt',
            label: t('shell.home.recipes'),
            act: recipeRowAct(),
          },
        ],
        [
          !goalOn() && { id: 'goal', part: 'launcher.goal', icon: 'target', label: t('shell.home.goalRow'), act: goalRowAct() },
          team().length === 0 && !delegateOpen() && { id: 'team', part: 'launcher.team', icon: 'agent', label: t('shell.home.delegateRow'), act: { onClick: () => setDelegateOpen(true) } },
          canCompare() && { id: 'compare', part: 'launcher.compare', icon: 'split', label: t('shell.home.compareRow'), act: compareAct },
          { id: 'formula', part: 'launcher.formula', icon: 'file', label: t('shell.home.formulaRow'), act: formulaAct },
        ],
        [!when() && { id: 'later', part: 'launcher.later', icon: 'clock', label: t('shell.home.later'), act: laterTool().act }],
      ],
    });
  // Where it runs and how (owner, 2026-11-27): one selector beside the project's ("in wisp on This computer ·
  // Worktree"), opening the same palette dialog as the project's: the computers, Add a computer…, then the folder's
  // Worktree / In place (Where and Worktree were two chips for one question, then one chip's menu in the footer)
  const whereHow = (): string => (project() === undefined ? '' : worktree() ? t('shell.home.worktree') : t('shell.home.inPlace'));
  const runOnTarget: RunOnTarget = {
    items: (): PaletteItem[] => {
      const g = t('shell.home.whereSheet');
      const picked = t('shell.home.picked');
      const at = placeOf() ? runOn() : target();
      const rows = (whereItems(runOnPeers(), at, home, (p) => shell.client.peers.name(p as PeerId), t, targets().map((d) => ({ id: d.id, label: d.label(), icon: d.icon })), here()) as { value: string; label: string; icon?: string; checked?: boolean }[]).map(
        (m, i): PaletteItem => ({ id: `runon:${m.value}`, group: g, label: m.label, ...(m.icon !== undefined && { icon: m.icon }), rank: i, ...(m.checked && { sub: picked }), keywords: 'computer machine run on', run: () => setRunOn(m.value) }),
      );
      // No folder: no git repo, so no worktree either (v1 paintScratch). The pick is kept for every New task, as v1's
      // toggle was (`defaults.worktree`); the CLI and `wisp mcp` keep their own default (audit C4), so the hints say both
      const how = project() === undefined ? [] : [
        { id: 'runon:how:worktree', on: worktree(), label: t('shell.home.worktree'), hint: t('shell.home.worktreeHint'), icon: 'branch', set: true },
        { id: 'runon:how:inPlace', on: !worktree(), label: t('shell.home.inPlace'), hint: t('shell.home.inPlaceHint'), icon: 'folder', set: false },
      ].map((h, i): PaletteItem => ({ id: h.id, group: t('shell.home.folderHow'), label: h.label, icon: h.icon, rank: i, sub: h.on ? `${picked} · ${h.hint}` : h.hint, keywords: 'worktree in place branch folder', run: () => setWorktree(h.set) }));
      // the places inside a plugin's place, under its heading (wisp.sandbox's destinations)
      const inside = choicesPart.ready()?.choiceRows(choiceSets(), runOn(), picked, pickWhere) ?? [];
      return [...rows, { id: 'runon:add', group: g, label: t('shell.home.addMachine'), icon: 'plus', rank: rows.length, keywords: 'add computer machine ssh', run: addComputer }, ...inside, ...how];
    },
  };
  onCleanup(() => releaseRunOn(runOnTarget));
  const runOnSelect = (): NonNullable<LauncherProps['runOn']> => {
    const place = placeOf()?.label() ?? (target() === home ? here() : shell.client.peers.name(target()));
    const label = whereHow() ? `${place} · ${whereHow()}` : place;
    return {
      label: t('shell.home.on'),
      select: { label, colors: [], icon: placeOf()?.icon ?? (target() === home ? 'laptop' : 'server'), title: t('shell.home.whereHow'), ariaLabel: `${t('shell.home.whereHow')}: ${label}`, onOpen: () => openRunOn(shell, runOnTarget, t('shell.home.whereHow')) },
    };
  };
  // the chip names a declared goal it sends by name, else what Done when says
  const goalChipLabel = (): string => {
    const text = (goalDraft() ?? '').trim();
    const named = goalWire(goalDraft() ?? '', picked());
    if (typeof named === 'object') return t('shell.home.goalChip', { text: named.name });
    return text ? t('shell.home.goalChip', { text }) : t('shell.home.goal');
  };
  // what's on, after Where: a chip each, cleared in one press (Compare's runs stay in the harness pill with their ×)
  const onChips = (): LauncherTool[] => {
    const team0 = teamTool();
    const panel = team0.act?.panel;
    return [
      ...(goalOn()
        ? [
            tool('goal', 'launcher.goal', 'target', goalChipLabel(), t('shell.home.goalTitle'), {
              text: true,
              on: true,
              act: { onClick: () => goalInput?.focus() },
              clear: { label: t('shell.home.goalOff'), act: { onClick: () => (setPicked(undefined), setGoalOn(false)) } },
            }),
          ]
        : []),
      ...(team().length > 0 || delegateOpen()
        ? [
            {
              ...team0,
              ...(panel && { act: { panel: { ...panel, open: delegateOpen(), onOpenChange: setDelegateOpen } } }),
              // its ✕ from the start (a chip that gained one on the first pick was drawn again, the open panel with it):
              // it clears the team, or with nobody yet closes the panel
              clear: team().length > 0 ? { label: t('shell.home.delegateOff'), act: { onClick: () => (pickTeam([]), setPreset('')) } } : { label: t('shell.home.delegateClose'), act: { onClick: () => setDelegateOpen(false) } },
            },
          ]
        : []),
      ...((f) =>
        f
          ? [tool('formula', 'launcher.formula', 'file', t('shell.home.formulaChip', { name: f.name }), f.name, { text: true, on: true, clear: { label: t('shell.home.formulaOff'), act: { onClick: () => setFormula(undefined) } } })]
          : [])(formula()),
      ...(when()
        ? [
            tool('later', 'launcher.later', 'clock', t('shell.when.chip', { when: startsAt(whenAt(when() ?? 'hour', now()), now()) }), whenTip(whenAt(when() ?? 'hour', now()), now()), {
              text: true,
              on: true,
              act: laterTool().act ?? {},
              clear: { label: t('shell.when.clear'), act: { onClick: () => setWhen(undefined) } },
            }),
          ]
        : []),
    ];
  };
  // the agent pill's words and presses; on a phone also New task's title (owner 2026-12-03: option D)
  const runnerNow = createMemo((): LauncherProps['runner'] => ({
    ...(phone && { rowLabel: t('shell.home.agentRow') }),
    // a picked file's agent and model are what runs (audit H5): the pill says them, never the bar's own pick
    ...((f) =>
      f
        ? {
            label: f.name && f.name !== f.harness ? t('shell.home.fileRunner', { name: f.name, harness: agentName(t, harnesses(), f.harness) }) : agentName(t, harnesses(), f.harness || agent()),
            title: t('shell.home.fileRunnerTitle'),
            auto: false,
            file: true,
            pick: [f.model || t('shell.home.fromFile'), f.effort].filter(Boolean).join(' · '),
            pickTitle: t('shell.home.fileRunnerTitle'),
          }
        : {
            label: agentName(t, harnesses(), agent()),
            // the pill's tooltip: Auto's (what it will run, as pickTitle says) or the harness's
            title: agent() === 'auto' ? t('shell.home.autoTitle') : t('shell.runner.title'),
            auto: agent() === 'auto',
            pick: runnerPick({ agent: agent(), shown: shown()?.label, name: pick().name, model: modelWord({ model: model(), modelLabel: modelLabel() }), effort: effort(), account: account()?.label ?? '', fallback: defaultName(agent(), t('shell.runner.default')) }),
            // a picked harness's model, thinking and account as v1's parts: the narrow bar folds them one by one (launcher.css)
            ...(agent() !== 'auto' && { pickParts: runnerParts({ model: modelWord({ model: model(), modelLabel: modelLabel() }), effort: effort(), account: account()?.label ?? '', fallback: defaultName(agent(), t('shell.runner.default')) }) }),
            pickTitle:
              agent() !== 'auto'
                ? t('shell.runner.title')
                : shown()
                  ? t('shell.home.autoWhy', { label: preview()?.pick?.label ?? '', why: preview()?.why ?? '' })
                  : t('shell.home.pickTitle', { name: pick().name }),
          })(fileRunner(formula())),
    // the bar's own harness's logo, never beside a picked file's agent
    ...(pick().logo && !fileRunner(formula()) && { logo: pick().logo }),
    compare: runs().length > 0 ? t('shell.home.compareMore', { n: MAX_RUNNERS }) : t('shell.home.compare'),
    ...(ring() && { usage: ring() }),
    // ONE pill, ONE press: the two-pane harness picker (v1 runner-picker.js); model, thinking and account are its right pane
    // a phone's Task setup steps aside for it: one sheet at a time (owner 2026-12-04)
    act: { onClick: () => (setAutoPop(false), setCmpPicker(undefined), sheet() && setSetupOpen(false), setPicker(!picker())) },
    open: picker(),
    // the hover fetches the picker's code and its answers, so the press reuses them (perf-ui-r2 #3)
    // the picker's data module with the picker (off the first screen): a hover warms both
    onWarm: () => (warmPicker(), void import('./picker-data.ts').then((m) => m.pickerDataOf(shell.client, target()).warm(agent()))),
    // what will Auto run: Auto's pick, the pill's own segment (v1 #autoPv), opens the AutoPop
    pickAct: { onClick: () => (setPicker(false), setCmpPicker(undefined), setAutoPop(!autoPop())) },
    pickOpen: autoPop(),
    compareAct,
    compareFull: firstRun() || runs().length >= MAX_RUNNERS - 1,
    // the desktop's one footer: Compare is in `+` (UX 2026-11-18 #3)
    ...(desk() && { compareInMenu: true }),
    compares: runs().map((r, i) => {
      const h = harnessOf(harnesses(), r.agent);
      const can = varies(r, i);
      const words = can.length ? variantWords(t, vary()) : [];
      return {
        label: h.name,
        logo: h.logo,
        removeLabel: t('shell.home.compareRemove', { name: h.name }),
        onRemove: () => (setCmpPicker(undefined), setRuns(runs().filter((_, k) => k !== i)), setVary(undefined)),
        // its Default by the model it runs, as the lead's (QA r7 desktop #1)
        ...runWords(r, words, defaultName(r.agent, t('shell.runner.default'))),
        // the same two-pane harness picker as the lead's (v1 runnerPicker on .runner-btn.cmp-x), What's different in it
        act: { onClick: () => (setPicker(false), setAutoPop(false), setCmpPicker(cmpPicker() === i ? undefined : i)) },
        open: cmpPicker() === i,
      };
    }),
  }));
  return (
    <>
    {/* the phone apps: New task is a page (Android's full-screen dialog) or a sheet (iOS) with Close / Cancel and Send in
        its bar; the browser at a phone's width keeps v1's Back and greeting */}
    <Show when={phone ? props.onBack : undefined}>
      {(close) => (
        <PhoneCompose
          onClose={close()}
          // the title is the agent, the project and computer under it; a tap opens the setup sheet (option D)
          agent={runnerNow().label}
          {...(runnerNow().logo && { logo: runnerNow().logo })}
          where={`${place().label} · ${whereTool().label}`}
          onSetup={() => setSetupOpen(true)}
        />
      )}
    </Show>
    <SplitHome {...(!sheet() && { greeting: t('shell.home.hello') })} {...(!phone && props.onBack && { onBack: props.onBack, backLabel: t('shell.home.back') })}>
      <Launcher
        inLabel={t('shell.home.in')}
        place={place()}
        {...(desk() && { runOn: runOnSelect() })}
        placeholder={desk() ? t('shell.home.placeholderPlus') : promptHint()}
        value={text()}
        onInput={(v, e) => {
          setText(v);
          // a task id a phone keyboard's clipboard put in becomes its mention (v1 #800): ask about what's left
          ask(menu.typed(v, e));
          warmIt();
        }}
        onSend={send}
        voice={mic()}
        onKey={onKey}
        sendShortcut={sendShortcutOf(setting('settings.sendShortcut'))}
        firstRun={firstRun()}
        setup={target() === home ? setup() : undefined}
        {...(sheet() && { setupSheet: { title: t('shell.home.setupSheet'), projectLabel: t('shell.home.projectRow'), open: setupOpen(), onOpenChange: setSetupOpen, t: (k: string) => t(`kit.${k}`) } })}
        suggest={suggest()}
        onPaste={(e) => menu.paste(e) || att.paste(e)}
        onFiles={att.add}
        inputRef={(el) => {
          input = el;
          // v1 launcher.js hint(): while focus is elsewhere the placeholder names the shortcut that brings it back
          el.addEventListener('focus', () => setPromptFocused(true));
          el.addEventListener('blur', () => setPromptFocused(false));
          setPromptFocused(document.activeElement === el);
        }}
        mode={{ label: t(`shell.mode.${mode()}`), title: t('shell.home.fullAutoTitle'), icon: MODE_ICON[mode()], act: { menu: { title: t('shell.mode.sheet'), items: modeMenu(t, mode()), onSelect: (v) => ((modeTouched = true), setMode(v as Mode)) } } }}
        runner={runnerNow()}
        lead={desk() ? [plus()] : firstRunTools(firstRun(), 'lead', [
          tool('attach', 'launcher.attach', 'clip', t('shell.home.attach'), t('shell.home.attach'), { act: attachAct(shell, attach, picking()) }),
          whereTool(),
        ])}
        mid={desk() ? [] : firstRunTools(firstRun(), 'mid', [
          // v1 #771: no Try it two ways button; the runner's + adds the second run
          // v1 team.js paintTeamBtn: "Delegate", or how many agents the lead can hand work to; its panel (teamEditor)
          teamTool(),
        ])}
        tail={desk() ? onChips() : ((tools: LauncherTool[]) =>
          foldPhone()
            ? [
                foldTail(tools, {
                  label: t('shell.home.moreOptions'),
                  title: t('shell.home.moreOptionsTitle'),
                  onWarm: goals.warm,
                  // only while there's another harness to add: a press that did nothing would answer nothing (ADR-0017)
                  ...(runs().length < MAX_RUNNERS - 1 &&
                    nextRun(
                      agent(),
                      runs().map((r) => r.agent),
                      harnesses().map((h) => h.id),
                    ) !== undefined && { compare: { label: t('shell.home.compareRow'), act: compareAct } }),
                  issue: { label: t('shell.home.issueTitle'), act: issueAct },
                  recipes: { label: t('shell.home.recipes'), items: recipes.items().map((r) => ({ id: r.id, label: r.label, act: r.act })), add: { label: t('shell.home.recipesNew'), act: newRecipeAct } },
                }),
              ]
            : tools)(firstRunTools(
          firstRun(),
          'tail',
          [
            // the phone apps' More offers what desktop's `+` does (audit G tasks #2, owner-list #61, #63): Goal… with the
            // declared goals, its filter, All goals… and New goal… (on: the toggle that turns Done when off), and
            // Formula or task file…; the first run keeps its plain Goal toggle
            foldPhone() && !goalOn() ? { ...goalTool(), label: t('shell.home.goalRow'), act: goalRowAct() } : goalTool(),
            // No folder: no git repo, so no worktree either; the toggle would only mislead (v1 paintScratch)
            ...(project() === undefined
              ? []
              : [
                  worktreeTool(),
                ]),
            laterTool(),
            ...(foldPhone() && !formula() ? [formulaTool()] : []),
          ],
          tool('more', 'launcher.more', 'dots', t('shell.home.moreOptions'), t('shell.home.moreOptionsTitle'), { text: true, act: { onClick: openFull } }),
        ))}
        // a bar too narrow for Goal, Worktree and Start later folds the last of them into More (QA desktop r2 #4); the
        // phone's bar has its own More, the first run its More options
        {...(!phone && !firstRun() && { tailMore: { label: t('shell.home.moreOptions'), title: t('shell.home.moreTail') } })}
        sendLabel={when() ? t('shell.when.send', { at: aheadLabel(whenAt(when() ?? 'hour', now()), now()) }) : t(phone ? 'shell.home.sendPhone' : 'shell.home.send')}
        {...(checking() && { sendAct: { pending: true } })}
        // the phone sheet: the round Send says what the header's says (one state: nothing to send yet, QA r2 #12)
        {...(sheet() && text().trim() === '' && files().length === 0 && { sendOff: true })}
        hold={((h) =>
          h && {
            say: h.say,
            goLabel: t('shell.hold.start'),
            goTitle: t('shell.hold.startTitle'),
            keepLabel: t('shell.hold.keep'),
            ...(waitable(h.until, Date.now()) && { wait: { label: t('shell.hold.wait', { at: aheadLabel(h.until ?? 0, Date.now()) }), title: t('shell.hold.waitTitle') } }),
            onGo: () => ((pass = { kind: 'confirmed' }), send()),
            onWait: () => h.until !== undefined && ((pass = { kind: 'wait', at: h.until }), send()),
            onKeep: () => (setHold(undefined), input?.focus()),
          })(hold())}
        {...(goal() !== undefined && {
          goal: {
            label: t('shell.home.doneWhen'),
            placeholder: t('shell.home.goalPlaceholder'),
            value: goal() ?? '',
            onInput: setGoal,
            ref: (el: HTMLInputElement) => (goalInput = el),
            end: goalEnd(),
          },
        })}
        extras={desk() ? extras().filter((x) => x.id !== 'when' && x.id !== 'formula') : extras()}
        recipes={{
          label: t('shell.home.recipes'),
          empty: recipes.empty(),
          items: recipes.items(),
          add: t('shell.home.recipesNew'),
          issue: t('shell.home.issue'),
          issueTitle: t('shell.home.issueTitle'),
          addAct: newRecipeAct,
          issueAct,
          // the phone apps: Recipes and Start from an issue are in the bar's More (phone-bar.ts), not a row of their own
          ...((foldPhone() || desk()) && { inMore: true }),
        }}
      />
      {/* usage at a glance under the prompt box (wisp.budget's plan windows), v1 #790 .sh-usage; not in the phone sheet */}
      <Show when={!sheet()}>
        <Reserved part="home.usage" height={usageH()} onHeight={(px) => void shell.client.settings.set('shell.home.usageHeight', Math.min(400, px)).catch(() => undefined)}>
          <Show when={rest()}>
            <Slot input="shell.home:usage" layout="contents" />
          </Show>
        </Reserved>
      </Show>
      {/* opened from the Auto pick; its own chunk (Auto is off unless its switch is on, owner #37) */}
      <Show when={autoPop()}>
        <HomeAutoPop
          preview={preview}
          harnesses={harnesses}
          neverModel={neverModel}
          typeWord={typeWord}
          onClose={() => setAutoPop(false)}
          onPick={(c) => {
            // run another pick instead: it's yours now, and the task tells Auto what it had shown (autoOverride)
            setAutoPop(false);
            if (!c) return;
            const to = addressed();
            if (to) return void setJobPick({ key: to.key, agent: c.agent, model: c.model, effort: c.effort, ...(c.model && { modelLabel: c.label.split(' · ')[1] ?? '' }) });
            pickAgent(c.agent);
            setModel(c.model);
            // its name from Auto's label ("Codex · GPT-5 · High", v1 shortLabel), so the pill names it, not Default
            setModelLabel(c.model ? (c.label.split(' · ')[1] ?? '') : '');
            setEffort(c.effort);
            keepPick(c.agent, c.model, c.model ? (c.label.split(' · ')[1] ?? '') : '', c.effort);
          }}
          onNever={(x, type) => {
            setAutoPop(false);
            never(x, type);
          }}
        />
      </Show>
      {/* mounted once its code is here (fetched after the first screen, on the pill's hover, or on the press): mounted
          at once it loaded the picker, 8 KB br, on every first screen (perf r1 #1) */}
      <Show when={picker() || pickerPart.ready()}>
        <RunnerPicker
          open={pickerShown()}
          onOpenChange={setPicker}
          anchor={() => document.querySelector('[data-part="launcher.harness"][data-lead]')}
          back={() => input}
          peer={target()}
          defaultWord={(a) => defaultName(a, '')}
          auto={autoOn()}
          factories
          accounts
          // the names ride along, so a thinking or account change (withSetting) keeps the model's and account's words
          value={{ agent: agent(), model: model(), effort: effort(), account: account()?.id ?? '', ...(modelLabel() && { modelLabel: modelLabel() }), ...(account() && { accountLabel: account()?.label ?? '' }) }}
          onChange={(r) => {
            const was = agent();
            const to = addressed();
            if (to) return void setJobPick({ key: to.key, agent: r.agent, model: r.model, effort: r.effort, ...(r.modelLabel && { modelLabel: r.modelLabel }) });
            setAgent(r.agent);
            setModel(r.model);
            setModelLabel(r.modelLabel ?? '');
            setEffort(r.effort);
            setAccount(r.account ? { id: r.account, label: r.accountLabel ?? r.account } : undefined);
            if (r.agent !== FACTORY) keepPick(r.agent, r.model, r.modelLabel ?? '', r.effort);
            // back on Auto, or another goal: what it will run is asked again
            if (r.agent === 'auto') ask(text(), was !== 'auto');
          }}
        />
      </Show>
      {/* a compare run's harness picker: the same one, anchored on that run's button; picks here don't touch the lead */}
      <Show when={((i) => (i === undefined ? undefined : runs()[i] && { i, r: runs()[i] as Runner }))(cmpPicker())}>
        {(c) => (
          <RunnerPicker
            open
            onOpenChange={(o) => !o && setCmpPicker(undefined)}
            // read when it closes too, after a launch cleared the runs: never through c() then (audit B #13: "Stale
            // read from <Show>"); the run's button by the picker's own index, none once it's gone
            anchor={() => compareButton(cmpPicker())}
            back={() => input}
            peer={target()}
            defaultWord={(a) => defaultName(a, '')}
            accounts
            value={c().r}
            onChange={(r) => {
              setRuns(runs().map((x, k) => (k === c().i ? r : x)));
              // another harness or model: no longer a copy of the lead with one change
              if (varies(r, c().i).length === 0) setVary(undefined);
            }}
            vary={{
              can: (id, r) => varies({ ...r, agent: id }, c().i),
              value: vary(),
              setting: subSetting(),
              onChange: (v, r) => {
                setRuns(runs().map((x, k) => (k === c().i ? r : x)));
                setVary(v);
              },
            }}
          />
        )}
      </Show>
      <Show when={!sheet() && signedOutHere()}>
        {(id) => (
          <Callout part="home.signin" tone="warn" icon="lock">
            <Slot input="shell.runner:signin" id={id()} layout="stack" />
          </Callout>
        )}
      </Show>
      <Show when={!sheet() && rest()}>
        <NextList
          // a vendor not answering on several tasks (ADR-0168): wisp.shell-task's card leads what needs you
          lead={<Slot input="shell.home:needs" layout="contents" />}
          heading={t('shell.section.needs')}
          count={needs().length}
          countLabel={needs().length > 5 ? t('shell.home.needsOf', { shown: 5, all: needs().length }) : undefined}
          rows={needs()
            .slice(0, 5)
            .map((s) => ({
              id: s.id,
              title: s.title,
              // its project as two letters in its colour (owner 2026-12-11): the row itself has no colour
              ...((ps) => ({ color: ps[0]?.color ?? 'slate', ...(ps[0] && { project: ps[0].name }), ...(ps.length > 1 && { also: ps.slice(1) }) }))(taskProjects(s, projects())),
              // its PR's trouble (conflicts, a failing check, changes asked) says why it's back here, else its state
              ...((st) => ({ state: st.label, tone: st.tone }))(prWhyOf(s, t) ?? statusOf(s, t)),
              why: String(s.summary['question'] || s.summary['preview'] || '').split('\n')[0]?.trim() ?? '',
              time: shortAgo(s.updated_at, now()),
              timeTitle: longTime(s.updated_at),
            }))}
          onOpen={(id) => shell.navigate({ t: 'openTask', id: sessionKey(untrack(shell.client.entities.keys(SESSION)), id) as never })}
        />
        {/* notes on plans other plugins add (wisp.budget's Spare allowance), v1 .sh-spare */}
        <Reserved part="home.cards" height={cardsH()} onHeight={(px) => void shell.client.settings.set('shell.home.cardsHeight', Math.min(800, px)).catch(() => undefined)}>
          <Slot input="shell.home:cards" layout="contents" pickAgent={pickAgent} agent={agent} />
        </Reserved>
        <Tips
          heading={t('shell.tips.heading')}
          more={t('shell.tips.more')}
          moreTitle={t('shell.tips.moreTitle')}
          onMore={() => setTipAt(tipAt() + 1)}
          onOpen={(href) => shell.platform.openExternal(href)}
          setup={setupNow()}
          tips={tips()}
        />
        <KeysHint
          items={[
            { keys: ['J', 'K'], label: t('shell.keys.move') },
            { keys: ['↵'], label: t('shell.keys.open') },
            { keys: ['E'], label: t('shell.keys.done') },
            { keys: ['Esc'], label: t('shell.keys.back') },
            { keys: ['['], label: t('shell.keys.hide') },
          ]}
        />
        {/* the telemetry plugin's "Hit a bug…" line, while feedback can be sent (v1 split.js .sh-fb, B50) */}
        <Slot input="shell.home:feedback" layout="contents" />
      </Show>
    </SplitHome>
    </>
  );
}
