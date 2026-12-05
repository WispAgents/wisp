// Settings → Usage (v1 settings.js usage, design/v1-reference/settings.usage): spend and outcomes over the
// last 7 days, each plan's usage windows as Claude Code and Codex report them, and where unattended work
// stops (Automations stop at, and each harness's own line).
import { createResource, createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import { entityKey, type PluginClient } from '@wisp/client';
import { Slot, useShell } from '@wisp/shell';
import {
  Callout,
  ChoiceSetting,
  Dialog,
  IconButton,
  Inline,
  SelectSetting,
  PlanList,
  SettingsGroup,
  SettingsNote,
  SettingsRow,
  Stats,
  SwitchSetting,
  Text,
  Button,
  timeLabel,
  englishT,
  useSignal,
  type SettingSource,
} from '@wisp/ui';
import { accountNames, compare, dismissDrain, dismissNotice, META, pinHarness, plans, setStop, TOPIC, usage, type AccountPlan, type UsageRow } from '../commands.ts';
import { AccountPlanView, BurnRates, HarnessCompare } from '../PlanRows.tsx';
import { burnLines, burnReport, type BurnJump } from '../burn.ts';
import { dayWhen, HARNESSES, harnessesOf, harnessUsageDescription, limitsReported, plannedHarnesses, stopKeyOf, stopLine } from '../plan.ts';
import type { Compare } from '../plan.ts';
import { drainLines, drainReport, noticeWords } from '../drain.ts';
import { VIEW_USAGE } from '../views.ts';
import { spendTile } from '../usage-model.ts';
import { t } from '../i18n.ts';
import { fromRow } from '../source.ts';
import '../i18n/lazy.ts';

/** v1 Subagents run on: the model Claude Code's own subagents use ('task' = the task's), read by the runtime as
 * `runtime.subagentModel` and passed to claude as CLAUDE_CODE_SUBAGENT_MODEL. */
const SUBAGENT_KEY = 'runtime.subagentModel';
function subagentSource(c: PluginClient): SettingSource<string> {
  const s = fromRow(c, SUBAGENT_KEY, 'task');
  return {
    value: () => {
      const v = (s.value as () => unknown)();
      return v === 'haiku' || v === 'sonnet' ? v : 'task';
    },
    ...(s.lockedBy && { lockedBy: s.lockedBy }),
    // an enum value is never '' (the kernel refuses the manifest): 'task' is the task's own model
    set: (v) => s.set(v),
  };
}

const STOPS = ['off', '50', '75', '90'] as const;
type Stop = 'same' | (typeof STOPS)[number];

export default function Usage(props: { readonly client: PluginClient }): JSX.Element {
  const c = props.client;
  const peer = c.home;
  const shell = useShell();
  const scope = c.scope.child('usage-pane');
  onCleanup(() => scope.dispose());
  c.watch(peer, TOPIC, scope);
  const accs = useSignal(c.entities.list('budget_acc'));
  const meta = useSignal(c.entities.row<{ body: Record<string, string> }>(META, entityKey(peer, 'settings')));
  const [line] = createResource(() => c.run(usage, { peer }).catch(() => undefined));
  const [windows, { refetch: again }] = createResource(
    () => ({ n: accs().length, rows: accs() }),
    async ({ rows }) => {
      const out: { agent: string; name: string; accounts: AccountPlan[]; names: Map<string, string>; compare: Compare[] }[] = [];
      for (const p of plannedHarnesses(rows)) {
        const [accounts, names, cmp] = await Promise.all([
          c.run(plans, { peer, agent: p.agent, named: true }).catch(() => [] as AccountPlan[]),
          c.run(accountNames, { peer, agent: p.agent }).catch(() => ({ accounts: [] })),
          c.run(compare, { peer, agent: p.agent }).catch(() => [] as Compare[]),
        ]);
        // an account's name when the harness has several (v1 budgetHtml: `many`)
        const many = names.accounts.length > 1;
        out.push({ agent: p.agent, name: p.name, accounts, names: new Map(many ? names.accounts.map((a) => [a.id, a.label]) : []), compare: cmp });
      }
      return out;
    },
  );
  const planRows = () => windows.latest ?? [];
  const harnessRows = (): Map<string, UsageRow> => new Map(harnessesOf(line()).map((r) => [r.agent || r.key, r]));
  const accountsOf = (agent: string): readonly AccountPlan[] => planRows().find((h) => h.agent === agent)?.accounts ?? [];
  const stop = (key: string, dflt: string) => ({
    value: () => meta()?.body?.[key] ?? dflt,
    set: (v: string) => void c.run(setStop, { peer, key, value: v }).catch(() => {}),
  });
  // Drain watch (`budget.drainWatch`, a bool setting): the switch, and each account's card while it's on
  const drainSrc = fromRow(c, 'budget.drainWatch', false);
  // followed (useSignal: the setting row is an alien signal; round 324): turned on, each card's drain line shows at once
  const drainOn = useSignal(drainSrc.value as () => unknown);
  const watching = (): boolean => {
    const v = drainOn();
    return v === true || v === 'on';
  };
  const drainWatch: SettingSource<boolean> = { value: watching, ...(drainSrc.lockedBy && { lockedBy: drainSrc.lockedBy }), set: (on) => drainSrc.set(on) };
  // a bool setting as a switch (true / false; v1's 'on' read as true)
  const onOff = (key: string, dflt: boolean): SettingSource<boolean> => {
    const src = fromRow(c, key, dflt);
    const v = (): boolean => {
      const x = (src.value as () => unknown)();
      return x === true || x === 'on' || (x !== false && x !== 'off' && dflt);
    };
    return { value: v, ...(src.lockedBy && { lockedBy: src.lockedBy }), set: (on) => src.set(on) };
  };
  // Ask near the limit (`budget.limitHold`: off, 80, 90, 95)
  const holdSrc = fromRow(c, 'budget.limitHold', '90');
  const hold: SettingSource<string> = { value: () => String((holdSrc.value as () => unknown)() ?? '90'), ...(holdSrc.lockedBy && { lockedBy: holdSrc.lockedBy }), set: (v) => holdSrc.set(v) };
  // Burn-rate watch (`budget.burnWatch`: off, 1.5, 2, 3; TRY-37)
  const burnSrc = fromRow(c, 'budget.burnWatch', '1.5');
  const burn: SettingSource<string> = { value: () => String((burnSrc.value as () => unknown)() ?? '1.5'), ...(burnSrc.lockedBy && { lockedBy: burnSrc.lockedBy }), set: (v) => burnSrc.set(v) };
  // Pin (TRY-38): asks first, as Merge does; a refusal (a self-updating install) toasts the command to run
  const [pinAsk, setPinAsk] = createSignal<{ agent: string; name: string; jump: BurnJump } | undefined>();
  const [pinning, setPinning] = createSignal(false);
  const doPin = (): void => {
    const p = pinAsk();
    if (!p) return;
    setPinning(true);
    void c.run(pinHarness, { peer, agent: p.agent, version: p.jump.from }).then(
      () => {
        setPinning(false);
        setPinAsk(undefined);
        shell.toast.show(t('budget.burn.pinned', { name: p.name, from: p.jump.from }));
        void again();
      },
      () => {
        setPinning(false);
        setPinAsk(undefined);
      },
    );
  };
  // Stop a run silent for (`budget.silentStop`: off, or hours; TRY-23)
  const silentSrc = fromRow(c, 'budget.silentStop', 'off');
  const silent: SettingSource<string> = { value: () => String((silentSrc.value as () => unknown)() ?? 'off'), ...(silentSrc.lockedBy && { lockedBy: silentSrc.lockedBy }), set: (v) => silentSrc.set(v) };
  const when = (at: number): string => timeLabel(at, Date.now(), englishT);
  const hide = (p: Promise<unknown>): void =>
    void p.then(
      () => void again(),
      () => {},
    );
  const reported = (): boolean => planRows().some((w) => w.accounts.some((a) => a.windows.length > 0) || w.compare.length > 0);
  // the share where automations stop on this harness (v1 stopAt): its own line, else Automations stop at
  const stopOf = (agent: string): number | null => {
    const body = meta()?.body ?? {};
    return stopLine(body[stopKeyOf(agent)], body['autoStop']);
  };
  // a harness's own line in words, and the way to it: its detail in Settings → Agents
  const stopWords = (key: string, agent: string): string => {
    const own = meta()?.body?.[key] ?? 'same';
    if (!limitsReported(HARNESSES.find((h) => h.agent === agent) ?? HARNESSES[0]!, accountsOf(agent)) && windows.latest !== undefined) return t('budget.usage.stop.unset');
    return t(`budget.usage.stop.${(['same', ...STOPS] as readonly string[]).includes(own) ? (own as Stop) : 'same'}`);
  };
  const openAgents = (agent: string): void =>
    c.navigate({ t: 'openOverlay', overlay: { kind: 'viewer', id: 'shell-settings.sheet' as never, params: { pane: 'agents', filter: agent } } });
  const nameOf = (h: { names: Map<string, string> }, account: string): string => h.names.get(account) ?? (account && account !== 'default' ? account : '');
  const worked = (): string => {
    const w = line()?.worked;
    return w === null || w === undefined ? '—' : `${w}%`;
  };
  const label = (name: string, account: string, window: string): string => [name, account && account !== 'default' ? account : '', window].filter(Boolean).join(' · ');
  const marks = useSignal(shell.harnesses());
  const logoOf = (id: string): string | undefined => marks().find((m) => m.id === id)?.logo;
  const day = (at: number): string => dayWhen(at, Date.now(), when);
  const meters = (): JSX.Element[] =>
    planRows().flatMap((h) => [
      ...h.accounts
        .filter((a) => a.windows.length > 0 || a.banked || a.overage || a.where)
        .map((a) => <AccountPlanView c={c} name={h.name} logo={logoOf(h.agent)} label={nameOf(h, a.account)} a={a} stop={stopOf(h.agent)} when={when} day={day} />),
      ...h.accounts.filter((a) => (a.burn ?? []).length > 0).map((a) => <BurnRates name={h.name} logo={logoOf(h.agent)} label={nameOf(h, a.account)} list={a.burn ?? []} />),
      ...(h.compare.length > 0 ? [<HarnessCompare name={h.name} logo={logoOf(h.agent)} list={h.compare} labelOf={(acc) => nameOf(h, acc) || t('budget.usage.compare.main')} />] : []),
    ]);
  return (
    <>
      <Stats
        compact
        part="budget.usage.stats"
        items={[
          // `~` an estimate, `+` some turns unpriced, Tokens when nothing is priced (usage-model.ts spendTile, ADR-0124)
          spendTile(line()),
          { label: t('budget.usage.turns'), value: line()?.turns ?? '—' },
          { label: t('budget.usage.worked'), value: worked() },
          { label: t('budget.usage.questions'), value: line()?.questions ?? '—' },
        ]}
      />
      {/* v1: Charts and breakdowns, then what other plugins add (wisp.crew's Crew track record) */}
      <SettingsGroup part="budget.usage.links">
        <SettingsRow
          part="budget.usage.charts"
          title={t('budget.usage.charts.title')}
          description={t('budget.usage.charts.description')}
          control={
            <Button size="sm" variant="ghost" part="budget.usage.open" onClick={() => c.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: VIEW_USAGE as never, params: null } })}>
              {t('budget.usage.open')}
            </Button>
          }
        />
        <Slot input="shell.settings:usage" layout="contents" />
      </SettingsGroup>
      <SettingsGroup part="budget.usage.plan" bodyPart="settings.budget" title={t('budget.usage.plan.title')} description={t('budget.usage.plan.description')}>
        <Show
          when={reported()}
          fallback={
            <SettingsNote boxed part="budget.usage.plan.none">
              {t('budget.usage.plan.none')}
            </SettingsNote>
          }
        >
          <PlanList part="budget.usage.windows">{meters()}</PlanList>
        </Show>
        <For each={planRows()}>
          {(h) => (
            <For each={h.accounts}>
              {(a) => (
                <>
                  <For each={a.notices ?? []}>
                    {(n) => (
                      <SettingsRow
                        part="budget.usage.notice"
                        title=""
                        description={noticeWords(n, label(h.name, a.account, ''), when)}
                        control={
                          <IconButton
                            icon="x"
                            size="xs"
                            label={t('budget.usage.notice.hide')}
                            onClick={() => hide(c.run(dismissNotice, { peer, agent: h.agent, account: a.account, window: n.window }))}
                          />
                        }
                      />
                    )}
                  </For>
                  <Show when={a.burnJump}>
                    {(j) => (
                      <Callout part="budget.usage.burnJump" tone="warn" icon="warn" title={burnLines(j(), h.name).title}>
                        <Text size="sm">{burnLines(j(), h.name).text}</Text>
                        <Inline gap="2">
                          <Button size="sm" variant="ghost" icon="copy" onClick={() => void navigator.clipboard?.writeText(burnReport(h.name, nameOf(h, a.account), a.burn ?? [])).catch(() => {})}>
                            {t('budget.usage.drain.copy')}
                          </Button>
                          <Button size="sm" variant="ghost" icon="replay" part="budget.usage.burnJump.pin" title={t('budget.burn.pinTitle', { name: h.name, from: j().from })} onClick={() => setPinAsk({ agent: h.agent, name: h.name, jump: j() })}>
                            {t('budget.burn.pin', { from: j().from })}
                          </Button>
                          <Button size="sm" variant="ghost" onClick={() => hide(c.run(dismissDrain, { peer, agent: h.agent, account: a.account, window: j().id }))}>
                            {t('budget.usage.drain.dismiss')}
                          </Button>
                        </Inline>
                      </Callout>
                    )}
                  </Show>
                  <Show when={watching() && a.drain}>
                    {(d) => (
                      <Callout part="budget.usage.drain" tone="warn" icon="warn" title={drainLines(d(), when).title}>
                        <Text size="sm">{drainLines(d(), when).text}</Text>
                        <Inline gap="2">
                          <Button size="sm" variant="ghost" icon="copy" onClick={() => void navigator.clipboard?.writeText(drainReport(h.name, a.account, d(), when)).catch(() => {})}>
                            {t('budget.usage.drain.copy')}
                          </Button>
                          <Button size="sm" variant="ghost" onClick={() => hide(c.run(dismissDrain, { peer, agent: h.agent, account: a.account, window: d().id }))}>
                            {t('budget.usage.drain.dismiss')}
                          </Button>
                        </Inline>
                      </Callout>
                    )}
                  </Show>
                </>
              )}
            </For>
          )}
        </For>
        <ChoiceSetting
          part="settings.autoStop"
          fieldset
          title={t('budget.usage.stop.title')}
          description={t('budget.usage.stop.description')}
          source={stop('autoStop', 'off')}
          items={STOPS.map((v) => ({ value: v, label: t(`budget.usage.stop.${v}`) }))}
        />
        <ChoiceSetting
          part="settings.limitHold"
          title={t('budget.usage.hold.title')}
          description={t('budget.usage.hold.description')}
          source={hold}
          items={(['off', '80', '90', '95'] as const).map((v) => ({ value: v, label: v === 'off' ? t('budget.usage.stop.off') : `${v}%` }))}
        />
        <SwitchSetting part="settings.limitWait" title={t('budget.usage.wait.title')} description={t('budget.usage.wait.description')} source={onOff('runtime.limitWait', false)} />
        {/* a vendor not answering on several tasks: offer to move them all to another vendor (ADR-0168, off by default) */}
        <SwitchSetting part="settings.vendorDown" title={t('budget.usage.vendorDown.title')} description={t('budget.usage.vendorDown.description')} source={onOff('runtime.vendorDown', false)} />
        <ChoiceSetting
          part="settings.burnWatch"
          title={t('budget.burn.title')}
          description={t('budget.burn.description')}
          source={burn}
          items={(['off', '1.5', '2', '3'] as const).map((v) => ({ value: v, label: v === 'off' ? t('budget.usage.stop.off') : `${v}×` }))}
        />
        <ChoiceSetting
          part="settings.silentStop"
          title={t('budget.usage.silent.title')}
          description={t('budget.usage.silent.description')}
          source={silent}
          items={(['off', '1', '2', '4', '8'] as const).map((v) => ({ value: v, label: v === 'off' ? t('budget.usage.stop.off') : t('budget.usage.silent.hours', { count: Number(v) }) }))}
        />
      </SettingsGroup>
      <SettingsGroup part="budget.usage.harnesses" title={t('budget.usage.harnesses.title')} description={t('budget.usage.harnesses.description')}>
        {/* each harness's own stop line is in its Settings → Agents detail now (harness audit r2): here its week and
            where its line is, one press away */}
        <For each={HARNESSES}>
          {(p) => (
            <SettingsRow
              part="settings.autoStopBy"
              title={p.name}
              {...(logoOf(p.agent) && { logo: logoOf(p.agent) as string })}
              description={`${harnessUsageDescription(p, harnessRows().get(p.agent), accountsOf(p.agent))} · ${t('budget.usage.stopIs', { stop: stopWords(p.key, p.agent) })}`}
              control={
                <Button size="sm" variant="ghost" part="budget.usage.stopIn" onClick={() => openAgents(p.agent)}>
                  {t('budget.usage.stopInAgents')}
                </Button>
              }
            />
          )}
        </For>
        <SelectSetting
          part="settings.subagentModel"
          title={t('budget.usage.subagents.title')}
          logo={logoOf('claude')}
          description={t('budget.usage.subagents.description')}
          source={subagentSource(c)}
          items={(['task', 'haiku', 'sonnet'] as const).map((v) => ({ value: v, label: t(`budget.usage.subagents.${v}`) }))}
        />
      </SettingsGroup>
      <SettingsGroup part="budget.usage.alerts" title={t('budget.usage.alerts.title')} description={t('budget.usage.alerts.description')}>
        <SwitchSetting part="settings.liveLimits" title={t('budget.usage.live.title')} description={t('budget.usage.live.description')} source={onOff('budget.liveLimits', false)} />
        <SwitchSetting part="settings.spareCard" title={t('budget.usage.spare.title')} description={t('budget.usage.spare.description')} source={onOff('budget.spareCard', true)} />
        <SwitchSetting part="settings.windowNotice" title={t('budget.usage.notices.title')} description={t('budget.usage.notices.description')} source={onOff('budget.windowNotice', true)} />
        <SwitchSetting part="settings.drainWatch" title={t('budget.usage.drain.title')} description={t('budget.usage.drain.description')} source={drainWatch} />
      </SettingsGroup>
      {/* v1 Machine load (wisp.machine), and anything else other plugins put at the end */}
      <Slot input="shell.settings:usageEnd" layout="contents" />
      <Show when={pinAsk()}>
        {(p) => (
          <Dialog
            open
            role="alertdialog"
            size="sm"
            title={t('budget.burn.pinAsk', { name: p().name, from: p().jump.from })}
            description={t('budget.burn.pinBody', { name: p().name, from: p().jump.from, to: p().jump.to, ratio: p().jump.ratio.toFixed(1) })}
            onOpenChange={(o) => !o && setPinAsk(undefined)}
            part="budget.usage.pinAsk"
            footer={
              <Inline gap="4" justify="end">
                <Button variant="ghost" onClick={() => setPinAsk(undefined)}>
                  {t('budget.burn.pinCancel')}
                </Button>
                <Button variant="primary" icon="replay" part="budget.usage.pinAsk.ok" loading={pinning()} onClick={doPin}>
                  {t('budget.burn.pin', { from: p().jump.from })}
                </Button>
              </Inline>
            }
          />
        )}
      </Show>
    </>
  );
}
