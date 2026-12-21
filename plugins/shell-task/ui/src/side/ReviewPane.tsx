// The side panel's Review page (ADR-0225, docs/ux/2026-12-21-side-panel option B; from v1 features/panel.js paintPr and
// features/changes.js): the task's work from its first change to its merge, on one page. Its head (the PR's title and
// number, or how much changed), one line per thing that stands between it and the merge (review-lines.ts: conflicts,
// failing checks, another harness's findings, risk, checks running, the conversation, what's fine), the files with a
// reviewer's words under the lines they're about, and a foot that holds the one next step. The PR comes from
// `ship.details`; until it answers, the task's row says what it knows, so nothing waits on GitHub to show.
import { For, Show, createEffect, createMemo, createResource, createSignal, on, untrack, type JSX } from 'solid-js';
import { defineCommand, type EntityKey, type Json, type PluginClient, type PluginStore } from '@wisp/client';
import { Banner, Button, CheckList, CheckRow, CommitRow, Dialog, FileStatList, FileStatRow, FoldRow, IconButton, Inline, Link, ReviewFoot, ReviewHead, ReviewLine, ReviewLines, ReviewNote, ReviewPage, Skeleton, Stack, Text, ToneChip, Wrap, afterNextPaint, timeLabel, useSignal, type ChangeNote } from '@wisp/ui';
import type { Tone as KitTone } from '@wisp/tokens';
import { useShell } from '../shell.ts';
import { useTask } from '../task-context.tsx';
import { ChangesPane, type ChangesState } from './ChangesPane.tsx';
import { PrRisk } from './PrRisk.tsx';
import { ofTask, type ChangeTurn } from './changes.ts';
import { checkGroups, dur, fixText, gist, hasPr, prFiles, talk, verdict, type CheckItem, type PrNote, type PrPanel, type PrThread, type Tone } from './pr.ts';
import { broughtBack, changesText, dismissed, fixAllText, footOf, goneOf, lastTests, lessGone, markOf, reviewLines, type FootAct, type Line, type LinesInput, type TestsRun, type Words } from './review-lines.ts';
import { at, findingsText, reviewBy, reviewSection, reviewStand, type FindingSeverity, type ReviewFinding } from './review.ts';
import { riskSection } from './risk.ts';
import '../i18n/lazy.ts';

const bare = (k: string): string => k.slice(k.indexOf(':') + 1);
type S = { key: EntityKey; session: string };
const wire = (a: S): { session: string } => ({ session: a.session });
const details = defineCommand<S, PrPanel[]>({ id: 'ship.details', owner: (a) => a.key, wire, optimistic: 'none', pending: 'the Review page' });
const refresh = defineCommand<S, unknown>({ id: 'ship.refresh', owner: (a) => a.key, wire, optimistic: 'none', pending: 'Check now' });
const merge = defineCommand<S, { kept?: readonly string[] }>({ id: 'ship.merge', owner: (a) => a.key, wire, optimistic: 'none', pending: 'Merge' });
const fixConflicts = defineCommand<S, unknown>({ id: 'ship.fix_conflicts', owner: (a) => a.key, wire, optimistic: 'none', pending: 'Fix' });
// Fix on a failing check (audit E4): the end of a failing Actions job's log ("" for any other link)
const checkLog = defineCommand<S & { readonly url: string }, unknown>({
  id: 'ship.check_log',
  owner: (a) => a.key,
  wire: (a) => ({ session: a.session, url: a.url }),
  optimistic: 'none',
  pending: 'the Fix button',
});
/** Another harness reviews the PR, now, whatever the setting says. */
const reviewIt = defineCommand<S, { why?: string } | null>({
  id: 'review.maybe',
  owner: (a) => a.key,
  wire: (a) => ({ id: a.session, force: true }),
  optimistic: 'none',
  pending: 'Review it',
});

const TONE: Readonly<Record<Tone, KitTone>> = { merged: 'accent', closed: 'neutral', fail: 'bad', pending: 'warn', draft: 'neutral', pass: 'good' };
const SEV_TONE: Readonly<Record<FindingSeverity, 'bad' | 'warn' | 'muted'>> = { high: 'bad', medium: 'warn', low: 'muted' };

