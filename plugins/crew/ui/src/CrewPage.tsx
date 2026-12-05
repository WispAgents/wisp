// A crew member's page (ADR-0142): the area `shell.screen:crew` fills when a face on the rail is picked. The
// hero (face, name, role, chips for what it's doing and how it runs, its numbers), tabs (Activity: the thread of its
// jobs, newest first, quiet check-ins folded; Kit; Notebook; How they work), and the box that gives it a job, with
// your earlier prompts above it. Every write shows at once (crew.update, crew.assign) and rolls back with the shell's
// toast when refused.
import { createMemo, createSignal, For, lazy, onCleanup, Show, type JSX } from 'solid-js';
import { uuidv7 } from '@wisp/client';
import { useHere, useShell, type ExtensionProps } from '@wisp/shell';
import {
  Button,
  CrewEmpty,
  CrewFacts,
  CrewJob,
  CrewQuiet,
  CrewSection,
  CrewSideActions,
  CrewText,
  CrewView,
  faceColor,
  type CrewChip,
  Dialog,
  EmptyState,
  englishT,
  Face,
  IconButton,
  Menu,
  TextArea,
  timeLabel,
  useSignal,
} from '@wisp/ui';
import { assignJob, checkIn, removeMember, updateMember, type MemberPatch } from './commands.ts';
import { checkInOutcome } from './checkin.ts';
import { crewData, emptyState } from './data.ts';
import { t } from './i18n.ts';
import { cadenceLabel, cadenceText, JOB_ICON, originLabel, statusLine } from './model.ts';
import { againPrompts, facts, folderChip, heroStats, pillOf, quietLabel, thread } from './page.ts';
import type { SessionRow } from './types.ts';
import { VIEW } from './views.ts';
import { KitSection, OffersSection } from './more/index.ts';
import { offerOf } from './more/kit-view.ts';
import { useHarnessLabel } from './harness.ts';
import { useReadOnVisit } from './read-on-visit.ts';
import './i18n/lazy.ts';

const SHOW = 30;

// the phone apps: a member's page as the platform's pushed page (ADR-0065 step 14); its own chunk
const PhoneMember = lazy(() => import('./CrewPhone.tsx').then((m) => ({ default: m.CrewPhoneMember })));

/** The browser (a phone's too) keeps v1's page; the phone apps push the platform's member page in its place. */
export default function CrewScreen(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  return (
    <Show when={shell.platform.phone} fallback={<CrewPage {...props} />}>
      <PhoneMember client={props.client} id={String(props.id ?? '')} />
    </Show>
  );
}

