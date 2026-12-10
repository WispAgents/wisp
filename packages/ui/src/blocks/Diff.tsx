// The `diff` block (v1 R.diff): the real change to one file, through the kit's Diff (its header
// shows the path and +N −M). The block carries it as `diff` (a unified diff) or as a hand-picked
// `before`/`after`; else the host's `changes` give the edits wisp captured for the file this turn. With
// none it says there are no captured edits. A long file shows its first rows under "Show all N lines"
// (like the doc block), and its head's chevron folds it away. The caption (v1 .caption) and Open in editor sit in a foot joined to the file's card.
import { createMemo, Show, type JSX } from 'solid-js';
import { Button } from '../controls/Button.tsx';
import { Diff } from '../content/diff/Diff.tsx';
import { Icon } from '../content/Icon.tsx';
import { useBlocks, useBlockT } from './context.tsx';
import { capturedDiff, ownDiff } from './content-diff.ts';
import { useEnvView } from './env-view.tsx';
import { InlineMd, PathText } from './content-parts.tsx';
import { str } from './read.ts';
import type { BlockProps } from './types.ts';

/** rows a diff block shows before "Show all N lines": a screen's worth on a phone, so an answer isn't one long file */
const PEEK = 18;

export function DiffBlock(props: BlockProps): JSX.Element {
  const ctx = useBlocks();
  const t = useBlockT();
  // a .env file's values masked until Reveal (./env-view.tsx)
  const env = useEnvView(props, 'block.diff.envMask');
  const file = (): string => str(props.block['file']) || str(props.block['path']);
  // the block's own diff, else the edits wisp captured for its file this turn (v1 findChange)
  const diff = createMemo(() => ownDiff(env.block(), file()) ?? capturedDiff(ctx.changes?.() ?? [], file()));
  const path = (): string => diff()?.path || file();
  const caption = (): string => str(props.block['caption']);
  return (
    <div data-kit="cb-diff" data-part="block.diff" data-missing={diff() ? undefined : ''} data-foot={caption() || (ctx.openFile && !ctx.phone && path()) ? '' : undefined}>
      <Show
        when={diff()}
        fallback={
          <div data-kit="cb-card" data-type="diff-missing" data-part="block.diff.missing">
            <div data-kit="cb-diff-missing-head">
              <Icon name="file" size="md" tone="faint" />
              <PathText part="block.diff.path" path={path()} />
            </div>
            <p data-kit="cb-muted">{t('block.diff.missing')}</p>
          </div>
        }
      >
        {(d) => (
          <>
            {env.bar()}
            <Diff part="block.diff.body" files={[d()]} peek={PEEK} collapsible />
          </>
        )}
      </Show>
      <Show when={caption() || (ctx.openFile && !ctx.phone && path())}>
        <div data-kit="cb-diff-foot" data-part="block.diff.foot">
          <Show when={caption()}>
            <p data-kit="cb-caption" data-part="block.diff.caption">
              <InlineMd source={caption()} part="block.diff.caption" />
            </p>
          </Show>
          <Show when={ctx.openFile && !ctx.phone && path() ? ctx.openFile : undefined}>
            {(openFile) => (
              <Button variant="ghost" size="xs" icon="external" onClick={() => openFile()(path())} part="block.diff.open">
                {t('block.content.openFile')}
              </Button>
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}