// the findings dismissed, per task, kept across reloads (one store per plugin, as comments.ts)
const stores = new Map<string, PluginStore<Json>>();
function goneStore(client: PluginClient): PluginStore<Json> {
  const had = stores.get(client.id);
  if (had) return had;
  const store = client.defineStore<Json>({
    id: 'shell-task.dismissed',
    version: 1,
    defaults: {},
    persist: true,
    check: (v) => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : undefined),
  });
  stores.set(client.id, store);
  return store;
}

type Wt = { readonly branch?: string; readonly baseRef?: string; readonly base?: string };
interface Row {
  readonly agent?: string;
  readonly state?: string;
  readonly status?: string;
  readonly pr?: PrPanel | null;
  readonly summary?: { readonly pr?: PrPanel | null; readonly branch?: string; readonly worktree?: Wt | null; readonly toShip?: { readonly dirty?: number; readonly ahead?: number; readonly unpushed?: number } | null };
  readonly body?: { readonly conflictFix?: { readonly step?: string } };
}

/** `at`: which end of the page was asked for, its top (PR) or its files (Changes); moved to when it changes. */
export function ReviewPane(props: { readonly at?: 'top' | 'files' }): JSX.Element {
  const shell = useShell();
  const task = useTask();
  const t = shell.t;
  const say = (w: Words): string => t(w.key, w.vars);
  // the kit's own words (time.now, time.minutes…) live under `kit.` in the shell's catalogue: a bare key showed "time.now"
  const kitT = (key: string, vars?: Readonly<Record<string, string | number>>): string => t(`kit.${key}`, vars);
  const c = task.client;
  const args = (): S => ({ key: task.key, session: bare(task.key) });
  const raw = (): Row => (task.task() ?? {}) as Row;
  const [checkedAt, setCheckedAt] = createSignal(0);
  // the PRs wisp.ship keeps on the task's row (v1 prsOf): none, and there is nothing to ask GitHub about
  const known = createMemo((): boolean => hasPr(task.task()));
  const [list, { refetch }] = createResource(
    () => (known() ? task.key : undefined),
    // a task ship doesn't track, or GitHub out of reach: the row's own PR stands (below)
    () =>
      c.run(details, args()).then(
        (l) => (setCheckedAt(Date.now()), l ?? []),
        () => [] as PrPanel[],
      ),
  );
  // the details again, in place, when the server updates the task's PR summary or state
  const prSig = createMemo(() => {
    const r = raw();
    return `${r.state ?? ''}|${JSON.stringify(r.summary?.pr ?? r.pr ?? null)}`;
  });
  createEffect(on(prSig, () => known() && void refetch(), { defer: true }));
  const [picked, setPicked] = createSignal(0);
  const prs = (): readonly PrPanel[] => list.latest ?? [];
  const pr = createMemo((): PrPanel | undefined => {
    if (!known()) return undefined;
    const l = prs();
    return l[Math.min(picked(), l.length - 1)] ?? raw().summary?.pr ?? raw().pr ?? undefined;
  });
  // one of the task's PRs in another repo: its files are GitHub's, the folder's are the task's own PR's
  const own = (): boolean => picked() === 0;

  const [open, setOpen] = createSignal<ReadonlySet<string>>(new Set());
  const flip = (k: string): void => {
    const s = new Set(open());
    if (!s.delete(k)) s.add(k);
    setOpen(s);
  };

  // ---- another harness's review, less what was dismissed; the merge's risk; the last tests -----------------------------
  const agents = useSignal(c.entities.list<{ id: string; name: string }>('agent'));
  const nameOf = (id: string): string => agents().find((a) => a.id === id)?.name ?? (id || t('shell-task.pr.rv.another'));
  const by = (): string => nameOf(reviewBy(task.task()));
  const store = goneStore(c);
  const allGone = useSignal(store.value);
  const less = createMemo(() => {
    const p = pr();
    return lessGone(p && reviewSection(task.task(), p.url), goneOf(allGone(), task.key));
  });
  const section = () => less().section;
  const isOpen = (): boolean => pr()?.state === 'OPEN';
  const turns = useSignal(c.entities.list<ChangeTurn>('turn'));
  const tests = createMemo((): TestsRun | undefined => {
    if (known()) return undefined;
    return lastTests(turns().filter((x) => ofTask(x.session_id, task.id)));
  });
  const fixing = (): boolean => ['fixing', 'pushing'].includes(raw().body?.conflictFix?.step ?? '');
  const busy = (): boolean => raw().state === 'running' || raw().status === 'running';
  const canAsk = (): boolean => raw().agent !== 'wisp' && !busy();
  const input = createMemo((): LinesInput => {
    const p = pr();
    return {
      pr: p,
      review: section(),
      ...(p && { stand: reviewStand(task.task(), p.url), risk: riskSection(task.task(), p.url, p.state === 'OPEN') }),
      by: by(),
      tests: tests(),
      fixing: fixing(),
    };
  });
  // by id: a line keeps its row, and whether it's open, while what it says moves
  const lines = createMemo(() => reviewLines(input()));
  const lineIds = createMemo(() => lines().map((l) => l.id), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });

  // ---- asking the agent: always the reply box, never sent (you look first; v1 panel.js askToFix) ------------------------
  const [asking, setAsking] = createSignal('');
  const toReply = (text: string): void => {
    // a phone's panel covers the reply box: it closes, so the text is in view (v1 toReply: `if (isStacked()) close()`)
    if (shell.nav().layout === 'stack') shell.navigate({ t: 'closeSide' });
    const box = shell.prompts?.get('reply');
    box?.set(text);
    box?.focus();
  };
  const logOf = (k: CheckItem): Promise<string> =>
    c.run(checkLog, { ...args(), url: k.url ?? '' }).then(
      (l) => (typeof l === 'string' ? l : ''),
      () => '',
    );
  const quiet = (p: Promise<unknown>): Promise<void> =>
    p.then(
      () => void refetch(),
      () => {},
    );
  const askCheck = (k: CheckItem, p: PrPanel): void => {
    setAsking(k.name);
    void logOf(k).then((log) => {
      setAsking('');
      toReply(fixText(k.name, p.number, k.url, log));
    });
  };
  const askFinding = (f: ReviewFinding, p: PrPanel): void => {
    const s = section();
    if (s) toReply(findingsText(by(), p.number, { ...s, bugs: f.unasked ? [] : [f], unasked: f.unasked ? [f] : [] }));
  };
  const fixAll = (): void => {
    const fails = (pr()?.checkList ?? []).filter((k) => k.state === 'fail');
    setAsking('*');
    void Promise.all(fails.map((k) => logOf(k).then((l) => [k.name, l] as const))).then((logs) => {
      setAsking('');
      toReply(fixAllText(input(), new Map(logs)));
    });
  };
  const act = (l: Line): void => {
    const p = pr();
    const s = section();
    if (!p) return;
    if (l.act === 'check' && l.check) askCheck(l.check, p);
    else if (l.act === 'findings' && s) toReply(findingsText(by(), p.number, s));
    else if (l.act === 'changes') toReply(changesText(p));
    else if (l.act === 'conflict' || l.act === 'review') {
      setAsking(l.id);
      const ran = l.act === 'conflict' ? c.run(fixConflicts, args()) : c.run(reviewIt, args()).then((r) => (r?.why && shell.toast.show(r.why), r));
      void quiet(ran).then(() => setAsking(''));
    }
  };

  // ---- a reviewer's words, under the lines they're about ----------------------------------------------------------------
  const dismiss = (f: ReviewFinding): void => store.set((all) => dismissed(all, task.key, f) as Json);
  const threads = createMemo((): readonly PrThread[] => {
    const p = pr();
    return p && own() ? talk(p).live : [];
  });
  const notes = (path: string): readonly ChangeNote[] => {
    const p = pr();
    if (!p || !own()) return [];
    const s = section();
    const found = s ? [...s.bugs, ...s.unasked] : [];
    return [
      ...found
        .filter((f) => f.file === path)
        .map((f) => ({
          id: `f:${f.line ?? ''}:${f.text}`,
          ...(f.line && { key: `n${f.line}` }),
          render: () => (
            <ReviewNote text={f.text} by={t(f.unasked ? 'shell-task.review.byUnasked' : 'shell-task.review.by', { name: by() })}>
              <Show when={canAsk() && isOpen()}>
                <Button variant="link" size="sm" part="side.review.note.fix" title={t('shell-task.pr.rv.askTitle')} onClick={() => askFinding(f, p)}>
                  {t('shell-task.pr.askFix')}
                </Button>
              </Show>
              <Button variant="ghost" size="xs" part="side.review.note.dismiss" onClick={() => dismiss(f)}>
                {t('shell-task.review.dismiss')}
              </Button>
            </ReviewNote>
          ),
        })),
      ...threads()
        .filter((x) => x.path === path)
        .map((x) => ({
          id: `t:${x.line ?? ''}:${x.notes[0]?.author ?? ''}:${x.notes[0]?.body ?? ''}`,
          ...(x.line && { key: `n${x.line}` }),
          render: () => <ReviewNote text={x.notes.map((n) => gist(n.body)).join('\n')} by={[...new Set(x.notes.map((n) => n.author))].join(', ')} />,
        })),
    ];
  };
  const mark = (path: string) => {
    const m = own() ? markOf(section(), path) : undefined;
    return m && { label: say(m.words), tone: m.tone };
  };
  const noted = createMemo((): ReadonlySet<string> => {
    const s = own() ? section() : undefined;
    return new Set([...(s ? s.bugs.flatMap((f) => (f.file ? [f.file] : [])) : [])]);
  });

  // ---- the foot -----------------------------------------------------------------------------------------------------------
  const [files, setFiles] = createSignal<ChangesState | undefined>();
  const [committing, setCommitting] = createSignal(false);
  const toCommit = () => files()?.commit();
  // read before the row goes: its own copy goes with it
  const commitIt = (message: string): void => {
    const c = untrack(toCommit);
    setCommitting(false);
    c?.onCommit(message);
  };
  // the last file committed, here or by the agent: nothing left to write a message for
  createEffect(() => !toCommit() && setCommitting(false));
  const foot = createMemo(() => {
    const w = raw().summary?.toShip;
    return footOf({ ...input(), worktree: files()?.worktree() ?? false, dirty: toCommit()?.n ?? 0, ahead: w?.ahead ?? 0, unpushed: w?.unpushed ?? 0, busy: busy(), canAsk: canAsk(), single: prs().length < 2 });
  });
  // Merge asks first (v1 ship.js mergePr → ask(); audit A tasks #5: the pane merged at a click). A worktree with work
  // the merge doesn't take stays, and the answer says so: that's the one line shown after.
  const [mergeAsk, setMergeAsk] = createSignal(false);
  const [merging, setMerging] = createSignal(false);
  const doMerge = (): void => {
    setMergeAsk(false);
    setMerging(true);
    void c
      .run(merge, args())
      .then(
        (r) => {
          for (const line of r?.kept ?? []) shell.toast.show(line);
          return refetch();
        },
        () => {},
      )
      .finally(() => setMerging(false));
  };
  const step = (a: FootAct): void => {
    if (a === 'commit') setCommitting(true);
    else if (a === 'merge') setMergeAsk(true);
    else if (a === 'fixAll') fixAll();
    else shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'ship.dialog' as never, params: { key: task.key } } });
  };
  const stepWords = (a: FootAct): string => {
    if (a === 'commit') return t('shell-task.changes.commit');
    if (a === 'merge') return t('shell-task.pr.merge');
    if (a === 'push') return t('shell-task.review.push', { n: pr()?.number ?? 0 });
    if (a === 'open') return t('shell-task.review.openPr');
    const n = foot()?.note.vars?.['count'];
    return Number(n) > 1 ? t('shell-task.review.fixAll', { n: n ?? 0 }) : t('shell-task.review.fix');
  };

  // ---- where the page is: asked for by its files (Changes, D) or its top (PR, P) while it's open, it goes there -----------
  let scroll: HTMLElement | undefined;
  let filesAt: HTMLElement | undefined;
  createEffect(
    on(
      () => props.at,
      (to) =>
        void afterNextPaint(() => {
          if (!scroll) return;
          scroll.scrollTop = to === 'files' && filesAt ? filesAt.offsetTop - scroll.offsetTop : 0;
        }),
      { defer: true },
    ),
  );

  const wt = (): Wt | undefined => raw().summary?.worktree ?? undefined;
  const title = (): string => {
    const p = pr();
    if (p) return p.title || t('shell-task.pr.untitled', { n: p.number });
    const n = files()?.files() ?? 0;
    return t(files()?.worktree() ? 'shell-task.review.noPr' : 'shell-task.review.changed', { count: n });
  };
  const something = (): boolean => !!pr() || (files()?.files() ?? 0) > 0;
  const branch = (): string => wt()?.branch ?? raw().summary?.branch ?? '';
  const baseName = (): string => String(wt()?.baseRef ?? wt()?.base ?? '').replace(/^origin\//, '');

  const note = (n: PrNote): JSX.Element => (
    <Stack gap="1" part="side.pr.note" as="li">
      <Inline gap="2" justify="between">
        <Text size="sm" weight="medium" truncate>
          {n.author}
        </Text>
        <Show when={n.at}>
          {(a) => (
            <Text size="xs" tone="muted">
              {timeLabel(a(), Date.now(), kitT)}
            </Text>
          )}
        </Show>
      </Inline>
      <Text size="sm" tone="muted">
        {gist(n.body)}
      </Text>
    </Stack>
  );
  const checks = (which: (k: CheckItem) => boolean): JSX.Element => (
    <CheckList label={t('shell-task.pr.checks')}>
      <For each={(pr()?.checkList ?? []).filter(which)}>
        {(k) => (
          <CheckRow
            name={k.name}
            state={k.state === 'skip' ? 'skipped' : (k.state as 'pass' | 'fail' | 'pending')}
            duration={k.state === 'pending' ? t('shell-task.pr.running') : k.state === 'skip' ? t('shell-task.pr.skipped') : dur(k.ms)}
            {...(k.url && { actions: <IconButton icon="external" size="xs" label={t('shell-task.pr.logs', { name: k.name })} onClick={() => shell.platform.openExternal(k.url ?? '')} /> })}
          />
        )}
      </For>
    </CheckList>
  );
  const findings = (): JSX.Element => (
    <Stack gap="4" as="ul" part="side.review.findings">
      <For each={[...(section()?.bugs ?? []), ...(section()?.unasked ?? [])]}>
        {(f) => (
          <Stack gap="1" as="li" part="side.review.finding">
            <Text size="sm">{f.text}</Text>
            <Text size="xs" tone="muted" truncate>
              <Text as="span" size="xs" tone={SEV_TONE[f.severity]}>
                {t(f.unasked ? 'shell-task.review.unasked' : `shell-task.pr.rv.${f.severity}`)}
              </Text>
              {at(f) ? ` ${at(f)}` : ''}
            </Text>
            <Show when={f.rule}>
              {(r) => (
                <Text size="xs" tone="muted">
                  {t('shell-task.pr.rv.breaks', { rule: r() })}
                </Text>
              )}
            </Show>
          </Stack>
        )}
      </For>
      <BackLine />
    </Stack>
  );
  const BackLine = (): JSX.Element => (
    <Show when={less().gone > 0}>
      <FoldRow label={t('shell-task.review.back', { count: less().gone })} onClick={() => store.set((all) => broughtBack(all, task.key) as Json)} />
    </Show>
  );
  const said = createMemo(() => talk(pr() ?? { number: 0, url: '', state: '' }));
  const conversation = (): JSX.Element => (
    <Stack gap="4" part="side.pr.talk">
      <Show when={(pr()?.reviewers ?? []).length > 0}>
        <Stack gap="1" part="side.pr.reviews">
          <For each={pr()?.reviewers}>
            {(r) => (
              <Inline gap="2" justify="between">
                <Text size="sm" weight="medium" truncate>
                  {r.author}
                </Text>
                <Text size="sm" tone={r.state === 'APPROVED' ? 'good' : r.state === 'CHANGES_REQUESTED' ? 'warn' : 'muted'} nowrap>
                  {t(`shell-task.pr.review.${r.state}`)}
                </Text>
              </Inline>
            )}
          </For>
        </Stack>
      </Show>
      <Stack gap="4" as="ul">
        <For each={[...said().live, ...(open().has('outdated') ? said().outdated : [])]}>
          {(th) => (
            <Stack gap="1" as="li" part="side.pr.thread">
              <Text size="xs" tone="muted" mono truncate>{`${th.path}${th.line ? `:${th.line}` : ''}`}</Text>
              <Stack gap="2" as="ul">
                <For each={th.notes}>{(n) => note(n)}</For>
              </Stack>
            </Stack>
          )}
        </For>
        <For each={[...said().people, ...(open().has('bots') ? said().bots : [])]}>{(n) => note(n)}</For>
      </Stack>
      <Show when={said().outdated.length > 0 && !open().has('outdated')}>
        <FoldRow label={t('shell-task.pr.outdated', { count: said().outdated.length })} onClick={() => flip('outdated')} />
      </Show>
      <Show when={said().bots.length > 0 && !open().has('bots')}>
        <FoldRow label={t('shell-task.pr.bots', { count: said().bots.length })} onClick={() => flip('bots')} />
      </Show>
    </Stack>
  );
  const more = (l: Line): JSX.Element => {
    switch (l.more) {
      case 'findings':
        return findings();
      case 'risk':
        return <PrRisk url={pr()?.url ?? ''} open={isOpen()} />;
      case 'talk':
        return conversation();
      case 'running':
        return checks((k) => k.state === 'pending');
      case 'failing':
        return checks((k) => k.state === 'fail');
      default:
        return (
          <>
            <Show when={checkGroups(pr()?.checkList ?? []).ok.length > 0}>{checks((k) => k.state === 'pass' || k.state === 'skip')}</Show>
            <Show when={!lines().some((x) => x.id === 'risk')}>
              <PrRisk url={pr()?.url ?? ''} open={isOpen()} />
            </Show>
            <BackLine />
          </>
        );
    }
  };
  const detailOf = (l: Line): string => (l.detail ?? []).map((d) => (typeof d === 'string' ? d : say(d))).join(', ');
  // Fix asks the agent, so only while it can be asked; a review is another harness's
  const offers = (l: Line): boolean => !!l.act && isOpen() && (l.act === 'review' || canAsk());

  /** The PR's files as GitHub has them: another repo's, or a folder that's gone. */
  const prFilesList = (): JSX.Element => {
    const f = createMemo(() => prFiles(pr() ?? { number: 0, url: '', state: '' }, open().has('files')));
    return (
      <Show when={f().shown.length > 0}>
        <Stack gap="1" part="side.pr.files">
          <FileStatList label={t('shell-task.pr.files')}>
            <For each={f().shown}>{(x) => <FileStatRow path={x.path} additions={x.additions} deletions={x.deletions} href={`${pr()?.url}/files`} />}</For>
          </FileStatList>
          <Show when={f().more > 0}>
            <FoldRow label={t('shell-task.pr.more', { count: f().more })} onClick={() => (open().has('files') ? shell.platform.openExternal(`${pr()?.url}/files`) : flip('files'))} />
          </Show>
        </Stack>
      </Show>
    );
  };

  return (
    <>
      <ReviewPage
        scrollRef={(el) => (scroll = el)}
        foot={
          <Show
            when={committing() && toCommit()}
            fallback={
              <Show when={foot()}>
                {(f) => (
                  <ReviewFoot note={say(f().note)}>
                    <For each={f().acts}>
                      {(a, i) => (
                        <Button
                          variant={i() === f().acts.length - 1 ? 'primary' : 'outline'}
                          part={`side.review.${a}`}
                          loading={(a === 'fixAll' && asking() === '*') || (a === 'merge' && merging())}
                          {...(a === 'fixAll' && { title: t('shell-task.review.fixAllTitle') })}
                          onClick={() => step(a)}
                        >
                          {stepWords(a)}
                        </Button>
                      )}
                    </For>
                  </ReviewFoot>
                )}
              </Show>
            }
          >
            {(k) => (
              <CommitRow
                c={{ ...k(), onCommit: (m) => commitIt(m) }}
                label={t('shell-task.changes.commit')}
                cancelLabel={t('shell-task.changes.revertAsk.cancel')}
                onCancel={() => setCommitting(false)}
              />
            )}
          </Show>
        }
      >
        <Show when={prs().length > 1}>
          <Wrap gap="2" part="side.pr.chips">
            <For each={prs()}>
              {(x, k) => (
                <ToneChip label={x.repo || `#${x.number}`} suffix={x.repo ? `#${x.number}` : undefined} tone={TONE[verdict(x).tone]} pressed={k() === picked()} onClick={() => setPicked(k())} />
              )}
            </For>
          </Wrap>
        </Show>
        <Show when={something()}>
          <ReviewHead title={title()}>
            <Show
              when={pr()}
              fallback={
                <Show when={files()?.worktree() && branch()}>
                  <Text size="sm" tone="muted" truncate title={branch()}>
                    {baseName() ? t('shell-task.review.from', { branch: branch(), base: baseName() }) : branch()}
                  </Text>
                </Show>
              }
            >
              {(p) => (
                <>
                  <Link href={p().url} external part="side.pr.link">{`#${p().number}`}</Link>
                  <Text size="sm" tone="muted" truncate {...(p().branch && { title: `${p().branch} → ${p().base ?? ''}` })} part="side.pr.meta">
                    {[t('shell-task.review.to', { base: p().base || 'main' }), p().author ? t('shell-task.pr.by', { name: p().author ?? '' }) : ''].filter(Boolean).join(', ')}
                  </Text>
                  <IconButton
                    icon="replay"
                    size="xs"
                    label={checkedAt() ? t('shell-task.review.checkNow', { when: timeLabel(checkedAt(), Date.now(), kitT) }) : t('shell-task.pr.checkNow')}
                    loading={asking() === 'refresh'}
                    part="side.pr.check"
                    onClick={() => {
                      setAsking('refresh');
                      void quiet(c.run(refresh, args())).then(() => setAsking(''));
                    }}
                  />
                </>
              )}
            </Show>
          </ReviewHead>
        </Show>
        <Show when={known() && !pr()}>
          <Stack gap="2" part="side.pr.skeleton" aria-hidden="true">
            <Skeleton width="2/3" />
            <Skeleton width="1/2" />
          </Stack>
        </Show>
        <Show when={pr()?.error}>{(e) => <Banner tone="warn" title={e()} part="side.pr.error" />}</Show>
        <Show when={lineIds().length > 0}>
          <ReviewLines label={t('shell-task.review.lines')}>
            <For each={lineIds()}>
              {(id) => {
                const first = untrack(() => lines().find((l) => l.id === id)) as Line;
                const l = createMemo((was: Line): Line => lines().find((x) => x.id === id) ?? was, first);
                return (
                  <ReviewLine
                    tone={l().tone}
                    label={l().flat ? [say(l().words), detailOf(l())].join(', ') : say(l().words)}
                    detail={l().flat ? undefined : detailOf(l()) || undefined}
                    part={`side.review.line.${id.split(':')[0]}`}
                    {...(l().more && { open: open().has(id), onToggle: () => flip(id) })}
                    aside={
                      <>
                        <Show when={l().check?.url}>
                          {(u) => <IconButton icon="external" size="xs" label={t('shell-task.pr.logs', { name: l().check?.name ?? '' })} onClick={() => shell.platform.openExternal(u())} />}
                        </Show>
                        <Show when={offers(l())}>
                          <Button variant="link" size="sm" part="side.review.act" loading={asking() === id || (!!l().check && asking() === l().check?.name)} {...(l().act === 'check' && { title: t('shell-task.pr.askFixTitle') })} onClick={() => act(l())}>
                            {l().actWords ? say(l().actWords as Words) : t('shell-task.review.fix')}
                          </Button>
                        </Show>
                      </>
                    }
                  >
                    {more(l())}
                  </ReviewLine>
                );
              }}
            </For>
          </ReviewLines>
        </Show>
        <Stack gap="0" part="side.review.files" ref={(el) => (filesAt = el)}>
          <Show when={own()} fallback={prFilesList()}>
            <ChangesPane notes={notes} mark={mark} opens={noted} onState={setFiles} {...((pr()?.files ?? []).length > 0 && { empty: prFilesList() })} />
          </Show>
        </Stack>
      </ReviewPage>
      <Show when={mergeAsk()}>
        <Dialog
          open
          role="alertdialog"
          size="sm"
          title={t('shell-task.pr.mergeAsk.title')}
          description={t('shell-task.pr.mergeAsk.body')}
          onOpenChange={(o) => !o && setMergeAsk(false)}
          part="side.pr.mergeAsk"
          footer={
            <Inline gap="4" justify="end">
              <Button variant="ghost" onClick={() => setMergeAsk(false)}>
                {t('shell-task.pr.mergeAsk.cancel')}
              </Button>
              <Button variant="primary" icon="check" part="side.pr.mergeAsk.ok" onClick={doMerge}>
                {t('shell-task.pr.merge')}
              </Button>
            </Inline>
          }
        />
      </Show>
    </>
  );
}