// size-ok: one screen whose parts share the member, its state and the box's draft
function CrewPage(props: ExtensionProps): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const here = useHere();
  const data = crewData(c);
  const members = useSignal(data.members);
  const states = useSignal(data.states);
  const harnesses = useSignal(shell.harnesses());
  const nav = useSignal(shell.nav);
  const member = createMemo(() => (members(), data.byId(props.id)));
  const [draft, setDraft] = createSignal('');
  const [show, setShow] = createSignal(SHOW);
  const [removing, setRemoving] = createSignal(false);
  const [editing, setEditing] = createSignal<'notebook' | 'brief' | undefined>(undefined);
  const [text, setText] = createSignal('');
  const [checkingId, setCheckingId] = createSignal<string | undefined>();
  let alive = true;
  onCleanup(() => (alive = false));
  const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;
  const now = (): number => c.scope.timers.now();
  const ago = (at: number): string => timeLabel(at, now(), englishT);
  // a member with no harness of its own runs as New task does while Auto is off (audit A #22)
  const harness = useHarnessLabel(c, harnesses);
  const close = (): void => shell.navigate({ t: 'home' });
  const open = (s: SessionRow): void => {
    const key = data.sessionKey(s.id);
    if (key) shell.navigate({ t: 'openTask', id: key as never });
  };
  // going in reads its new reports: the rail's dot goes, the jobs stay marked new for this visit
  const wasNew = useReadOnVisit(c, data, () => member()?.id, () => states().get(member()?.id ?? '')?.jobs ?? []);
  return (
    <Show when={member()} fallback={<EmptyState icon="crew" title={t('wisp.crew.page.missing')} compact />}>
      {(m) => {
        const st = (): ReturnType<typeof emptyState> => states().get(m().id) ?? emptyState(m().paused);
        const face = (size: 'sm' | 'md' | 'hero', mood?: 'idle' | 'live' | 'asks' | 'sleep'): JSX.Element => (
          <Face avatar={m().avatar} name={m().name} color={m().color} size={size} mood={mood ?? st().mood} dim={m().paused} />
        );
        const line = () => statusLine(m(), st(), { t: say as never, now: now(), when: ago });
        const items = createMemo(() => thread(st().jobs, show()));
        const update = (patch: MemberPatch): void => {
          void c.run(updateMember, { key: m().key, id: m().id, ...patch }).catch(() => undefined);
        };
        const send = (): void => {
          const prompt = draft().trim();
          if (!prompt) return;
          setDraft('');
          c.run(assignJob, { key: m().key, crewId: m().id, job: uuidv7(), prompt, title: prompt.split('\n')[0]?.slice(0, 80) ?? prompt }).catch(() => setDraft(prompt));
        };
        // Edit… (v1 crewEditor): the editor dialog over the page
        const editMember = (): void => c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.editor as never, params: { id: m().id } } });
        const checking = (): boolean => checkingId() === m().id;
        const checkin = (): void => {
          const cur = m();
          if (checkingId() === cur.id) return;
          setCheckingId(cur.id);
          c.run(checkIn, { key: cur.key, crewId: cur.id })
            .then((out) => {
              if (!alive || member()?.id !== cur.id) return;
              const next = checkInOutcome(cur.key, out, data.sessionKey, c.peers.list()());
              if (next.kind === 'open') shell.navigate({ t: 'openTask', id: next.key as never });
              else if (next.kind === 'queued') shell.toast.show(say('wisp.crew.page.checkin.queued', { name: cur.name }));
            })
            .catch(() => undefined)
            .finally(() => {
              if (checkingId() === cur.id) setCheckingId(undefined);
            });
        };
        const remove = (): void => {
          setRemoving(false);
          close();
          void c.run(removeMember, { key: m().key, id: m().id }).catch(() => undefined);
        };
        const edit = (which: 'notebook' | 'brief'): void => {
          setText(m()[which] ?? '');
          setEditing(which);
        };
        const save = (): void => {
          const which = editing();
          if (which) update({ [which]: text() });
          setEditing(undefined);
        };
        const editor = (): JSX.Element => (
          <>
            <TextArea value={text()} onInput={setText} minRows={3} maxRows={12} aria-label={t(editing() === 'brief' ? 'wisp.crew.page.brief' : 'wisp.crew.page.notebook')} />
            <span>
              <Button size="xs" variant="primary" onClick={save}>
                {t('wisp.crew.page.save')}
              </Button>{' '}
              <Button size="xs" variant="ghost" onClick={() => setEditing(undefined)}>
                {t('wisp.crew.page.cancel')}
              </Button>
            </span>
          </>
        );
        // a job you gave it before, back in the box to send or change (focus follows, so Enter sends it)
        let box: HTMLTextAreaElement | undefined;
        const again = (prompt: string): void => {
          setDraft(prompt);
          box?.focus();
        };
        // what it's doing, then how it runs (each opens the editor)
        const chips = (): CrewChip[] => {
          const h = harness(m().agent);
          const tune = { title: t('wisp.crew.page.chip.edit', { name: m().name }), onClick: editMember };
          return [
            { text: line().text, tone: m().paused && !line().tone ? 'paused' : line().tone, icon: m().paused ? 'pause' : line().tone === 'report' ? 'read' : 'clock' },
            { text: h.name, logo: h.logo, icon: 'agent', ...tune },
            ...(line().tone ? [{ text: cadenceText(m(), say as never), icon: 'clock' as const, ...tune }] : []),
            { text: folderChip(m(), { t: say as never, place: (id) => id }), icon: 'folder', ...tune },
          ];
        };
        const empty = (): JSX.Element => (
          <CrewEmpty
            name={m().name}
            first={t('wisp.crew.page.empty.first')}
            second={[
              m().cron ? t('wisp.crew.page.empty.giveCron', { when: cadenceLabel(m().cron, say as never).toLowerCase() }) : t('wisp.crew.page.empty.give'),
              `@${m().name}`,
              t('wisp.crew.page.empty.brings'),
            ]}
          />
        );
        return (
          <>
            <CrewView
              face={face('hero')}
              color={faceColor(m().avatar, m().name, m().color)}
              name={m().name}
              role={m().role || undefined}
              chips={chips()}
              stats={heroStats(m(), st().jobs, { t: say as never, now: now() })}
              activity={t('wisp.crew.page.tab.activity')}
              tabsLabel={t('wisp.crew.page.tabs', { name: m().name })}
              suggestions={againPrompts(st().jobs).map((p) => ({ label: p, onClick: () => again(p) }))}
              back={nav().layout === 'stack' ? { label: t('wisp.crew.page.back'), onClick: close } : undefined}
              actions={
                <>
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={m().paused ? 'play' : 'pause'}
                    title={t(m().paused ? 'wisp.crew.page.resume.title' : 'wisp.crew.page.pause.title')}
                    onClick={() => update({ paused: !m().paused })}
                  >
                    {t(m().paused ? 'wisp.crew.page.resume' : 'wisp.crew.page.pause')}
                  </Button>
                  <Menu
                    part="crew.page.more"
                    trigger={{ icon: 'dots', 'aria-label': t('wisp.crew.page.more'), variant: 'ghost', size: 'sm' }}
                    items={[
                      { value: 'edit', label: t('wisp.crew.page.editMember'), icon: 'pen' },
                      { value: 'checkin', label: t('wisp.crew.page.checkin'), icon: 'clock' },
                      { value: 'share', label: t('wisp.crew.page.share'), icon: 'share' },
                      { value: 'shareCrew', label: t('wisp.crew.page.shareCrew'), icon: 'crew' },
                      { value: 'record', label: t('wisp.crew.page.record'), icon: 'stats' },
                      { kind: 'separator' },
                      { value: 'remove', label: t('wisp.crew.page.remove'), icon: 'trash', danger: true },
                    ]}
                    onSelect={(v) => {
                      if (v === 'edit') editMember();
                      else if (v === 'checkin') checkin();
                      else if (v === 'shareCrew') c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.share as never, params: {} } });
                      else if (v === 'share') c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.share as never, params: { ids: [m().id], name: m().name } } });
                      else if (v === 'record') c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW.record as never, params: { id: m().id } } });
                      else setRemoving(true);
                    }}
                  />
                  <Show when={nav().layout !== 'stack'}>
                    <IconButton icon="x" label={t('wisp.crew.page.close')} variant="ghost" onClick={close} />
                  </Show>
                </>
              }
              thread={
                <Show when={items().items.length > 0} fallback={empty()}>
                  <For each={items().items}>
                    {(it) =>
                      it.kind === 'quiet' ? (
                        <CrewQuiet label={quietLabel(it.jobs, say as never)} time={ago(it.jobs.at(-1)?.updatedAt ?? 0)} />
                      ) : (
                        <CrewJob
                          id={it.job.id}
                          state={it.job.state}
                          kind={{ icon: JOB_ICON[it.job.crew?.job ?? 'task'], label: originLabel(it.job, say as never), you: it.job.crew?.job === 'task' }}
                          time={ago(it.job.createdAt)}
                          prompt={it.job.crew?.job !== 'checkin' ? it.job.crew?.prompt : undefined}
                          face={face('sm', it.job.state === 'waiting' ? 'asks' : it.job.state === 'running' ? 'live' : 'idle')}
                          pill={pillOf(it.job, say as never)}
                          live={it.job.state === 'running' ? it.job.live || t('wisp.crew.page.starting') : undefined}
                          title={it.job.title}
                          summary={it.job.preview}
                          question={it.job.state === 'waiting' ? it.job.question || it.job.live || it.job.title : undefined}
                          unread={(!!it.job.unread && it.job.state === 'review') || wasNew(it.job.id)}
                          actions={[{ icon: 'expand', label: t('wisp.crew.page.open'), onClick: () => open(it.job) }]}
                          extra={
                            <Show when={offerOf(m().offers, it.job.id)}>
                              <OffersSection client={c} member={m} job={it.job.id} />
                            </Show>
                          }
                        />
                      )
                    }
                  </For>
                </Show>
              }
              earlier={items().earlier ? { label: t('wisp.crew.page.earlier', { n: items().earlier }), onClick: () => setShow(show() + SHOW) } : undefined}
              tabs={[
                { value: 'kit', label: t('wisp.crew.page.tab.kit'), count: m().kit?.length ?? 0, part: 'crew.kit.tab', content: () => <KitSection client={c} member={m} /> },
                {
                  value: 'notebook',
                  label: t('wisp.crew.page.notebook'),
                  part: 'crew.notebook.tab',
                  content: () => (
                    <CrewSection
                      part="crew.notebook"
                      title={t('wisp.crew.page.notebook')}
                      link={editing() === 'notebook' ? undefined : { label: t('wisp.crew.page.edit'), onClick: () => edit('notebook') }}
                    >
                      <Show
                        when={editing() === 'notebook'}
                        fallback={<CrewText text={m().notebook || t('wisp.crew.page.notebook.empty')} empty={!m().notebook} dashed={!m().notebook} onClick={() => edit('notebook')} />}
                      >
                        {editor()}
                      </Show>
                    </CrewSection>
                  ),
                },
                {
                  value: 'how',
                  label: t('wisp.crew.page.tab.how'),
                  part: 'crew.details crew.side',
                  content: () => (
                    <>
                      <CrewFacts items={facts(m(), { t: say as never, harness, place: (id) => id, ...(here.hub() && { here: here.name() }), onTeam: () => c.navigate({ t: 'openView', id: VIEW.org as never, params: null }) })} />
                      <CrewSideActions
                        items={[
                          { icon: 'clock', label: t('wisp.crew.page.checkin'), act: { onClick: checkin, pending: checking() } },
                          { icon: 'pen', label: t('wisp.crew.page.editMember'), act: { onClick: editMember } },
                          { icon: 'trash', label: t('wisp.crew.page.remove'), danger: true, act: { onClick: () => setRemoving(true) } },
                        ]}
                      />
                      <CrewSection part="crew.brief" title={t('wisp.crew.page.brief')} link={editing() === 'brief' ? undefined : { label: t('wisp.crew.page.edit'), onClick: () => edit('brief') }}>
                        <Show when={editing() === 'brief'} fallback={<CrewText text={m().brief || t('wisp.crew.page.brief.empty')} empty={!m().brief} />}>
                          {editor()}
                        </Show>
                      </CrewSection>
                    </>
                  ),
                },
              ]}
              dock={{
                placeholder: t('wisp.crew.page.placeholder', { name: m().name }),
                value: draft(),
                onInput: setDraft,
                onSend: send,
                send: t('wisp.crew.page.send'),
                checkIn: { label: t('wisp.crew.page.checkin'), title: t('wisp.crew.page.checkin.title'), act: { onClick: checkin, pending: checking() } },
                inputRef: (el) => (box = el),
              }}
            />
            <Dialog
              open={removing()}
              onOpenChange={setRemoving}
              size="sm"
              role="alertdialog"
              title={t('wisp.crew.page.remove.confirm', { name: m().name })}
              description={t('wisp.crew.page.remove.why')}
              footer={
                <>
                  <Button variant="secondary" size="sm" onClick={() => setRemoving(false)}>
                    {t('wisp.crew.page.cancel')}
                  </Button>
                  <Button variant="danger" size="sm" onClick={remove}>
                    {t('wisp.crew.page.remove.ok', { name: m().name })}
                  </Button>
                </>
              }
            />
          </>
        );
      }}
    </Show>
  );
}
