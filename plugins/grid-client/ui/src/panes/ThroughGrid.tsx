// Machines → Add a computer, its first way (owner's pick A, 2026-12-13): through your grid. Another computer joins by
// signing in to the same account there; this one then lists it under On your account (grid-client syncs the account's
// computers every 30 s). Signed out, step 2 signs in here too. No SSH, no open ports.
import { Show, type JSX } from 'solid-js';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useShell } from '@wisp/shell';
import { Button, CopyCommand, Inline, Input, Link, SettingsBlock, SettingsGroup, SettingsInputRow, Steps, Text } from '@wisp/ui';
import { DEFAULT_GRID } from '../commands.ts';
import { t } from '../i18n.ts';
import { host, useCloud } from './state.ts';
import '../i18n/lazy.ts';

export const INSTALL = 'npm install -g wisp-agents';
export const APP_URL = 'https://github.com/WispAgents/wisp/releases/latest';
const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;

export default function ThroughGrid(props: ExtensionProps): JSX.Element {
  const { r, grid, setGrid, starting, waiting, failed, start } = useCloud(props.client);
  const shell = useShell();
  const signedIn = (): boolean => !!r()?.signedIn;
  const who = (): { handle: string; grid: string } => ({ handle: r()?.handle ?? '', grid: host(r()?.grid ?? grid()) });
  const copy = (cmd: string): void => void shell.platform.copy(cmd).then((ok) => ok && shell.toast.show(t('grid-client.add.copied')));
  return (
    <SettingsGroup part="machines.add.grid">
      <SettingsBlock part="machines.add.grid.block" title={t('grid-client.add.grid.title')} description={t('grid-client.add.grid.lede')}>
        <Steps
          numbered
          part="machines.add.grid.steps"
          items={[
            { title: t('grid-client.add.grid.1'), detail: t('grid-client.add.grid.1.text'), status: 'pending' },
            signedIn()
              ? { title: say('grid-client.add.grid.2.in', who()), detail: t('grid-client.add.grid.2.in.text'), status: 'pending' }
              : { title: t('grid-client.add.grid.2.out'), detail: t('grid-client.add.grid.2.out.text'), status: 'pending' },
            { title: t('grid-client.add.grid.3'), detail: t('grid-client.add.grid.3.text'), status: 'pending' },
          ]}
        />
        <Inline gap="2" part="machines.add.grid.get">
          <CopyCommand command={INSTALL} label={t('grid-client.add.grid.copy')} onCopy={copy} />
          <Link href={APP_URL} external>
            {t('grid-client.add.grid.app')}
          </Link>
        </Inline>
        <Show when={!signedIn()}>
          <Show
            when={waiting()}
            fallback={
              <SettingsInputRow>
                <Input mono aria-label={t('grid-client.signin.grid')} value={grid()} onInput={setGrid} placeholder={DEFAULT_GRID} />
                <Button size="sm" variant="primary" icon="lock" part="machines.add.grid.signin" disabled={starting()} onClick={start}>
                  {t('grid-client.add.grid.signin')}
                </Button>
              </SettingsInputRow>
            }
          >
            {(s) => (
              <Text size="sm" tone="muted" part="machines.add.grid.code">
                {say('grid-client.add.grid.code', { code: s().userCode, at: host(s().verifyUrl) })}
              </Text>
            )}
          </Show>
          <Show when={failed()}>{(why) => <Text tone="bad">{why()}</Text>}</Show>
        </Show>
      </SettingsBlock>
    </SettingsGroup>
  );
}
